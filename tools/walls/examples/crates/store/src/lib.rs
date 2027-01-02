//! Files are written here.
pub mod outside {
    pub fn save_as() {
        std::fs::write("x", "y").unwrap();
    }
}

pub struct Ours;

pub fn open() -> Ours {
    unsafe { libc::flock(0, 0) };
    Ours
}
