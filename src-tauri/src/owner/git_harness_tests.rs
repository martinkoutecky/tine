//! App integration tests keep their test filters on desktop and Android.
//! Each file declares its test gate for the page-host source census.

#[cfg(test)]
#[path = "git_mobile_tests.rs"]
mod mobile_tests;
#[cfg(test)]
#[path = "git_separate_dir_tests.rs"]
mod separate_dir_tests;
#[cfg(test)]
#[path = "git_settings_tests.rs"]
mod settings_tests;
