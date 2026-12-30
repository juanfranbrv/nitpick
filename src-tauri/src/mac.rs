//! macOS counterpart of `win.rs`: same functions, same contract.

use crate::capture::Frozen;
use objc2_app_kit::{NSStatusWindowLevel, NSWindow, NSWindowCollectionBehavior};
use objc2_core_graphics::{
    CGEvent, CGPreflightScreenCaptureAccess, CGRequestScreenCaptureAccess,
};
use tauri::{LogicalPosition, LogicalSize, WebviewWindow};
use xcap::{Monitor, Window};

/// Keep a window reachable from every Space, full-screen apps included.
///
/// `over_everything` also lifts it above the menu bar and the Dock, which
/// `always_on_top` stays below: the selector has to cover the live ones, since
/// the frozen image already shows them. Call it from the main thread.
pub fn float(window: &WebviewWindow, over_everything: bool) {
    let Ok(ptr) = window.ns_window() else { return };
    // SAFETY: Tauri hands out its live NSWindow, and `setup` runs on the main thread.
    let ns_window = unsafe { &*ptr.cast::<NSWindow>() };
    ns_window.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::FullScreenAuxiliary,
    );
    if over_everything {
        ns_window.setLevel(NSStatusWindowLevel + 1);
    }
}

/// The display to freeze: the one under the pointer. By default macOS gives each
/// display its own Space, so no single window could cover two of them.
///
/// Without the permission macOS does not fail, it returns the bare wallpaper,
/// so ask first.
pub fn monitors() -> Result<Vec<Monitor>, String> {
    if !CGPreflightScreenCaptureAccess() {
        CGRequestScreenCaptureAccess();
        return Err("allow Nitpick in System Settings › Privacy & Security › \
                    Screen Recording, then quit it and open it again"
            .into());
    }
    let pointer = CGEvent::location(CGEvent::new(None).as_deref());
    Monitor::from_point(pointer.x.floor() as i32, pointer.y.floor() as i32)
        .map(|m| vec![m])
        .map_err(|e| format!("could not find the monitor under the pointer: {e}"))
}

/// Lay the selector exactly over the frozen display. macOS places windows in
/// points while the image is in pixels, so the size comes from the display.
pub fn cover(window: &WebviewWindow, frozen: &Frozen) {
    let (x, y) = (frozen.origin_x, frozen.origin_y);
    let _ = window.set_position(LogicalPosition::new(x, y));
    if let Ok(monitor) = Monitor::from_point(x, y) {
        if let (Ok(w), Ok(h)) = (monitor.width(), monitor.height()) {
            let _ = window.set_size(LogicalSize::new(w, h));
        }
    }
}

/// Recent macOS versions ignore this flag for some recorders, so it is never
/// reported as effective: our own captures always hide the panel first.
pub fn set_capture_exclusion(window: &WebviewWindow, on: bool) -> bool {
    let _ = window.set_content_protected(on);
    false
}

/// Title, application and size (in points) of the window in front.
pub fn foreground(_ours: &[WebviewWindow]) -> Option<String> {
    // Front to back. An app's menu bar icons are windows too and come first, so
    // anything too short to be a real window is skipped.
    let window = Window::all().ok()?.into_iter().find(|w| {
        w.height().is_ok_and(|h| h > 60) && w.is_focused().unwrap_or(false)
    })?;
    if window.pid().ok()? == std::process::id() {
        return None;
    }

    let app = window.app_name().ok()?;
    let name = match window.title() {
        Ok(title) if !title.trim().is_empty() => format!("{} - {app}", title.trim()),
        _ => app,
    };
    Some(format!("{name} · {}×{}", window.width().ok()?, window.height().ok()?))
}
