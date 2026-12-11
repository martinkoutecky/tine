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

/// A native event and its optional direct listener on the window client.
pub struct EventSig {
    name: &'static str,
    payload: RenderType,
    method: Option<&'static str>,
    unit: bool,
}

impl EventSig {
    pub fn new<T: TS + 'static>(name: &'static str, method: Option<&'static str>) -> Self {
        Self {
            name,
            payload: describe::<T>,
            method,
            unit: TypeId::of::<T>() == TypeId::of::<()>(),
        }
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

/// Render the app's TypeScript declarations, direct forwards and command policy.
pub fn render_ipc(
    mut signatures: Vec<CommandSig>,
    known: &[&str],
    policies: &[(&str, &[&str])],
    mut events: Vec<EventSig>,
) -> String {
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
        "  protected async onEvent<E extends keyof Events>(event: E, cb: (payload: Events[E]) => void): Promise<() => void> {\n",
        "    return (await import(\"@tauri-apps/api/event\")).listen<Events[E]>(event, (e) => cb(e.payload));\n",
        "  }\n",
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
    let mut event_map = String::from("\nexport interface Events {\n");
    events.sort_unstable_by_key(|event| event.name);
    let mut event_names = BTreeSet::new();
    for EventSig {
        name,
        payload,
        method,
        unit,
    } in events
    {
        assert!(event_names.insert(name), "duplicate native event: {name}");
        let payload = if unit {
            "null".into()
        } else {
            payload(&mut declarations)
        };
        writeln!(event_map, "  {name:?}: {payload};").unwrap();
        if let Some(method) = method {
            assert!(
                method_names.insert(method),
                "duplicate window method: {method}"
            );
            let (params, callback) = if unit {
                (String::new(), "() => cb()")
            } else {
                (format!("payload: Events[{name:?}]"), "cb")
            };
            writeln!(
                forwards,
                "  {method}(cb: ({params}) => void) {{ return this.onEvent({name:?}, {callback}); }}"
            ).unwrap();
        }
    }
    event_map.push_str("}\n");
    let mut output = String::from(concat!(
        "// Generated by the app's ipc_types_are_current test.\n\n",
        "import type { IpcCallArgs, IpcPayload } from \"./backend\";\n\n",
    ));
    for (_, (_, declaration)) in declarations.types {
        writeln!(output, "export {declaration}").unwrap();
    }
    write!(
        output,
        "{event_map}\n{commands}}}\n\nexport type ByHandCommand =\n  "
    )
    .unwrap();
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
    output.push_str("}\n\nexport const COMMAND_POLICY = {\n");
    for (policy, members) in policies {
        writeln!(
            output,
            "  {policy}: new Set({members:?}) as ReadonlySet<string>,"
        )
        .unwrap();
    }
    output.push_str("} as const;\n");
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_policy_for_typed_and_handwritten_commands() {
        let output = render_ipc(
            vec![CommandSig::new::<()>("page_open")],
            &["page_open", "save_asset"],
            &[
                ("ordered", &["page_open", "save_asset"]),
                ("refreshRead", &[]),
                ("diagnostic", &[]),
                ("timed", &["page_open"]),
            ],
            vec![],
        );
        assert!(output.contains("export type ByHandCommand =\n  \"save_asset\";"));
        assert_eq!(
            output
                .split_once("export const COMMAND_POLICY = ")
                .unwrap()
                .1,
            concat!(
                "{\n",
                "  ordered: new Set([\"page_open\", \"save_asset\"]) as ReadonlySet<string>,\n",
                "  refreshRead: new Set([]) as ReadonlySet<string>,\n",
                "  diagnostic: new Set([]) as ReadonlySet<string>,\n",
                "  timed: new Set([\"page_open\"]) as ReadonlySet<string>,\n",
                "} as const;\n",
            ),
        );
    }

    #[test]
    fn forward_preserves_wire_keys_and_positional_optionality() {
        let signature = CommandSig::new::<()>("example")
            .arg::<Option<String>>("new")
            .arg::<String>("value")
            .arg::<Option<String>>("default");
        assert_eq!(
            render_forward(&signature, "example", false),
            concat!(
                "  example(next: IpcPayload<\"example\">[\"new\"], value: IpcPayload<\"example\">[\"value\"], ",
                "fallback?: IpcPayload<\"example\">[\"default\"]) { return this.call(\"example\", ",
                "{ new: next, value, default: fallback }); }\n",
            ),
        );
    }

    #[test]
    #[should_panic(expected = "example has a non-empty payload")]
    fn forward_rejects_an_explicit_empty_object_for_a_nonempty_payload() {
        let _ = CommandSig::new::<()>("example")
            .arg::<String>("key")
            .forward("example", true);
    }

    #[test]
    #[should_panic(expected = "duplicate window method: example")]
    fn rendering_rejects_duplicate_window_methods() {
        let signatures = vec![
            CommandSig::new::<()>("first").forward("example", false),
            CommandSig::new::<()>("second").forward("example", false),
        ];
        let _ = render_ipc(signatures, &["first", "second"], &[], vec![]);
    }
}
