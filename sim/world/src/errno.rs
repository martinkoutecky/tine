//! The names of errors, as the drives here give them. On Windows each has the number there that means the same, so that a
//! program in this world understands it on every system it is built for.

#[cfg(unix)]
pub use libc::{
    EACCES, EBADF, EBUSY, EEXIST, EILSEQ, EINVAL, EIO, EISDIR, ELOOP, EMFILE, ENAMETOOLONG, ENOENT, ENOSPC, ENOTDIR,
    ENOTEMPTY, EOPNOTSUPP, EPERM, EWOULDBLOCK, EXDEV,
};

#[cfg(windows)]
mod numbers {
    pub const EPERM: i32 = 5;
    pub const EACCES: i32 = 5;
    pub const ENOENT: i32 = 2;
    pub const EMFILE: i32 = 4;
    pub const EBADF: i32 = 6;
    pub const EXDEV: i32 = 17;
    pub const EINVAL: i32 = 87;
    pub const ENOSPC: i32 = 112;
    pub const EOPNOTSUPP: i32 = 120;
    pub const ENOTEMPTY: i32 = 145;
    pub const EBUSY: i32 = 170;
    pub const EEXIST: i32 = 183;
    pub const ENAMETOOLONG: i32 = 206;
    pub const ENOTDIR: i32 = 267;
    pub const EISDIR: i32 = 336;
    pub const EILSEQ: i32 = 1113;
    pub const EIO: i32 = 1117;
    pub const ELOOP: i32 = 1921;
    pub const EWOULDBLOCK: i32 = 10035;
}
#[cfg(windows)]
pub use numbers::*;
