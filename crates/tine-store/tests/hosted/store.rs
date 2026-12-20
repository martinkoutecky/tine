//! Mounts the moved tests of `store`.
#[path = "store/asset_inventory.rs"]
mod asset_inventory;
#[path = "store/checkpoint.rs"]
mod checkpoint;
#[path = "store/fold_save_tests.rs"]
mod fold_save_tests;
#[path = "store/load_panic_tests.rs"]
mod load_panic_tests;
#[path = "store/loading_save_tests.rs"]
mod loading_save_tests;
#[path = "store/memory_replace_tests.rs"]
mod memory_replace_tests;
#[path = "store/name_search.rs"]
mod name_search;
#[path = "store/page_open_tests.rs"]
mod page_open_tests;
#[path = "store/panic_isolation_tests.rs"]
mod panic_isolation_tests;
#[path = "store/rev5_tests.rs"]
mod rev5_tests;
