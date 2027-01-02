//! What an error of a call means, where `std::io::ErrorKind` has no stable name for it. Elsewhere no number of a system is
//! looked at: the same one means something else on another.

use std::io::{Error, ErrorKind};

const APPLE: bool = cfg!(target_vendor = "apple");
/// As in `libc`, on Linux and Android and on Apple's systems; Windows' own number for a link that can't be followed.
const ELOOP: i32 = if cfg!(windows) {
    1921
} else if APPLE {
    62
} else {
    40
};
const EBADF: i32 = 9;
const ENOLCK: i32 = if APPLE { 77 } else { 37 };

fn is_unix(e: &Error, number: i32) -> bool {
    cfg!(unix) && e.raw_os_error() == Some(number)
}

/// A link stands where a file should be, or too many of them follow one another.
pub fn link_in_the_way() -> Error {
    Error::from_raw_os_error(ELOOP)
}

pub fn is_link_in_the_way(e: &Error) -> bool {
    e.raw_os_error() == Some(ELOOP)
}

/// The system or the drive knows no such call; that is not a failure.
pub fn is_unknown(e: &Error) -> bool {
    matches!(e.kind(), ErrorKind::Unsupported | ErrorKind::InvalidInput)
}

/// Here folders can't be flushed. Some drives say so in odd ways.
pub fn knows_no_folder_flush(e: &Error) -> bool {
    let is_odd = matches!(e.kind(), ErrorKind::PermissionDenied | ErrorKind::IsADirectory);
    is_unknown(e) || is_odd || is_unix(e, EBADF)
}

pub fn knows_no_locks(e: &Error) -> bool {
    e.kind() == ErrorKind::Unsupported || is_unix(e, ENOLCK)
}

/// Another program has it. Windows refuses what is open elsewhere (32), locked (33) or held in memory (1224).
pub fn is_busy(e: &Error) -> bool {
    let is_held = cfg!(windows) && matches!(e.raw_os_error(), Some(32 | 33 | 1224));
    is_held || matches!(e.kind(), ErrorKind::ResourceBusy | ErrorKind::ExecutableFileBusy | ErrorKind::WouldBlock)
}
