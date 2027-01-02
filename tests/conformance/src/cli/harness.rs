//! A graph copy of its own, a home of its own, and one command at a time.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::fixtures;
use crate::report::Fail;

pub struct Tine {
    program: PathBuf,
    timeout: Duration,
    keep: bool,
}

impl Tine {
    pub fn new(program: &Path) -> Tine {
        let program = program.canonicalize().unwrap_or_else(|e| panic!("{}: {e}", program.display()));
        let secs = std::env::var("CONFORMANCE_TIMEOUT").ok().and_then(|s| s.parse().ok()).unwrap_or(30);
        Tine {
            program,
            timeout: Duration::from_secs(secs),
            keep: std::env::var_os("CONFORMANCE_KEEP").is_some_and(|v| !v.is_empty()),
        }
    }

    /// An empty graph folder.
    pub fn empty(&self) -> Graph<'_> {
        static N: AtomicUsize = AtomicUsize::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!("tine-conf-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for d in ["graph", "home", "tmp"] {
            std::fs::create_dir_all(root.join(d)).expect("temporary folder");
        }
        std::fs::write(
            root.join("home/.gitconfig"),
            "[user]\n\tname = Tester\n\temail = tester@example.org\n[init]\n\tdefaultBranch = main\n",
        )
        .unwrap();
        Graph { tine: self, path: root.join("graph"), root, shown: AtomicBool::new(false) }
    }

    /// A fresh copy of a folder under `fixtures/`.
    pub fn copy(&self, fixture: &str) -> Graph<'_> {
        let g = self.empty();
        copy_tree(&fixtures::dir().join(fixture), &g.path);
        g
    }

    /// A graph made of these files.
    pub fn graph(&self, files: &[(&str, &str)]) -> Graph<'_> {
        let g = self.empty();
        for (path, content) in files {
            g.write(path, content.as_bytes());
        }
        g
    }
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap_or_else(|e| panic!("{}: {e}", from.display())) {
        let e = e.unwrap();
        let (src, dst, kind) = (e.path(), to.join(e.file_name()), e.file_type().unwrap());
        if kind.is_dir() {
            copy_tree(&src, &dst);
        } else if kind.is_symlink() {
            link(&std::fs::read_link(&src).unwrap(), &dst);
        } else {
            std::fs::copy(&src, &dst).unwrap();
        }
    }
}

/// A link to a file. Windows makes one only for an administrator, or when its developer mode is on.
pub fn link(target: &Path, at: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, at).unwrap();
    #[cfg(windows)]
    std::os::windows::fs::symlink_file(target, at).unwrap();
}

/// Who may do what with it, as Unix counts it. Windows has no such thing, and there nothing is changed.
pub fn set_mode(_path: &Path, _mode: u32) {
    #[cfg(unix)]
    std::fs::set_permissions(_path, std::os::unix::fs::PermissionsExt::from_mode(_mode)).unwrap();
}

pub type Tree = BTreeMap<String, Vec<u8>>;

pub struct Graph<'a> {
    tine: &'a Tine,
    root: PathBuf,
    pub path: PathBuf,
    shown: AtomicBool,
}

impl Drop for Graph<'_> {
    fn drop(&mut self) {
        self.end_servers();
        if self.tine.keep {
            if self.shown.load(Ordering::Relaxed) {
                println!("    kept: {}", self.path.display());
            }
        } else {
            // A case may have taken away write permission.
            let _ = Command::new("chmod").args(["-R", "u+w"]).arg(&self.root).status();
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }
}

impl Graph<'_> {
    /// A command may have left a server behind, which would live on for minutes. It is asked to end, else killed.
    fn end_servers(&self) {
        let there = || -> Vec<String> {
            let processes = std::fs::read_dir("/proc").into_iter().flatten().flatten();
            let of_this = |id: &String| {
                let Ok(line) = std::fs::read(format!("/proc/{id}/cmdline")) else { return false };
                let words: Vec<&[u8]> = line.split(|b| *b == 0).collect();
                words.contains(&b"serve".as_slice()) && words.contains(&self.path.as_os_str().as_encoded_bytes())
            };
            processes.filter_map(|p| p.file_name().into_string().ok()).filter(of_this).collect()
        };
        if there().is_empty() {
            return;
        }
        let (mut stop, _) = self.command(&["serve", &self.path.to_string_lossy(), "--stop"], &How::default());
        if let Ok(mut stop) = stop.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
            let _ = wait(&mut stop, Duration::from_secs(5));
        }
        for _ in 0..50 {
            if there().is_empty() {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        for id in there() {
            println!("    `serve --stop` did not end process {id}; killed");
            let _ = Command::new("kill").args(["-9", &id]).status();
        }
    }
}

pub struct Out {
    /// The command as one would type it, for messages.
    pub line: String,
    /// -1: killed by a signal or for taking too long.
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
}

impl Out {
    pub fn report(&self) -> String {
        format!(
            "command: {}\nexit: {}\nstdout: {:?}\nstderr: {:?}",
            self.line,
            self.code,
            cut(&self.stdout),
            cut(&self.stderr)
        )
    }
    pub fn wrong(&self, what: impl std::fmt::Display) -> Fail {
        Fail::Wrong(format!("{what}\n{}", self.report()))
    }
    pub fn exit(self, code: i32) -> Result<Out, Fail> {
        if self.code == code {
            Ok(self)
        } else {
            Err(self.wrong(format!("wanted exit {code}")))
        }
    }
    /// The one line of JSON on standard output (on standard error for a failure).
    pub fn json(&self) -> Result<Value, Fail> {
        let s = if self.code == 0 { &self.stdout } else { &self.stderr };
        if s.trim_end_matches('\n').contains('\n') {
            return Err(self.wrong("--json wants one line"));
        }
        let v: Value = serde_json::from_str(s.trim()).map_err(|e| self.wrong(format!("not JSON: {e}")))?;
        if v["schema"] != "tine.cli/1" {
            return Err(self.wrong("wanted \"schema\":\"tine.cli/1\""));
        }
        Ok(v)
    }
}

pub fn cut(s: &str) -> String {
    if s.len() <= 600 {
        return s.into();
    }
    let end = (0..=600).rev().find(|&i| s.is_char_boundary(i)).unwrap();
    format!("{}... ({} bytes)", &s[..end], s.len())
}

#[derive(Default)]
pub struct How<'a> {
    pub stdin: &'a str,
    pub env: &'a [(&'a str, &'a str)],
    /// Run from here (inside the graph copy) and without `-g`.
    pub cwd: Option<&'a str>,
    /// Without `-g`.
    pub no_graph: bool,
}

impl<'a> Graph<'a> {
    fn command(&self, args: &[&str], how: &How) -> (Command, String) {
        let mut c = Command::new(&self.tine.program);
        // Nothing of the person who runs the tests reaches the program.
        c.env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("HOME", self.root.join("home"))
            .env("XDG_CONFIG_HOME", self.root.join("home/config"))
            .env("XDG_DATA_HOME", self.root.join("home/data"))
            .env("XDG_STATE_HOME", self.root.join("home/state"))
            .env("XDG_CACHE_HOME", self.root.join("home/cache"))
            .env("XDG_RUNTIME_DIR", self.root.join("tmp"))
            .env("TMPDIR", self.root.join("tmp"))
            .env("LANG", "C.UTF-8")
            .env("LC_ALL", "C.UTF-8")
            .env("TZ", "UTC")
            .envs(how.env.iter().copied());
        let mut line = String::from("tine");
        if how.cwd.is_none() && !how.no_graph {
            c.arg("-g").arg(&self.path);
            line.push_str(" -g <GRAPH>");
        }
        c.current_dir(self.path.join(how.cwd.unwrap_or(".")));
        c.args(args);
        for a in args {
            let plain = !a.is_empty() && a.chars().all(|c| c.is_alphanumeric() || "-_./~=".contains(c));
            line.push(' ');
            line.push_str(&if plain { a.to_string() } else { format!("{a:?}") });
        }
        for (k, v) in how.env {
            line = format!("{k}={v:?} {line}");
        }
        (c, line)
    }

    pub fn run(&self, args: &[&str]) -> Out {
        self.run_how(args, How::default())
    }

    pub fn run_how(&self, args: &[&str], how: How) -> Out {
        self.shown.store(true, Ordering::Relaxed);
        let (mut c, line) = self.command(args, &how);
        c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = match c.spawn() {
            Ok(child) => child,
            Err(e) => return Out { line, code: -1, stdout: String::new(), stderr: format!("cannot start: {e}") },
        };
        let mut input = child.stdin.take().unwrap();
        let data = how.stdin.to_string();
        std::thread::spawn(move || input.write_all(data.as_bytes()));
        let out = reader(child.stdout.take().unwrap());
        let err = reader(child.stderr.take().unwrap());
        let code = wait(&mut child, self.tine.timeout);
        let get = |r: std::sync::mpsc::Receiver<String>| {
            // A server left behind by the command may hold the pipe open.
            r.recv_timeout(Duration::from_secs(2)).unwrap_or_else(|_| "<pipe left open>".into())
        };
        let (stdout, mut stderr) = (get(out), get(err));
        if code.is_none() {
            stderr.push_str("<killed: took too long>");
        }
        Out { line, code: code.unwrap_or(-1), stdout, stderr }
    }

    /// Starts a command and leaves it running.
    pub fn start(&self, args: &[&str]) -> Result<Running, Fail> {
        self.shown.store(true, Ordering::Relaxed);
        let (mut c, line) = self.command(args, &How::default());
        c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        Ok(Running(c.spawn().map_err(|e| format!("{line}: cannot start: {e}"))?))
    }

    /// Exit 0 or the case fails.
    pub fn ok(&self, args: &[&str]) -> Result<Out, Fail> {
        self.run(args).exit(0)
    }

    /// `--json` and exit 0.
    pub fn json(&self, args: &[&str]) -> Result<Value, Fail> {
        let mut all = vec!["--json"];
        all.extend_from_slice(args);
        self.ok(&all)?.json()
    }

    /// A refusal or other failure: the exit code, `tine: <code>[:<reason>]:`, and every file as before.
    pub fn refused(&self, args: &[&str], exit: i32, start: &str) -> Result<Out, Fail> {
        let before = self.tree();
        let o = self.run(args).exit(exit)?;
        if !o.stderr.starts_with(start) {
            return Err(o.wrong(format!("standard error should begin {start:?}")));
        }
        self.only_changed(&before, &[]).map_err(|e| o.wrong(e))?;
        Ok(o)
    }

    pub fn write(&self, path: &str, content: &[u8]) {
        let p = self.path.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, content).unwrap();
    }

    pub fn read(&self, path: &str) -> Option<Vec<u8>> {
        std::fs::read(self.path.join(path)).ok()
    }

    pub fn file_is(&self, path: &str, wanted: Option<&[u8]>) -> Result<(), Fail> {
        let given = self.read(path);
        if given.as_deref() == wanted {
            return Ok(());
        }
        let show = |b: Option<&[u8]>| match b {
            Some(b) => format!("{:?}", cut(&String::from_utf8_lossy(b))),
            None => "no such file".into(),
        };
        Err(Fail::Wrong(format!("file {path}\nwanted: {}\ngiven:  {}", show(wanted), show(given.as_deref()))))
    }

    /// All files of the graph (a link as where it points; Git's own folder left out).
    pub fn tree(&self) -> Tree {
        fn walk(root: &Path, dir: &Path, out: &mut Tree) {
            let Ok(entries) = std::fs::read_dir(dir) else { return };
            for e in entries.flatten() {
                let (p, Ok(kind)) = (e.path(), e.file_type()) else { continue };
                let name = p.strip_prefix(root).unwrap().to_string_lossy().into_owned();
                if name == ".git" {
                } else if kind.is_dir() {
                    walk(root, &p, out);
                } else if kind.is_symlink() {
                    let to = std::fs::read_link(&p).unwrap_or_default();
                    out.insert(name, format!("link to {}", to.display()).into_bytes());
                } else {
                    out.insert(name, std::fs::read(&p).unwrap_or_default());
                }
            }
        }
        let mut out = Tree::new();
        walk(&self.path, &self.path, &mut out);
        out
    }

    /// Nothing but `allowed` differs from `before`. Tine's own files (`logseq/.tine-tmp`, `logseq/.tine-next-*`, the graph's id) do not count,
    /// nor what goes into the trash.
    pub fn only_changed(&self, before: &Tree, allowed: &[&str]) -> Result<(), String> {
        let after = self.tree();
        let mut names: Vec<&String> = before.keys().chain(after.keys()).collect();
        names.sort();
        names.dedup();
        for n in names {
            let own = ["logseq/.tine-tmp/", "logseq/.tine-next-"].iter().any(|own| n.starts_with(own))
                || n == "logseq/tine-graph-id";
            let trashed = n.starts_with("logseq/.recycle/") && !before.contains_key(n);
            if own || trashed || allowed.contains(&n.as_str()) || before.get(n) == after.get(n) {
                continue;
            }
            let what = match (before.get(n), after.get(n)) {
                (None, _) => "appeared",
                (_, None) => "is gone",
                _ => "changed",
            };
            let text = after.get(n).map(|b| cut(&String::from_utf8_lossy(b))).unwrap_or_default();
            return Err(format!("file {n} {what}, though it should be left alone; now: {text:?}"));
        }
        Ok(())
    }
}

fn reader(mut from: impl Read + Send + 'static) -> std::sync::mpsc::Receiver<String> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut b = Vec::new();
        let _ = from.read_to_end(&mut b);
        let _ = tx.send(String::from_utf8_lossy(&b).into_owned());
    });
    rx
}

/// `None`: still running at the end, and killed.
fn wait(child: &mut Child, limit: Duration) -> Option<i32> {
    let start = Instant::now();
    let mut pause = Duration::from_micros(200);
    loop {
        if let Some(s) = child.try_wait().expect("wait") {
            return Some(s.code().unwrap_or(-1));
        }
        if start.elapsed() > limit {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        std::thread::sleep(pause);
        pause = (pause * 2).min(Duration::from_millis(10));
    }
}

pub struct Running(Child);

impl Running {
    /// Whether it ended by itself within the time.
    pub fn ended(&mut self, within: Duration) -> bool {
        let start = Instant::now();
        while start.elapsed() < within {
            if matches!(self.0.try_wait(), Ok(Some(_))) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        false
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A block as a `--json` page read gives it, found by its place in the outline (`2.1`).
pub fn block(g: &Graph, page: &str, at: &str) -> Result<Value, Fail> {
    let read = g.json(&["page", "show", page])?;
    let mut found = &Value::Null;
    let mut list = &read["page"]["blocks"];
    for step in at.split('.') {
        let i: usize = step.parse().unwrap();
        found = list
            .get(i - 1)
            .ok_or_else(|| format!("page show {page}: no block at {at}; blocks: {}", read["page"]["blocks"]))?;
        list = &found["children"];
    }
    Ok(found.clone())
}

/// The name of that block for the next command.
pub fn handle(g: &Graph, page: &str, at: &str) -> Result<String, Fail> {
    let b = block(g, page, at)?;
    Ok(b["handle"].as_str().ok_or_else(|| format!("page show {page}: block {at} has no handle: {b}"))?.to_string())
}
