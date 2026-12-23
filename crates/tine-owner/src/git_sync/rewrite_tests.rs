//! GH #1109: which address sync contacts when Git's settings rewrite the
//! stored one. Every rule lives in a throwaway home folder or the fixture.
use super::*;

/// Only the settings under `home` apply, to libgit2 and to the fixture's git.
/// Process-wide, so the caller runs in a child of its own.
fn only_settings_under(home: &Path) {
    use git2::ConfigLevel::{Global, ProgramData, System, XDG};
    let empty = home.join("empty");
    fs::create_dir(&empty).unwrap();
    for (level, dir) in [
        (Global, home),
        (System, &empty),
        (XDG, &empty),
        (ProgramData, &empty),
    ] {
        // SAFETY: the child runs one test, before it opens any repository.
        unsafe { git2::opts::set_search_path(level, dir) }.unwrap();
    }
    std::env::set_var("GIT_CONFIG_NOSYSTEM", "1");
    std::env::set_var("GIT_CONFIG_GLOBAL", empty.join("none"));
}

#[test]
fn no_rewrite_rule_moves_a_token_a_push_or_a_clone_off_the_checked_address() {
    if tine_store::test_binary::isolated_cost_case(concat!(
        module_path!(),
        "::no_rewrite_rule_moves_a_token_a_push_or_a_clone_off_the_checked_address"
    )) {
        return;
    }
    let home = tempdir();
    only_settings_under(home.path());
    let f = Fixture::new();
    let elsewhere = Fixture::new();
    let checked = Server::start(&f, "auth", "");
    let sink = Server::start(&elsewhere, "auth", "");
    track(&f.repo, &checked.remote());
    let global = home.path().join(".gitconfig");
    let included = home.path().join("included");
    let include = format!(
        "[include]\n\tpath = {}\n",
        included.display().to_string().replace('\\', "/")
    );
    let local = f.repo.path().join("config");
    let own = fs::read_to_string(&local).unwrap();
    let mut failures = Vec::new();
    let mut n = 0;
    for target in [format!("{}/", sink.url), "ssh://git@127.0.0.1:1/".into()] {
        for kind in ["insteadOf", "pushInsteadOf"] {
            let rule = format!("[url \"{target}\"]\n\t{kind} = {}/\n", checked.url);
            fs::write(&included, &rule).unwrap();
            for (place, user, repository) in [
                ("global", rule.as_str(), ""),
                ("included from global", include.as_str(), ""),
                ("repository", "", rule.as_str()),
                ("included from repository", "", include.as_str()),
            ] {
                n += 1;
                let case = format!("{kind} to {target}, {place}");
                fs::write(&global, user).unwrap();
                fs::write(&local, format!("{own}{repository}")).unwrap();
                let tip = commit(&f.repo, &format!("- edit {n}\n"));
                let run = |act: &dyn Fn(Operation) -> Outcome| {
                    let (op, credentials) = checked.operation(Some("fixture-token"));
                    (act(op), credentials.calls.load(Ordering::Relaxed))
                };
                let root = home.path().join(format!("cloned-{n}"));
                for (what, got) in [
                    ("push", run(&|op| op.push_upstream(&f.root))),
                    ("fetch", run(&|op| op.fetch(&f.root))),
                    ("clone", run(&|op| op.clone_graph(&checked.remote(), &root))),
                ] {
                    if got != (Outcome::UpToDate, 1) {
                        failures.push(format!("{case}: {what}: {got:?}"));
                    }
                }
                if f.bare.refname_to_id("refs/heads/main").unwrap() != tip {
                    failures.push(format!("{case}: the push is not at the checked address"));
                }
                if let Ok(clone) = Repository::open(&root) {
                    let config = clone.config().unwrap().open_level(git2::ConfigLevel::Local);
                    assert_eq!(
                        config.unwrap().get_string("remote.origin.url").unwrap(),
                        checked.remote(),
                        "{case}: the clone keeps the address it was given"
                    );
                }
                // The part that must hold whatever sync answers.
                assert!(sink.requests().is_empty(), "{case}: {:?}", sink.requests());
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn a_remote_that_a_rule_did_change_is_refused_and_the_rules_stay_in_force_elsewhere() {
    let f = Fixture::new();
    for kind in ["insteadOf", "pushInsteadOf"] {
        let key = format!("url.file:///elsewhere/.{kind}");
        let mut config = f.repo.config().unwrap();
        config.set_str(&key, "file:///").unwrap();
        assert!(remote_at(&f.repo, None, &f.url).is_ok(), "{kind}");
        // The repository reads its own config again, rule included.
        let rewritten = f.repo.remote_anonymous(&f.url).unwrap();
        let refusal = only_at(rewritten, &f.url).err().expect(kind);
        assert!(refusal.message().contains("insteadOf"), "{refusal}");
        config.remove(&key).unwrap();
    }
}

#[test]
fn a_stored_ssh_address_is_named_as_one() {
    let f = Fixture::new();
    for url in [
        "ssh://git@example.invalid/me/notes.git",
        "git+ssh://git@example.invalid/me/notes.git",
        "git@example.invalid:me/notes.git",
    ] {
        track(&f.repo, url);
        assert_eq!(remote(&f.root, &GIT), Err(Outcome::SshAddress), "{url}");
        assert_eq!(operation().fetch(&f.root), Outcome::SshAddress, "{url}");
        assert_eq!(operation().push_upstream(&f.root), Outcome::SshAddress);
    }
    for url in [
        "/srv/notes.git",
        "./a:b",
        "C:\\notes.git",
        "http://a.invalid/b",
    ] {
        track(&f.repo, url);
        assert!(
            matches!(operation().fetch(&f.root), Outcome::Refused(_)),
            "{url}"
        );
    }
}
