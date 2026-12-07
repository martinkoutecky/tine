use heck::ToLowerCamelCase;
use proc_macro::TokenStream;
use quote::{format_ident, quote, ToTokens};
use std::collections::BTreeSet;
use syn::ext::IdentExt;
use syn::parse::{Nothing, Parse, ParseStream};
use syn::punctuated::Punctuated;
use syn::{
    parse_macro_input, Attribute, FnArg, GenericArgument, ItemFn, Pat, Path, PathArguments,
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

/// Register a Tauri command and derive its wire signature in tests.
#[proc_macro_attribute]
pub fn command(attr: TokenStream, input: TokenStream) -> TokenStream {
    parse_macro_input!(attr as Nothing);
    let function = parse_macro_input!(input as ItemFn);
    let (vis, name) = (&function.vis, &function.sig.ident);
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
        }
        let Pat::Ident(pat) = &*arg.pat else {
            return syn::Error::new_spanned(&arg.pat, "a wire argument needs a plain name")
                .into_compile_error()
                .into();
        };
        let (key, ty) = (pat.ident.unraw().to_string().to_lower_camel_case(), &arg.ty);
        args.push(quote!(.arg::<#ty>(#key)));
    }
    let result = match &function.sig.output {
        ReturnType::Default => quote!(()),
        ReturnType::Type(_, ty) => result_value(ty).unwrap_or(ty).to_token_stream(),
    };
    quote! {
        #[tauri::command]
        #function
        #[cfg(test)]
        #[allow(non_snake_case)]
        #vis fn #signature() -> ::tine_interface::CommandSig {
            ::tine_interface::CommandSig::new::<#result>(stringify!(#name)) #(#args)*
        }
    }
    .into()
}

struct Entry {
    attrs: Vec<Attribute>,
    path: Path,
}

impl Parse for Entry {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        Ok(Self {
            attrs: input.call(Attribute::parse_outer)?,
            path: input.parse()?,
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

/// Declare the registered handler and the sorted diagnostic names for all targets.
#[proc_macro]
pub fn commands(input: TokenStream) -> TokenStream {
    let (typed, by_hand) = parse_macro_input!(input with groups);
    let entries = typed.iter().chain(&by_hand);
    let names = entries
        .clone()
        .map(|entry| entry.path.segments.last().unwrap().ident.to_string())
        .collect::<BTreeSet<_>>();
    let names = names.iter();
    let handlers = entries.map(|Entry { attrs, path }| quote!(#(#attrs)* #path));
    let signatures = typed.iter().map(|Entry { attrs, path }| {
        let mut path = path.clone();
        let last = path.segments.last_mut().unwrap();
        last.ident = format_ident!("__sig__{}", last.ident);
        quote!(#(#attrs)* #path())
    });
    quote! {
        pub(crate) const KNOWN_COMMANDS: &[&str] = &[#(#names),*];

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
