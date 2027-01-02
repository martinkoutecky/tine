//! Only synthetic graphs, in the same disposable homes as the CLI suite.
use conformance::cli::Tine;
use doors::{Begin, First, FromWindow, IsAt, Opened, Show, Start, ToWindow};
use page::GivenId;
use std::process::ExitCode;
use std::sync::mpsc::channel;
use std::time::Duration;
use store::{Entry, Errand, FilePath, Message};

const WAIT: Duration = Duration::from_secs(10);

pub(super) fn listed(path: &str, target: &str) -> bool {
    let tine = Tine::new(&std::env::current_exe().unwrap());
    let g = tine.empty();
    let link = g.path.join(path);
    let to = link.parent().unwrap().join(target);
    g.write(to.strip_prefix(&g.path).unwrap().to_str().unwrap(), b"- target\n");
    conformance::system::symlink(target, link).unwrap();
    let (tx, rx) = channel::<Message>();
    let (store, opened) = store::open(&g.path, &g.path.with_file_name("drawers"), false, tx).unwrap();
    store.close();
    assert!(rx.iter().any(|m| m == Message::Closed));
    assert!(opened.files.iter().any(|f| g.path.join(f.as_str()) == to));
    opened.files.iter().any(|f| f.as_str() == path)
}

pub(super) fn deleted(file: &str) -> String {
    let tine = Tine::new(&std::env::current_exe().unwrap());
    let g = tine.graph(&[(file, "- old\n")]);
    let (tx, rx) = channel::<Message>();
    let (store, _) = store::open(&g.path, &g.path.with_file_name("drawers"), false, tx).unwrap();
    let path = FilePath::new(file).unwrap();
    store.read(std::slice::from_ref(&path));
    loop {
        match rx.recv_timeout(WAIT).unwrap() {
            Message::Read(_, from) => {
                let errand = Errand { path: path.clone(), from: from.unwrap(), to: None };
                store.log(Entry { errands: vec![errand], ..Entry::default() });
                store.hurry(None);
            }
            Message::Finished(_, _, _) => break,
            Message::Failed(_, why) | Message::Late(_, _, why) => panic!("{why:?}"),
            _ => {}
        }
    }
    store.close();
    assert!(rx.iter().any(|m| m == Message::Closed));
    g.tree().into_iter().find(|(_, bytes)| bytes == b"- old\n").unwrap().0
}

pub(super) fn link(what: &str, name: &str, graph: Option<&str>) -> String {
    let tine = Tine::new(&std::env::current_exe().unwrap());
    let g = tine.empty();
    if let Some(graph) = graph {
        g.write("logseq/tine-graph-id", graph.as_bytes());
    } else {
        // The store does not assign an id to a graph under Git.
        std::fs::create_dir(g.path.join(".git")).unwrap();
    }
    let block = what == "block";
    let page = if block { "Example" } else { name };
    let text = if block { format!("- here\n  id:: {name}\n") } else { "- here\n".into() };
    let page::FileFor::Free(file) = page::Directory::new(&page::Settings::default()).file_for(page) else { panic!() };
    g.write(&file, text.as_bytes());
    let current = g.json(&["--conformance-window", page, if block { name } else { "" }]).unwrap();
    current[if block { "block_url" } else { "url" }].as_str().unwrap().into()
}

// Child of the CLI harness. Stand in for the window telling the core where it is.
// The actual command makes the links and prints its own JSON.
pub(crate) fn in_window() -> ExitCode {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let [flag, path, json, _, name, id] = &args[..] else { panic!() };
    let started = doors::start([flag.clone(), path.clone()].into_iter(), || None);
    let Start::App(all, First::Graph { opened: Opened { windows, .. }, .. }) = started else { panic!() };
    let show = Show::Page(name.clone());
    let window = windows.planned(Begin::With(show.clone())).name;
    let (_, news) = windows.opened(&window).unwrap();
    let mut at = IsAt { show, page: None, block: None };
    if !id.is_empty() {
        windows.hear(&window, vec![FromWindow::PageOfBlock(GivenId::of(id))]);
        loop {
            if let ToWindow::News(acts::News::BlockIs { at: found, .. }) = news.recv_timeout(WAIT).unwrap() {
                let (page, block) = found.unwrap();
                at.page = Some(page);
                at.block = Some(block);
                break;
            }
        }
    }
    windows.hear(&window, vec![FromWindow::IsAt(at)]);
    // The store publishes the socket address asynchronously. Page current only asks if it's already there.
    let drawers = std::path::PathBuf::from(std::env::var_os("XDG_DATA_HOME").unwrap()).join("net.tine.next");
    let until = std::time::Instant::now() + WAIT;
    while store::outside::address(path.as_ref(), &drawers).is_none() {
        assert!(std::time::Instant::now() < until, "no address");
        std::thread::sleep(Duration::from_millis(1));
    }
    let command = [flag.clone(), path.clone(), json.clone(), "page".into(), "current".into()];
    let Start::Done(exit) = doors::start(command.into_iter(), || None) else { panic!() };
    windows.closed(&window);
    all.close();
    exit
}
