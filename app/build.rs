fn main() {
    // `bin/make app` puts the window's files there first. Clippy needs only that the folder exists.
    std::fs::create_dir_all("../ui/dist").expect("ui/dist can be made");
    // The folder too: a fresh copy of the tree has none, though cargo still has what it built from another copy.
    for path in ["permissions", "capabilities", "src/main.rs", "../ui/dist"] {
        println!("cargo:rerun-if-changed={path}");
    }
    every_command_is_allowed_to_somebody();
    tauri_build::build();
}

/// The commands stand in two lists, as one is Tauri's and the other says who may call which. One that stands only in the first would
/// be refused when it is called, and nobody would be told.
fn every_command_is_allowed_to_somebody() {
    let read = |path| std::fs::read_to_string(path).expect(path);
    let (program, permissions) = (read("src/main.rs"), read("permissions/tine.toml"));
    let handled =
        program.split_once("generate_handler![").and_then(|(_, rest)| rest.split_once(']')).expect("the commands");
    let mut handled: Vec<_> = handled.0.split(',').filter_map(|c| c.rsplit("::").next()).map(str::trim).collect();
    let lists = permissions.split("commands.allow = [").skip(1).filter_map(|rest| rest.split(']').next());
    let mut allowed: Vec<_> = lists.flat_map(|list| list.split('"').skip(1).step_by(2)).collect();
    handled.retain(|command| !command.is_empty());
    for list in [&mut handled, &mut allowed] {
        list.sort_unstable();
        list.dedup();
    }
    assert_eq!(handled, allowed, "left: `generate_handler!` in app/src/main.rs; right: app/permissions/tine.toml");
}
