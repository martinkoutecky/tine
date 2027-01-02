//! `make types FILE` writes the TypeScript of every type that core and window both know.
//! `make wasm FILE.wasm FOLDER` writes what the window needs to load a crate compiled to WebAssembly.
use std::{collections::BTreeMap, env, fs, path::Path, process::exit};
use ts_rs::{Config, TS, TypeVisitor};

/// The messages between core and window. What they contain comes along by itself.
/// A message is named here once: `types.visit::<doors::Wish>();`
fn messages(types: &mut Types) {
    types.visit::<doors::Opening>();
    types.visit::<doors::ToWindow>();
    types.visit::<doors::LinkTo>();
    types.visit::<doors::PrintRequest>();
    types.visit::<doors::PrintStart>();
    types.visit::<doors::PrintPayload>();
    types.visit::<doors::PublishRequest>();
    types.visit::<doors::ToPublish>();
    types.visit::<doors::PublishedSite>();
    types.visit::<doors::OnClipboard>();
    types.visit::<doors::Listed>();
    types.visit::<doors::Choice>();
    types.visit::<doors::FromWindow>();
    types.visit::<doors::ToReader>();
    types.visit::<doors::FromReader>();
    types.visit::<doors::ReaderBounds>();
    types.visit::<doors::ReaderEvent>();
    types.visit::<near::Submission>();
    // Between `near` and the rest of the window.
    types.visit::<near::Arrow>();
    types.visit::<near::Begun>();
    types.visit::<near::Done>();
    types.visit::<near::Part>();
    types.visit::<near::Stamped>();
    types.visit::<near::CodeHere>();
    types.visit::<near::Brought>();
    types.visit::<near::Copied>();
    types.visit::<near::Pastes>();
    types.visit::<near::SectionPage>();
    types.visit::<near::Waiting>();
    types.visit::<near::Waypoint>();
    types.visit::<near::Planned>();
    types.visit::<page::OwnTemplate>();
    types.visit::<page::TodaySection>();
    types.visit::<near::Children>();
    types.visit::<near::Embed>();
    types.visit::<near::QueryRow>();
    types.visit::<near::Grid>();
    types.visit::<near::Shape>();
    types.visit::<near::Folding>();
    types.visit::<near::Matches>();
    types.visit::<page::Mark>();
    types.visit::<page::Slot>();
    types.visit::<page::Sought>();
    types.visit::<page::Source>();
}

struct Types {
    config: Config,
    found: BTreeMap<String, String>,
}

impl TypeVisitor for Types {
    fn visit<T: TS + 'static + ?Sized>(&mut self) {
        if T::output_path().is_none() {
            return; // a string, a number, a list: nothing to declare; what is in a list is visited by whoever holds it
        }
        let docs = T::docs().unwrap_or_default();
        let text = format!("{docs}export {}\n", T::decl(&self.config));
        match self.found.insert(T::ident(&self.config), text.clone()) {
            None => T::visit_dependencies(self),
            Some(old) => assert!(old == text, "two types are called {}", T::ident(&self.config)),
        }
    }
}

fn find(collect: fn(&mut Types)) -> Types {
    // The messages travel as JSON, where every number is a number.
    let mut types = Types { config: Config::new().with_large_int("number"), found: BTreeMap::new() };
    collect(&mut types);
    types
}

fn text_of(types: &Types) -> String {
    let mut text = String::from("// Made from the Rust types by `bin/make types`. Don't edit.\n");
    for t in types.found.values() {
        text += "\n";
        text += t;
    }
    if types.found.is_empty() {
        text += "export {};\n";
    }
    text
}

fn wasm(from: &Path, folder: &Path) {
    let mut made = wasm_bindgen_cli_support::Bindgen::new()
        .input_path(from)
        .web(true)
        .and_then(|b| b.typescript(true).omit_default_module_path(false).remove_name_section(true).generate_output())
        .expect("wasm-bindgen reads the file");
    fs::create_dir_all(folder).expect("the folder can be made");
    let name = from.file_stem().and_then(|n| n.to_str()).expect("a file name");
    let write =
        |end: &str, bytes: &[u8]| fs::write(folder.join(format!("{name}{end}")), bytes).expect("can be written");
    write(".js", made.js().as_bytes());
    let ts = without_raw_exports(made.ts().expect("typescript was asked for"));
    let names: Vec<_> = find(messages).found.into_keys().filter(|name| ts.contains(name.as_str())).collect(); // so that near can say `unchecked_return_type = "Row[]"`
    let import = format!("import type {{ {} }} from \"../../channel/generated/types\";\n", names.join(", "));
    write(".d.ts", (if names.is_empty() { ts } else { import + &ts }).as_bytes());
    write("_bg.wasm", &made.wasm_mut().emit_wasm());
}

/// The list of raw exports is of no use to us, and its names change with the compiler: the file would change without a reason.
fn without_raw_exports(ts: &str) -> String {
    let (before, rest) = ts.split_once("export interface InitOutput {").expect("wasm-bindgen declares InitOutput");
    let (_, after) = rest.split_once("\n}").expect("and closes it");
    format!("{before}export interface InitOutput {{\n  readonly memory: WebAssembly.Memory;\n}}{after}")
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["types", file] => fs::write(file, text_of(&find(messages))).expect("the file can be written"),
        ["wasm", from, folder] => wasm(Path::new(from), Path::new(folder)),
        _ => {
            eprintln!("make types FILE | make wasm FILE.wasm FOLDER");
            exit(2);
        }
    }
}

#[cfg(test)]
#[expect(dead_code)] // the types here are only declared
mod tests {
    use super::*;

    #[derive(TS)]
    struct Name {
        writer: u32,
        count: u64,
    }

    /// Who asks.
    #[derive(TS)]
    enum From {
        Me,
        Plugin(String),
    }

    #[derive(TS)]
    struct Message {
        names: Vec<Name>,
        from: From,
    }

    #[test]
    fn a_message_brings_the_types_it_contains() {
        let made = text_of(&find(|t| t.visit::<Message>()));
        let lines: Vec<_> = made.lines().skip(1).filter(|l| !l.is_empty()).collect();
        assert_eq!(
            lines,
            [
                "/**",
                " * Who asks.",
                " */",
                r#"export type From = "Me" | { "Plugin": string };"#,
                "export type Message = { names: Array<Name>, from: From, };",
                "export type Name = { writer: number, count: number, };",
            ]
        );
    }
}
