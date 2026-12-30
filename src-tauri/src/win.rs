//! Windows-specific glue: reading what was on screen when the shortcut fired,
//! and keeping our own panel out of the screenshot. `mac.rs` is its counterpart
//! and exposes the same functions.
//!
//! Deliberate limit on the first: this reads the window *title*, not the URL.
//! Pulling the address out of a browser needs UI Automation — walking the
//! window's accessibility tree for the omnibox and reading its value pattern —
//! which is browser specific and fails quietly when it drifts. The title plus
//! the viewport size is what can be had reliably.

use crate::capture::Frozen;
use tauri::{PhysicalPosition, PhysicalSize, WebviewWindow};
use windows::Win32::Foundation::HWND;
use xcap::Monitor;

/// Nothing to add: `always_on_top` is enough on Windows.
pub fn float(_window: &WebviewWindow, _over_everything: bool) {}

/// The displays to freeze: all of them.
pub fn monitors() -> Result<Vec<Monitor>, String> {
    Monitor::all().map_err(|e| format!("could not enumerate monitors: {e}"))
}

/// Lay the selector exactly over the frozen desktop.
pub fn cover(window: &WebviewWindow, frozen: &Frozen) {
    let _ = window.set_position(PhysicalPosition::new(frozen.origin_x, frozen.origin_y));
    let _ = window.set_size(PhysicalSize::new(frozen.width(), frozen.height()));
}

/// Ask Windows to leave this window out of screen captures, or stop asking.
///
/// Worth more than it looks: with it, the panel need not be hidden and the
/// compositor need not be given ~70 ms to repaint before the screen is frozen,
/// which was half the remaining capture latency and made the panel blink on
/// every shortcut.
///
/// But the exclusion is not ours alone — it applies to *every* screen capture,
/// including other people's recorders and screen sharing. That is why it is a
/// setting rather than a given. Needs Windows 10 2004 or newer; the caller
/// keeps the hide-and-wait path for when this returns false.
pub fn set_capture_exclusion(window: &WebviewWindow, on: bool) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE, WDA_NONE,
    };
    let mode = if on { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE };
    let Ok(hwnd) = window.hwnd() else { return false };
    unsafe { SetWindowDisplayAffinity(HWND(hwnd.0), mode).is_ok() }
}

/// Title and client size of the window in front, for the note's context line.
///
/// `ours` holds our own windows: when the capture is started from the
/// panel's own button, our window is the foreground one and naming it would be
/// useless.
pub fn foreground(ours: &[WebviewWindow]) -> Option<String> {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetClientRect, GetForegroundWindow, GetWindowTextW,
    };

    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() || ours.iter().any(|w| w.hwnd().is_ok_and(|h| h.0 == hwnd.0)) {
            return None;
        }

        let mut buf = [0u16; 512];
        let len = GetWindowTextW(hwnd, &mut buf);
        let title = String::from_utf16_lossy(&buf[..len.max(0) as usize]);
        let title = title.trim();

        let mut rect = RECT::default();
        let size = GetClientRect(hwnd, &mut rect)
            .ok()
            .map(|_| (rect.right - rect.left, rect.bottom - rect.top))
            .filter(|(w, h)| *w > 0 && *h > 0);

        match (title.is_empty(), size) {
            (true, None) => None,
            (true, Some((w, h))) => Some(format!("{w}×{h}")),
            (false, None) => Some(title.to_string()),
            (false, Some((w, h))) => Some(format!("{title} · {w}×{h}")),
        }
    }
}
