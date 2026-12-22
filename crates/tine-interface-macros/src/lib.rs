use heck::ToLowerCamelCase;
use proc_macro::TokenStream;
use quote::{format_ident, quote};
use std::collections::BTreeSet;
use syn::ext::IdentExt;
use syn::parse::{Nothing, Parse, ParseStream};
use syn::punctuated::Punctuated;
use syn::{
    parse_macro_input, Attribute, FnArg, GenericArgument, Ident, ItemFn, Pat, Path, PathArguments,
    ReturnType, Token, Type,
};

fn result_value(ty: &Type) -> Option<&Type> {
    let Type::Path(path) = ty else { return None };
    let last = path.path.segments.last()?;
    match &last.arguments {
        PathArguments::AngleBracketed(args) if last.ident == "Result" && args.args.len() == 2 => {
            match args.args.first()? {
                GenericArgument::Type(value) => Some(value),
                _ => None,
            }
        }
        _ => None,
    }
}

fn render_tokens(stream: TokenStream, out: &mut String) {
    use proc_macro::{Delimiter, TokenTree};
    for tree in stream {
        match tree {
            TokenTree::Group(group) => {
                let (open, close) = match group.delimiter() {
                    Delimiter::Parenthesis => ('(', ')'),
                    Delimiter::Brace => ('{', '}'),
                    Delimiter::Bracket => ('[', ']'),
                    Delimiter::None => (' ', ' '),
                };
                out.push(open);
                render_tokens(group.stream(), out);
                out.push(close);
            }
            TokenTree::Punct(punct) => out.push(punct.as_char()),
            TokenTree::Ident(tok) => {
                if out.ends_with(|c: char| c.is_ascii_alphanumeric() || c == '_') {
                    out.push(' ');
                }
                out.push_str(&tok.to_string());
            }
            TokenTree::Literal(tok) => {
                if out.ends_with(|c: char| c.is_ascii_alphanumeric() || c == '_') {
                    out.push(' ');
                }
                out.push_str(&tok.to_string());
            }
        }
    }
}

/// Register a Tauri command and derive its wire signature in tests.
#[proc_macro_attribute]
pub fn command(attr: TokenStream, input: TokenStream) -> TokenStream {
    parse_macro_input!(attr as Nothing);
    let function = parse_macro_input!(input as ItemFn);
    let (vis, name) = (&function.vis, &function.sig.ident);
    let is_async = function.sig.asyncness.is_some();
    let signature = format_ident!("__sig__{name}");
    let mut args = Vec::new();
    for arg in &function.sig.inputs {
        let FnArg::Typed(arg) = arg else { continue };
        if let Type::Path(path) = &*arg.ty {
            let kind = path.path.segments.last().unwrap().ident.to_string();
            if matches!(
                kind.as_str(),
                "State" | "AppHandle" | "Window" | "WebviewWindow" | "GraphContext"
            ) {
                continue;
            }
            if kind == "Request" {
                args.push(quote!(.raw_request()));
                continue;
            }
        }
        let Pat::Ident(pat) = &*arg.pat else {
            return syn::Error::new_spanned(&arg.pat, "a wire argument needs a plain name")
                .into_compile_error()
                .into();
        };
        let (key, ty) = (pat.ident.unraw().to_string().to_lower_camel_case(), &arg.ty);
        args.push(quote!(.arg::<#ty>(#key)));
    }
    let constructor = match &function.sig.output {
        ReturnType::Default => quote!(new::<()>),
        ReturnType::Type(_, ty) => {
            let result = result_value(ty).unwrap_or(ty);
            if matches!(result, Type::Path(path) if path.path.segments.last().unwrap().ident == "Response")
            {
                quote!(bytes)
            } else {
                quote!(new::<#result>)
            }
        }
    };
    let block = &function.block;
    let mut body = String::new();
    render_tokens(quote!(#block).into(), &mut body);
    quote! {
        #[tauri::command]
        #function
        #[cfg(test)]
        #[allow(non_snake_case)]
        #vis fn #signature() -> ::tine_interface::CommandSig {
            ::tine_interface::CommandSig::#constructor(stringify!(#name))
                .meta(file!(), #is_async, #body)
                #(#args)*
        }
    }
    .into()
}

struct Entry {
    attrs: Vec<Attribute>,
    path: Path,
    forward: Option<Forward>,
}

struct Forward {
    name: Ident,
    empty_object: bool,
    link: bool,
}

impl Parse for Entry {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let attrs = input.call(Attribute::parse_outer)?;
        let path: Path = input.parse()?;
        let forward = if input.parse::<Option<Token![=>]>>()?.is_some() {
            syn::custom_keyword!(link);
            let is_link = input.parse::<Option<link>>()?.is_some();
            let name = if input.parse::<Option<Token![_]>>()?.is_some() {
                let command = &path.segments.last().unwrap().ident;
                format_ident!("{}", command.to_string().to_lower_camel_case())
            } else {
                input.parse()?
            };
            let empty_object = input.peek(syn::token::Brace);
            if empty_object {
                let empty;
                syn::braced!(empty in input);
                empty.parse::<Nothing>()?;
            }
            Some(Forward {
                name,
                empty_object,
                link: is_link,
            })
        } else {
            None
        };
        Ok(Self {
            attrs,
            path,
            forward,
        })
    }
}

type Entries = Punctuated<Entry, Token![,]>;

fn group(input: ParseStream) -> syn::Result<Entries> {
    input.parse::<Token![:]>()?;
    let content;
    syn::bracketed!(content in input);
    input.parse::<Option<Token![,]>>()?;
    content.parse_terminated(Entry::parse, Token![,])
}

fn groups(input: ParseStream) -> syn::Result<(Entries, Entries)> {
    syn::custom_keyword!(typed);
    syn::custom_keyword!(by_hand);
    input.parse::<typed>()?;
    let typed_entries = group(input)?;
    input.parse::<by_hand>()?;
    Ok((typed_entries, group(input)?))
}

/// Declare the handler, registered names, and policy memberships for all targets.
#[proc_macro]
pub fn commands(input: TokenStream) -> TokenStream {
    let (mut typed, mut by_hand) = parse_macro_input!(input with groups);
    if let Some(entry) = by_hand.iter().find(|entry| entry.forward.is_some()) {
        return syn::Error::new_spanned(&entry.path, "a forwarded command needs a wire signature")
            .into_compile_error()
            .into();
    }
    let policies = ["ordered", "refresh_read", "diagnostic", "timed"];
    let [ordered, refresh_read, diagnostic, timed] = policies.map(|policy| {
        let is_policy = |attr: &mut Attribute| {
            matches!(&attr.meta, syn::Meta::Path(path) if path.is_ident(policy))
        };
        let entries = typed.iter_mut().chain(&mut by_hand);
        entries
            .filter_map(|Entry { attrs, path, .. }| {
                attrs.extract_if(.., is_policy).next()?;
                Some(path.segments.last().unwrap().ident.to_string())
            })
            .collect::<BTreeSet<_>>()
    });
    let timing_names = timed
        .iter()
        .flat_map(|name| [name.clone(), format!("{name}.afterFocus")])
        .collect::<BTreeSet<_>>();
    let entries = typed.iter().chain(&by_hand);
    let names = entries
        .clone()
        .map(|entry| entry.path.segments.last().unwrap().ident.to_string())
        .collect::<BTreeSet<_>>();
    let names = names.iter();
    let handlers = entries.map(|Entry { attrs, path, .. }| quote!(#(#attrs)* #path));
    let signatures = typed.iter().map(
        |Entry {
             attrs,
             path,
             forward,
         }| {
            let mut path = path.clone();
            let last = path.segments.last_mut().unwrap();
            last.ident = format_ident!("__sig__{}", last.ident);
            let forward = forward.as_ref().map(
                |Forward {
                     name,
                     empty_object,
                     link,
                 }| {
                    let destination = link.then(|| quote!(.native_link()));
                    quote!(.forward(stringify!(#name), #empty_object) #destination)
                },
            );
            quote!(#(#attrs)* #path() #forward)
        },
    );
    quote! {
        pub(crate) const KNOWN_COMMANDS: &[&str] = &[#(#names),*];
        #[cfg(test)]
        const ORDERED_COMMANDS: &[&str] = &[#(#ordered),*];
        /// Commands whose own timing would only describe the recorder.
        pub(crate) const DIAGNOSTIC_COMMANDS: &[&str] = &[#(#diagnostic),*];
        #[cfg(test)]
        const TIMED_COMMANDS: &[&str] = &[#(#timed),*];
        const COMMAND_TIMING_NAMES: &[&str] = &[#(#timing_names),*];
        #[cfg(test)]
        const COMMAND_POLICY: &[(&str, &[&str])] = &[
            ("ordered", ORDERED_COMMANDS),
            ("refreshRead", &[#(#refresh_read),*]),
            ("diagnostic", DIAGNOSTIC_COMMANDS),
            ("timed", TIMED_COMMANDS),
        ];

        fn command_handler() -> impl Fn(tauri::ipc::Invoke<tauri::Wry>) -> bool + Send + Sync + 'static {
            tauri::generate_handler![#(#handlers),*]
        }

        #[cfg(test)]
        fn command_signatures() -> Vec<::tine_interface::CommandSig> {
            Vec::from([#(#signatures),*])
        }
    }
    .into()
}
