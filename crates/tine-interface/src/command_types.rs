use std::any::{type_name, TypeId};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fmt::Write as _;
use ts_rs::{Config, TypeVisitor, TS};

type RenderType = fn(&mut Declarations) -> String;

/// A command's wire signature, constructed by the command attribute in app tests.
pub struct CommandSig {
    name: &'static str,
    args: Vec<(&'static str, bool, RenderType)>,
    result: RenderType,
    forward: Option<(&'static str, bool)>,
}

impl CommandSig {
    pub fn new<T: TS + 'static>(name: &'static str) -> Self {
        let result: RenderType = if TypeId::of::<T>() == TypeId::of::<()>() {
            |_| "void".into()
        } else {
            describe::<T>
        };
        Self {
            name,
            args: Vec::new(),
            result,
            forward: None,
        }
    }

    pub fn arg<T: TS + 'static>(mut self, key: &'static str) -> Self {
        self.args.push((key, T::IS_OPTION, describe::<T>));
        self
    }

    /// Also project this signature as a positional method in the window client.
    pub fn forward(mut self, name: &'static str, empty_object: bool) -> Self {
        assert!(
            !empty_object || self.args.is_empty(),
            "{name} has a non-empty payload"
        );
        self.forward = Some((name, empty_object));
        self
    }
}

struct Declarations {
    config: Config,
    seen: HashSet<TypeId>,
    types: BTreeMap<String, (&'static str, String)>,
}

impl TypeVisitor for Declarations {
    fn visit<T: TS + 'static + ?Sized>(&mut self) {
        if !self.seen.insert(TypeId::of::<T>()) {
            return;
        }
        if T::output_path().is_some() {
            let name = T::ident(&self.config);
            let rust = type_name::<T::WithoutGenerics>();
            let (existing, _) = self
                .types
                .entry(name.clone())
                .or_insert_with(|| (rust, T::decl(&self.config)));
            assert!(*existing == rust, "{name} names both {existing} and {rust}");
        }
        T::visit_dependencies(self);
        // A root container visits the named types in its arguments here.
        T::visit_generics(self);
    }
}

fn describe<T: TS + 'static>(declarations: &mut Declarations) -> String {
    declarations.visit::<T>();
    T::name(&declarations.config)
}

fn render_forward(sig: &CommandSig, method: &str, empty_object: bool) -> String {
    let command = sig.name;
    let last_required = sig.args.iter().rposition(|(_, optional, _)| !optional);
    let mut params = Vec::new();
    let mut fields = Vec::new();
    for (index, &(key, optional, _)) in sig.args.iter().enumerate() {
        let local = match key {
            "new" => "next",
            "default" => "fallback",
            _ => key,
        };
        let ty = format!("IpcPayload<\"{command}\">[\"{key}\"]");
        if optional && last_required.is_none_or(|last| index > last) {
            params.push(format!("{local}?: {ty}"));
        } else {
            params.push(format!("{local}: {ty}"));
        }
        fields.push(if key == local {
            key.into()
        } else {
            format!("{key}: {local}")
        });
    }
    let payload = if empty_object {
        ", {}".into()
    } else if fields.is_empty() {
        String::new()
    } else {
        format!(", {{ {} }}", fields.join(", "))
    };
    format!(
        "  {method}({}) {{ return this.call(\"{command}\"{payload}); }}\n",
        params.join(", ")
    )
}

/// Render the app's TypeScript declarations and direct forwards from its registered signatures.
pub fn render_commands(mut signatures: Vec<CommandSig>, known: &[&str]) -> String {
    let mut declarations = Declarations {
        config: Config::default().with_large_int("number"),
        seen: HashSet::new(),
        types: BTreeMap::new(),
    };
    signatures.sort_unstable_by_key(|sig| sig.name);
    let typed: BTreeSet<_> = signatures.iter().map(|sig| sig.name).collect();
    let mut commands = String::from("export interface Commands {\n");
    // Keep method bodies checked against the same typed call used by the native adapters.
    let mut forwards = String::from(concat!(
        "\nexport abstract class NativePassThrough {\n",
        "  protected abstract call<K extends keyof Commands>(cmd: K, ...args: IpcCallArgs<K>): Promise<Commands[K][\"result\"]>;\n",
    ));
    let mut method_names = BTreeSet::new();
    for sig in signatures {
        if let Some((method, empty_object)) = sig.forward {
            assert!(
                method_names.insert(method),
                "duplicate window method: {method}"
            );
            forwards.push_str(&render_forward(&sig, method, empty_object));
        }
        let CommandSig {
            name, args, result, ..
        } = sig;
        let args = if args.is_empty() {
            "Record<string, never>".into()
        } else {
            let fields: Vec<_> = args
                .into_iter()
                .map(|(key, optional, describe)| {
                    let marker = if optional { "?" } else { "" };
                    format!("{key}{marker}: {}", describe(&mut declarations))
                })
                .collect();
            format!("{{ {} }}", fields.join("; "))
        };
        let result = result(&mut declarations);
        writeln!(commands, "  {name}: {{ args: {args}; result: {result} }};").unwrap();
    }
    let mut output = String::from(concat!(
        "// Generated by the app's ipc_types_are_current test.\n\n",
        "import type { IpcCallArgs, IpcPayload } from \"./backend\";\n\n",
    ));
    for (_, (_, declaration)) in declarations.types {
        writeln!(output, "export {declaration}").unwrap();
    }
    write!(output, "\n{commands}}}\n\nexport type ByHandCommand =\n  ").unwrap();
    let mut by_hand = known.iter().copied().filter(|name| !typed.contains(name));
    match by_hand.next() {
        Some(name) => write!(output, "{name:?}").unwrap(),
        None => output.push_str("never"),
    }
    for name in by_hand {
        write!(output, "\n  | {name:?}").unwrap();
    }
    output.push_str(";\n");
    output.push_str(&forwards);
    output.push_str("}\n");
    output
}
