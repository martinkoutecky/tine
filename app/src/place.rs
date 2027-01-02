//! A new window lies whole in the free part of its screen: without the taskbar, the Dock and the menu bar.
//! Only its size is remembered, and that can be of another screen or another scale; where it comes the system says. On Linux the
//! window manager sees to all this, and Wayland tells no program where its window is.
#[cfg(not(target_os = "linux"))]
use tauri::{PhysicalPosition, PhysicalSize};
use tauri::WebviewWindow;

#[cfg(target_os = "linux")]
#[expect(clippy::unnecessary_wraps, reason = "elsewhere the system is asked")]
pub(crate) fn fits(_: &WebviewWindow) -> tauri::Result<()> {
    Ok(())
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn fits(window: &WebviewWindow) -> tauri::Result<()> {
    let Some(screen) = window.current_monitor()?.filter(|_| !window.is_maximized().unwrap_or(false)) else { return Ok(()) };
    let (free, at, outer, inner) = (screen.work_area(), window.outer_position()?, window.outer_size()?, window.inner_size()?);
    let (x, width) = within(free.position.x, free.size.width, at.x, outer.width);
    let (y, height) = within(free.position.y, free.size.height, at.y, outer.height);
    if (width, height) != (outer.width, outer.height) {
        // what the system draws around it stays as large as it is
        let less = |inner: u32, outer: u32, now: u32| inner.saturating_sub(outer - now);
        window.set_size(PhysicalSize::new(less(inner.width, outer.width, width), less(inner.height, outer.height, height)))?;
    }
    if (x, y) != (at.x, at.y) { window.set_position(PhysicalPosition::new(x, y)) } else { Ok(()) }
}

/// Of a window that begins at `at` and is so `long`, in one direction: the nearest place where it ends within what is free, and its
/// length there.
#[cfg(any(test, not(target_os = "linux")))]
fn within(from: i32, free: u32, at: i32, long: u32) -> (i32, u32) {
    let long = long.min(free);
    (at.clamp(from, from.saturating_add_unsigned(free - long)), long)
}

#[test]
fn a_window_lies_in_what_is_free() {
    assert_eq!(within(0, 1824, 100, 1660), (100, 1660), "it fits");
    assert_eq!(within(0, 1824, 244, 1660), (164, 1660), "behind the taskbar below");
    assert_eq!(within(0, 1040, 52, 1660), (0, 1040), "larger than the screen");
    assert_eq!(within(96, 1824, 20, 1660), (96, 1660), "a taskbar above");
    assert_eq!(within(-1920, 1920, -2000, 800), (-1920, 800), "a screen on the left");
}
