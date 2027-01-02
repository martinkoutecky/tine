//! Whatever the names: no file is written here.
use std as s; //~ only
use std::fmt as f;
use std::io::{self, Write};
use std::*; //~ only
use std::{collections::BTreeMap, fs as disk}; //~ only
use std::path::Path;
use store::{Ours, open};

pub use rules::Pages;
pub use rules::apply; //~ direction
pub use rules::each as look; //~ direction
pub use store::Ours as Handle; //~ direction

fn go(path: &Path) {
    s::fs::write(path, "").unwrap(); //~ only
    disk::remove_file(path).unwrap(); //~ only
    let file = std :: fs :: File::create(path); //~ only
    println!("{:?}", std::fs::read_dir(path)); //~ only
    std::os::unix::fs::symlink(path, path).unwrap(); //~ only
    std::process::Command::new("touch"); //~ only
    let _: &dyn std::any::Any = &file; //~ bag
    let fs = path.to_path_buf();
    fs.exists();
    rules::apply(&mut Pages(Default::default()));
    io::stdout().write_all(b"std::fs::write").unwrap();
}

include!("generated.txt"); //~ hidden
const TEXT: &str = include_str!("lib.rs");
#[path = "../../elsewhere.rs"] //~ hidden
mod elsewhere;
