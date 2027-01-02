//! On a real Windows or Mac: what the app relies on there and only a real web view shows. One program with one thread, as both systems
//! want it; each step begins when the page has answered the one before. Elsewhere it does nothing.
#[cfg(any(windows, target_os = "macos"))]
#[path = "view/real.rs"]
mod real;

fn main() {
    if std::env::args().any(|asked| asked == "--list") {
        println!("what_only_a_real_web_view_shows: test");
    } else {
        #[cfg(any(windows, target_os = "macos"))]
        real::runs();
    }
}
