//! What reading a query copies: a condition takes nothing of what was read before it.
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use tine_config::date::JournalDate;
use tine_query::{parse_query_text, QueryDialect};

thread_local! {
    static BYTES: Cell<usize> = const { Cell::new(0) };
}
struct Counting;
fn note(bytes: usize) {
    let _ = BYTES.try_with(|n| n.set(n.get() + bytes));
}
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        note(layout.size());
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        note(size.saturating_sub(layout.size()));
        unsafe { System.realloc(ptr, layout, size) }
    }
}
#[global_allocator]
static ALLOCATOR: Counting = Counting;

#[test]
fn conditions_copy_nothing_of_the_view_read_before_them() {
    let bytes = |head: &str, field: usize, conditions: usize| {
        let text = format!("({head} {}){}", "f".repeat(field), " x".repeat(conditions));
        let day = JournalDate::from_ordinal(20261224);
        let before = BYTES.get();
        let _ = parse_query_text(&text, QueryDialect::Og, day);
        BYTES.get() - before
    };
    for head in ["sort-by", "group-by", "aggregate sum", "aggregate avg"] {
        // What the long name costs once, and what it costs with 2,000 conditions after it.
        let once = bytes(head, 20_000, 1) - bytes(head, 1, 1);
        let many = bytes(head, 20_000, 2_000) - bytes(head, 1, 2_000);
        assert!(many < once * 2, "{head}: {many} bytes, once {once}");
    }
}
