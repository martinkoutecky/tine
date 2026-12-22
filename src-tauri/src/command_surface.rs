//! The registered Tauri command surface, as data.
//!
//! **Question answered.** [`is_known_command`] — is this string the name of a
//! command `lib.rs` registers? The diagnostic recorder uses it so a frontend
//! IPC timing event can carry a command name without ever carrying free text
//! (I-5). The command list in `lib.rs` generates these names for all targets.

use crate::KNOWN_COMMANDS;

/// Whether this is exactly a registered command name. O(log n); pure.
pub(crate) fn is_known_command(name: &str) -> bool {
    KNOWN_COMMANDS.binary_search(&name).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    #[test]
    fn free_text_is_not_a_command() {
        assert!(KNOWN_COMMANDS.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(is_known_command("page_submit"));
        assert!(!is_known_command("My secret page"));
        assert!(!is_known_command(""));
    }

    #[test]
    fn ipc_types_are_current() {
        let signatures = crate::command_signatures();
        let mut sync_commands: Vec<&str> = signatures
            .iter()
            .filter(|sig| !sig.is_async())
            .map(tine_interface::CommandSig::name)
            .collect();
        sync_commands.sort_unstable();
        let mut policies = crate::COMMAND_POLICY.to_vec();
        policies.push(("sync", &sync_commands));
        let file = tine_interface::render_ipc(
            signatures,
            KNOWN_COMMANDS,
            &policies,
            crate::event_surface::signatures(),
            &[
                tine_interface::ExtraType::of::<crate::commands::rewrite_error::RenameRefusal>(),
                tine_interface::ExtraType::of::<tine_names::ResolvedWire>(),
            ],
        );
        let (_, commands) = file.split_once("export interface Commands {\n").unwrap();
        let (typed, by_hand) = commands.split_once("}\n\ntype OneName<").unwrap();
        let (_, by_hand) = by_hand.split_once("export type ByHandCommand =\n").unwrap();
        let (by_hand, _) = by_hand
            .split_once("\nexport abstract class NativePassThrough")
            .unwrap();
        let typed: BTreeSet<_> = typed
            .lines()
            .map(|line| line.trim().split_once(':').unwrap().0)
            .collect();
        let by_hand: BTreeSet<_> = by_hand.split('"').skip(1).step_by(2).collect();
        assert!(
            by_hand.is_empty(),
            "all commands have wire signatures: {by_hand:?}"
        );
        assert_eq!(typed.into_iter().collect::<Vec<_>>(), KNOWN_COMMANDS);

        if std::env::var("TINE_REGENERATE_IPC").as_deref() == Ok("1") {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../src/interface/ipc.gen.ts");
            std::fs::write(path, file).expect("write src/interface/ipc.gen.ts");
        } else {
            assert!(
                file == include_str!("../../src/interface/ipc.gen.ts"),
                "src/interface/ipc.gen.ts is stale. Run cargo test -p tine ipc_types_are_current with TINE_REGENERATE_IPC=1."
            );
        }
    }
}
