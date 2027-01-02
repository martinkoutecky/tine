//! The same calls, by chance, on the simulated drive and on this machine's: the same answers, errors included, and the
//! same files in the end. SIM_REAL_DIR names a folder on another drive to compare with, SIM_REAL_DRIVE its settings.

#![cfg(unix)]

use sim_world::*;
use std::ffi::CString;
use std::fs;
use std::io::{Error, Result};
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{FileExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// This machine, below a folder: `/a` is `<folder>/a`.
struct Real(PathBuf);

impl Real {
    fn at(&self, path: &Path) -> CString {
        let below = path.strip_prefix("/").unwrap();
        CString::new(self.0.join(below).as_os_str().as_bytes()).unwrap()
    }

    fn path(&self, path: &Path) -> PathBuf {
        self.0.join(path.strip_prefix("/").unwrap())
    }
}

fn done(result: i64) -> Result<()> {
    if result < 0 { Err(Error::last_os_error()) } else { Ok(()) }
}

fn stat(m: fs::Metadata) -> Stat {
    let kind = if m.is_file() {
        Kind::File
    } else if m.is_dir() {
        Kind::Folder
    } else {
        Kind::Link
    };
    Stat {
        kind,
        len: if m.is_dir() { 0 } else { m.len() },
        modified: m.modified().unwrap(),
        born: m.created().ok(),
        device: m.dev(),
        number: m.ino().into(),
        names: m.nlink(),
        writable: m.mode() & 0o200 != 0,
    }
}

impl Files for Real {
    type File = fs::File;
    type Watch = ();

    fn inside(&self, folder: &Path) -> Result<Real> {
        Ok(Real(self.path(folder)))
    }
    fn drive(&self, _: &Path) -> Result<Drive> {
        Ok(Drive { number: None, numbers_folders: false })
    }

    fn open(&self, path: &Path, how: Open) -> Result<fs::File> {
        let mut flags = libc::O_CLOEXEC | if how.write { libc::O_RDWR } else { libc::O_RDONLY };
        flags |= match how.make {
            Make::No => 0,
            Make::IfMissing => libc::O_CREAT,
            Make::New => libc::O_CREAT | libc::O_EXCL,
        };
        flags |= if how.empty && how.write { libc::O_TRUNC } else { 0 };
        flags |= if how.follow { 0 } else { libc::O_NOFOLLOW };
        let fd = unsafe { libc::open(self.at(path).as_ptr(), flags, 0o644) };
        done(fd as i64)?;
        Ok(unsafe { fs::File::from_raw_fd(fd) })
    }
    fn read(&self, file: &fs::File, at: u64, into: &mut [u8]) -> Result<usize> {
        file.read_at(into, at)
    }
    fn write(&self, file: &fs::File, at: u64, bytes: &[u8]) -> Result<usize> {
        file.write_at(bytes, at)
    }
    fn truncate(&self, file: &fs::File, len: u64) -> Result<()> {
        file.set_len(len)
    }
    fn flush(&self, file: &fs::File) -> Result<()> {
        file.sync_all()
    }
    fn stat_file(&self, file: &fs::File) -> Result<Stat> {
        file.metadata().map(stat)
    }
    fn set_modified(&self, file: &fs::File, time: SystemTime) -> Result<()> {
        file.set_modified(time)
    }
    fn copy_permissions(&self, from: &fs::File, to: &fs::File) -> Result<()> {
        to.set_permissions(from.metadata()?.permissions())
    }
    fn flush_folder(&self, path: &Path) -> Result<()> {
        let flags = libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC;
        let fd = unsafe { libc::open(self.at(path).as_ptr(), flags) };
        done(fd as i64)?;
        unsafe { fs::File::from_raw_fd(fd) }.sync_all()
    }
    fn rename(&self, from: &Path, to: &Path, how: Rename) -> Result<()> {
        #[cfg(not(target_vendor = "apple"))]
        use libc::{RENAME_EXCHANGE as SWAP, RENAME_NOREPLACE as IF_FREE, renameat2 as rename_at};
        #[cfg(target_vendor = "apple")]
        use libc::{RENAME_EXCL as IF_FREE, RENAME_SWAP as SWAP, renameatx_np as rename_at};
        let flag = match how {
            Rename::Over => 0,
            Rename::IfFree => IF_FREE,
            Rename::Swap => SWAP,
        };
        let (from, to) = (self.at(from), self.at(to));
        done(unsafe { rename_at(libc::AT_FDCWD, from.as_ptr(), libc::AT_FDCWD, to.as_ptr(), flag) } as i64)
    }
    fn link(&self, file: &Path, name: &Path) -> Result<()> {
        done(unsafe { libc::link(self.at(file).as_ptr(), self.at(name).as_ptr()) } as i64)
    }
    fn remove(&self, path: &Path) -> Result<()> {
        done(unsafe { libc::unlink(self.at(path).as_ptr()) } as i64)
    }
    fn make_folder(&self, path: &Path) -> Result<()> {
        done(unsafe { libc::mkdir(self.at(path).as_ptr(), 0o755) } as i64)
    }
    fn remove_folder(&self, path: &Path) -> Result<()> {
        done(unsafe { libc::rmdir(self.at(path).as_ptr()) } as i64)
    }
    fn list(&self, path: &Path) -> Result<Vec<Listed>> {
        let mut all = Vec::new();
        for entry in fs::read_dir(self.path(path))? {
            let entry = entry?;
            all.push(Listed { name: entry.file_name().into_string().unwrap(), kind: stat(entry.metadata()?).kind });
        }
        all.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(all)
    }
    fn stat(&self, path: &Path) -> Result<Stat> {
        fs::symlink_metadata(self.path(path)).map(stat)
    }
    fn lock(&self, file: &fs::File, wait: bool) -> Result<()> {
        let how = libc::LOCK_EX | if wait { 0 } else { libc::LOCK_NB };
        done(unsafe { libc::flock(file.as_raw_fd(), how) } as i64)
    }
    fn unlock(&self, file: &fs::File) -> Result<()> {
        done(unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_UN) } as i64)
    }
    fn watch(&self, _: &Path) -> Result<()> {
        Err(std::io::ErrorKind::Unsupported.into())
    }
    fn next_notice(&self, _: &(), _: Duration) -> Option<Notice> {
        None
    }
}

/// What the two must agree about: all but times and numbers, which are compared on their own.
fn same(stat: Stat) -> String {
    let names = if stat.kind == Kind::Folder { 1 } else { stat.names }; // Linux counts folders in a way of its own
    format!("{:?} {} bytes, {names} names", stat.kind, stat.len)
}

/// Numbers from a seed, the same for both sides.
struct Dice(u64);

impl Dice {
    fn of(&mut self, n: u64) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n) as usize
    }
}

/// So many calls by chance on few names, so that they get in each other's way. Gives the answers, one line each.
fn calls<F: Files>(files: &F, seed: u64, count: usize) -> Vec<String> {
    let long = format!("/{}", "x".repeat(256));
    let names = [
        "/a", "/b", "/A", "/d", "/d/a", "/d/b", "/d/e", "/d/e/a", "/link", "/link/a", "/dead", "/round", "/a/x",
        "/d/../b", "/out", &long,
    ];
    let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let mut open: Vec<F::File> = Vec::new();
    let mut said = Vec::new();
    files.make_folder(Path::new("/d")).unwrap();
    let show = |what: String, result: Result<String>| match result {
        Ok(s) => format!("{what} = {s}"),
        Err(e) => format!("{what} = error {:?}", e.raw_os_error().map(Error::from_raw_os_error).unwrap_or(e)),
    };
    for _ in 0..count {
        let p = names[dice.of(names.len() as u64)];
        let q = names[dice.of(names.len() as u64)];
        let (path, other) = (Path::new(p), Path::new(q));
        let unit = |()| "done".to_string();
        let what = dice.of(20);
        said.push(match what {
            0..=3 => {
                let make = [Make::No, Make::IfMissing, Make::IfMissing, Make::New][dice.of(4)];
                let write = make != Make::No || dice.of(2) == 0;
                let how = Open { write, make, empty: write && dice.of(3) == 0, follow: dice.of(2) == 0 };
                let result = files.open(path, how).map(|f| {
                    open.push(f);
                    "opened".into()
                });
                show(format!("open {p} {how:?}"), result)
            }
            4 | 5 => show(format!("make folder {p}"), files.make_folder(path).map(unit)),
            6 => show(format!("remove folder {p}"), files.remove_folder(path).map(unit)),
            7 => show(format!("remove {p}"), files.remove(path).map(unit)),
            8..=10 => {
                let how = [Rename::Over, Rename::IfFree, Rename::Swap][what - 8];
                show(format!("rename {p} {q} {how:?}"), files.rename(path, other, how).map(unit))
            }
            11 => show(format!("link {p} {q}"), files.link(path, other).map(unit)),
            12 => show(format!("list {p}"), files.list(path).map(|l| format!("{l:?}"))),
            13 => show(format!("stat {p}"), files.stat(path).map(same)),
            14 => show(format!("flush folder {p}"), files.flush_folder(path).map(unit)),
            _ if open.is_empty() => continue,
            _ => {
                let i = dice.of(open.len() as u64);
                let file = &open[i];
                let at = dice.of(12) as u64;
                match what {
                    15 => {
                        let mut into = [0; 8];
                        let result = files.read(file, at, &mut into).map(|n| format!("{:?}", &into[..n]));
                        show(format!("read {i} at {at}"), result)
                    }
                    16 | 17 => {
                        let bytes = [b'0' + dice.of(10) as u8; 5];
                        show(format!("write {i} at {at}"), files.write(file, at, &bytes).map(|n| n.to_string()))
                    }
                    18 => match dice.of(4) {
                        0 => show(format!("truncate {i} to {at}"), files.truncate(file, at).map(unit)),
                        1 => show(format!("lock {i}"), files.lock(file, false).map(unit)),
                        2 => show(format!("unlock {i}"), files.unlock(file).map(unit)),
                        _ => show(format!("flush {i}"), files.flush(file).map(unit)),
                    },
                    _ if dice.of(3) == 0 => {
                        open.remove(i);
                        format!("close {i}")
                    }
                    _ => show(format!("stat {i}"), files.stat_file(file).map(same)),
                }
            }
        });
    }
    // everything that stands there in the end
    let mut folders = vec!["/".to_string()];
    while let Some(folder) = folders.pop() {
        for listed in files.list(Path::new(&folder)).unwrap() {
            let path = format!("{}/{}", folder.trim_end_matches('/'), listed.name);
            let on = Path::new(&path);
            let content = match listed.kind {
                Kind::Folder => {
                    folders.push(path.clone());
                    String::new()
                }
                Kind::File => {
                    let file = files.open(on, Open::default()).unwrap();
                    format!("{:?}", String::from_utf8_lossy(&read_all(files, &file).unwrap()))
                }
                _ => String::new(),
            };
            said.push(format!("{path}: {} {content}", same(files.stat(on).unwrap())));
        }
    }
    said
}

fn real() -> (PathBuf, Settings) {
    let folder = std::env::var("SIM_REAL_DIR").map_or_else(|_| env!("CARGO_TARGET_TMPDIR").into(), PathBuf::from);
    let folder = folder.join(format!("sim-world-{}-{:?}", std::process::id(), std::thread::current().id()));
    let drive = match std::env::var("SIM_REAL_DRIVE").as_deref() {
        Ok("nfs") => Settings::nfs(),
        _ if cfg!(target_vendor = "apple") => Settings::apfs(),
        _ => Settings::ext4(),
    };
    (folder, drive)
}

const LINKS: [(&str, &str); 4] = [("link", "d"), ("dead", "d/none"), ("round", "round"), ("out", "/a")];

#[test]
fn the_same_calls_have_the_same_results() {
    let (folder, drive) = real();
    let seeds = std::env::var("SIM_REAL_SEEDS").ok().and_then(|s| s.parse().ok()).unwrap_or(3000);
    let (mut done, mut all) = (0, 0);
    for seed in 1..=seeds {
        let top = folder.clone();
        fs::create_dir_all(&top).unwrap();
        for (name, target) in LINKS {
            let target = target.strip_prefix('/').map_or(target.into(), |below| top.join(below));
            std::os::unix::fs::symlink(target, top.join(name)).unwrap();
        }
        let on_disk = calls(&Real(top), seed, 100);
        done += on_disk.iter().filter(|line| !line.contains("= error")).count();
        all += on_disk.len();
        fs::remove_dir_all(&folder).unwrap();

        let differs = std::cell::RefCell::new(String::new());
        let situation = |sim: &mut Sim| {
            let env = sim.env();
            env.set("/", |s| *s = drive.clone());
            for (name, target) in LINKS {
                env.make_link(&format!("/{name}"), target).unwrap();
            }
            let simulated = calls(&env, seed, 100);
            for (i, (real, ours)) in on_disk.iter().zip(&simulated).enumerate() {
                // the length of a link's text is not the same on both sides
                if real != ours && !(real.contains("Link") && ours.contains("Link")) {
                    let before = on_disk[..i].join("\n  ");
                    *differs.borrow_mut() = format!("seed {seed}:\n  {before}\nreal:      {real}\nsimulated: {ours}");
                    break;
                }
            }
            Ok(())
        };
        replay(&situation, &[]);
        assert!(differs.borrow().is_empty(), "{}", differs.borrow().replace(&"x".repeat(256), "long"));
    }
    println!("{seeds} sequences, {all} calls, {done} of them without an error");
    assert!(done * 4 > all, "too many calls fail to say much");
}
