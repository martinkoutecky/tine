//! tine-files: the one safe file-write recipe (temp file, fsync, rename) and
//! directory durability, for graph files and Tine's private app data alike.
//! The caller owns the base-revision check (`PreparedWrite::publish_if` makes
//! it between the synced temp and the rename) and any lock.

#[cfg(test)]
#[path = "../../test-support/temp_dir.rs"]
mod test_support;

pub mod atomic_file;
pub mod directory_durability;
// The platform lock primitive refuses unnamed targets, and the wasm build of
// the store reaches this crate.
#[cfg(not(target_family = "wasm"))]
pub mod file_lock;
pub mod no_replace;
pub mod path_identity;
pub mod platform_step;
pub mod regular_file;
pub mod root_binding;
