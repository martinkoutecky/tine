use std::any::{type_name, TypeId};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fmt::Write as _;
use ts_rs::{Config, TypeVisitor, TS};

type RenderType = fn(&mut Declarations) -> String;

/// A command's wire signature, constructed by the command attribute in app tests.
pub struct CommandSig {
    name: &'static str,
    file: &'static str,
    is_async: bool,
    body: &'static str,
    args: Vec<(&'static str, bool, RenderType)>,
    raw_request: bool,
    result: RenderType,
    forward: Option<(&'static str, bool)>,
    native_link: bool,
    binary: bool,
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
            file: "",
            is_async: false,
            body: "",
            args: Vec::new(),
            raw_request: false,
            result,
            forward: None,
            native_link: false,
            binary: false,
        }
    }

    pub fn bytes(name: &'static str) -> Self {
        Self {
            result: |_| "ArrayBuffer".into(),
            binary: true,
            ..Self::new::<()>(name)
        }
    }

    /// Source file, asyncness and body tokens captured by `#[tine_interface::command]`.
    pub fn meta(mut self, file: &'static str, is_async: bool, body: &'static str) -> Self {
        self.file = file;
        self.is_async = is_async;
        self.body = body;
        self
    }

    pub fn name(&self) -> &'static str {
        self.name
    }

    pub fn file(&self) -> &'static str {
        self.file
    }

    pub fn is_async(&self) -> bool {
        self.is_async
    }

    pub fn body(&self) -> &'static str {
        self.body
    }

    pub fn arg<T: TS + 'static>(mut self, key: &'static str) -> Self {
        self.args.push((key, T::IS_OPTION, describe::<T>));
        self
    }

    /// Raw binary or base64-fallback `tauri::ipc::Request` body.
    pub fn raw_request(mut self) -> Self {
        self.raw_request = true;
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

    pub fn native_link(mut self) -> Self {
        self.native_link = true;
        self
    }
}

/// A native event and its optional direct listener on the window client.
pub struct EventSig {
    name: &'static str,
    payload: RenderType,
    method: Option<&'static str>,
    unit: bool,
    plugin: Option<&'static str>,
}

impl EventSig {
    pub fn new<T: TS + 'static>(name: &'static str, method: Option<&'static str>) -> Self {
        Self {
            name,
            payload: describe::<T>,
            method,
            unit: TypeId::of::<T>() == TypeId::of::<()>(),
            plugin: None,
        }
    }

    /// A plugin notification whose window callback ignores the wire payload.
    pub fn plugin_signal<T: TS + 'static>(
        name: &'static str,
        plugin: &'static str,
        listener: &'static str,
    ) -> Self {
        Self {
            plugin: Some(plugin),
            ..Self::new::<T>(name, Some(listener))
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
    let params = params.join(", ");
    if sig.native_link {
        format!("    {method}({params}) {{ return call(\"{command}\"{payload}); }},\n")
    } else if sig.binary {
        format!("  async {method}({params}): Promise<Uint8Array> {{ return new Uint8Array(await this.call(\"{command}\"{payload})); }}\n")
    } else {
        format!("  {method}({params}) {{ return this.call(\"{command}\"{payload}); }}\n")
    }
}

/// An additional wire type exported to `src/interface/ipc.gen.ts` (for example structured error payloads).
pub struct ExtraType(fn(&mut Declarations));

impl ExtraType {
    pub fn of<T: TS + 'static>() -> Self {
        Self(|declarations| declarations.visit::<T>())
    }
}

/// Render the app's TypeScript declarations, direct forwards and command policy.
pub fn render_ipc(
    mut signatures: Vec<CommandSig>,
    known: &[&str],
    policies: &[(&str, &[&str])],
    mut events: Vec<EventSig>,
    extra_types: &[ExtraType],
) -> String {
    let mut declarations = Declarations {
        config: Config::default().with_large_int("number"),
        seen: HashSet::new(),
        types: BTreeMap::new(),
    };
    for extra in extra_types {
        (extra.0)(&mut declarations);
    }
    signatures.sort_unstable_by_key(|sig| sig.name);
    let typed: BTreeSet<_> = signatures.iter().map(|sig| sig.name).collect();
    let mut commands = String::from("export interface Commands {\n");
    // Keep method bodies checked against the same typed call used by the native adapters.
    let mut forwards = String::from(concat!(
        "\nexport abstract class NativePassThrough {\n",
        "  protected abstract call<K extends JsonCommand>(cmd: K, ...args: IpcCallArgs<K>): Promise<Commands[K][\"result\"]>;\n",
        "  protected async onEvent<E extends WindowEventName>(event: E, cb: (payload: Events[E]) => void): Promise<() => void> {\n",
        "    const { listen }: WindowEvents = await import(\"@tauri-apps/api/event\");\n",
        "    return listen(event, (e) => cb(e.payload));\n",
        "  }\n",
    ));
    let mut method_names = BTreeSet::new();
    let mut links = String::new();
    for sig in signatures {
        if let Some((method, empty_object)) = sig.forward {
            assert!(
                method_names.insert(method),
                "duplicate window method: {method}"
            );
            let target = if sig.native_link {
                &mut links
            } else {
                &mut forwards
            };
            target.push_str(&render_forward(&sig, method, empty_object));
        }
        let CommandSig {
            name,
            args,
            raw_request,
            result,
            ..
        } = sig;
        let args = if raw_request {
            assert!(args.is_empty(), "{name} mixes raw request with named args");
            "Uint8Array | { bytesB64: string }".into()
        } else if args.is_empty() {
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
    let mut plugin_events = Vec::new();
    let mut plugin_listeners = String::new();
    events.sort_unstable_by_key(|event| event.name);
    let mut event_names = BTreeSet::new();
    for EventSig {
        name,
        payload,
        method,
        unit,
        plugin,
    } in events
    {
        assert!(event_names.insert(name), "duplicate native event: {name}");
        let payload = if unit {
            "null".into()
        } else {
            payload(&mut declarations)
        };
        writeln!(event_map, "  {name:?}: {payload};").unwrap();
        if let Some(plugin) = plugin {
            plugin_events.push(format!("{name:?}"));
            let listener = method.expect("plugin event listener name");
            writeln!(
                plugin_listeners,
                "\nexport async function {listener}(cb: () => void): Promise<() => void> {{\n  const {{ addPluginListener }} = await import(\"@tauri-apps/api/core\");\n  const listener = await addPluginListener<Events[{name:?}]>({plugin:?}, {name:?}, () => cb());\n  return () => {{ void listener.unregister(); }};\n}}"
            ).unwrap();
        } else if let Some(method) = method {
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
        "import { listen as tauriListen, type EventCallback } from \"@tauri-apps/api/event\";\n\n",
    ));
    for (_, (_, declaration)) in declarations.types {
        writeln!(output, "export {declaration}").unwrap();
    }
    write!(output, "{event_map}\n{commands}}}\n\n",).unwrap();
    output.push_str(concat!(
        "type OneName<K, All = K> = K extends unknown ? ([All] extends [K] ? true : false) : never;\n",
        "type WireArg<T> = T extends Uint8Array ? T : T extends unknown[] ? Readonly<T> : T;\n",
        "type WireArgs<T> = T extends Uint8Array ? T : { [P in keyof T]: WireArg<T[P]> };\n",
        "/** Wire values accepted by the window transport. It reads arrays without mutating them. */\n",
        "export type IpcPayload<K extends keyof Commands> = WireArgs<Commands[K][\"args\"]>;\n",
        "/** Commands whose wire payload is a JSON object (excludes raw binary `Request` bodies). */\n",
        "export type JsonCommand = { [K in keyof Commands]: Commands[K][\"args\"] extends Record<string, unknown> ? K : never }[keyof Commands];\n",
        "/** Arguments for one typed IPC command, with the optional graph-binding lease. */\n",
        "export type IpcCallArgs<K extends keyof Commands> = OneName<K> extends true\n",
        "  ? ({} extends IpcPayload<K> ? [args?: IpcPayload<K>, bindingGeneration?: number] : [args: IpcPayload<K>, bindingGeneration?: number])\n",
        "  : [never];\n",
        "/** A generated native call passed to a module that owns its request flow. */\n",
        "export type TypedCall = <K extends JsonCommand>(cmd: K, ...args: IpcCallArgs<K>) => Promise<Commands[K][\"result\"]>;\n\n",
        "export type ByHandCommand =\n  ",
    ));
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
    output.push_str("}\n\n");
    let plugins = if plugin_events.is_empty() {
        "never".into()
    } else {
        plugin_events.join(" | ")
    };
    writeln!(
        output,
        "type WindowEventName = Exclude<keyof Events, {plugins}>;"
    )
    .unwrap();
    output.push_str(concat!(
        "\nexport interface WindowEvents {\n",
        "  listen<E extends WindowEventName>(event: E, cb: EventCallback<Events[E]>): Promise<() => void>;\n",
        "  emit<E extends WindowEventName>(event: E, payload: Events[E]): Promise<void>;\n",
        "  emitTo<E extends WindowEventName>(target: string, event: E, payload: Events[E]): Promise<void>;\n",
        "}\n\n",
        "export function listenEvent<E extends WindowEventName>(event: E, cb: EventCallback<Events[E]>): Promise<() => void> {\n",
        "  return tauriListen(event, cb);\n",
        "}\n\n",
        "export async function listenWebviewEvent<E extends WindowEventName>(event: E, cb: EventCallback<Events[E]>): Promise<() => void> {\n",
        "  const { getCurrentWebviewWindow } = await import(\"@tauri-apps/api/webviewWindow\");\n",
        "  return getCurrentWebviewWindow().listen(event, cb);\n",
        "}\n",
    ));
    output.push_str(&plugin_listeners);
    writeln!(
        output,
        r#"
export function nativeLinkCommands(call: TypedCall) {{
  return {{
{links}  }};
}}

export async function invokeNativeShowKeyboard(): Promise<void> {{
  const {{ invoke }} = await import("@tauri-apps/api/core");
  await invoke("plugin:{}|showKeyboard");
}}"#,
        crate::NATIVE_INTEGRATIONS_PLUGIN,
    )
    .unwrap();
    output.push_str("\nexport const COMMAND_POLICY = {\n");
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
            vec![CommandSig::new::<()>("page_open").meta(
                "src-tauri/src/page_commands.rs",
                true,
                "{}",
            )],
            &["page_open", "save_asset"],
            &[
                ("ordered", &["page_open", "save_asset"]),
                ("refreshRead", &[]),
                ("diagnostic", &[]),
                ("timed", &["page_open"]),
            ],
            vec![],
            &[],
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
    fn binary_forward_wraps_the_wire_buffer() {
        let sig = CommandSig::bytes("read_file")
            .arg::<String>("path")
            .forward("readFile", false);
        let output = render_ipc(vec![sig], &["read_file"], &[], vec![], &[]);
        assert!(output.contains("read_file: { args: { path: string }; result: ArrayBuffer };"));
        assert!(output.contains(r#"async readFile(path: IpcPayload<"read_file">["path"]): Promise<Uint8Array> { return new Uint8Array(await this.call("read_file", { path })); }"#));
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
        let _ = render_ipc(signatures, &["first", "second"], &[], vec![], &[]);
    }

    #[test]
    fn raw_request_renders_as_self_contained_leaf() {
        let sig = CommandSig::new::<()>("copy_image")
            .meta("src-tauri/src/platform.rs", true, "{ Ok(()) }")
            .raw_request();
        assert_eq!(sig.name(), "copy_image");
        assert_eq!(sig.file(), "src-tauri/src/platform.rs");
        assert_eq!(sig.body(), "{ Ok(()) }");
        assert!(sig.is_async());
        let output = render_ipc(vec![sig], &["copy_image"], &[], vec![], &[]);
        assert!(!output.contains("from \"./backend\""));
        assert!(output.contains("export type IpcPayload<"));
        assert!(output
            .contains("copy_image: { args: Uint8Array | { bytesB64: string }; result: void };"));
        assert!(output.contains("export type ByHandCommand =\n  never;"));
    }
}
