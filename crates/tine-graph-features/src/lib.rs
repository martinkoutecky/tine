//! Sequenced graph search coordination over the public `tine-store` boundary.

#[cfg(test)]
#[path = "../../test-support/temp_dir.rs"]
mod test_support;

pub mod search;

#[cfg(test)]
mod duplicate_day_keeper_tests;

#[cfg(test)]
use tine_store as store_crate;
#[cfg(test)]
#[path = "../../tine-store/src/test_host_writer.rs"]
mod test_host_writer;
