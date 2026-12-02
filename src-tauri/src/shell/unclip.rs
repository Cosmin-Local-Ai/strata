//! Windows that open with their title bar under the dock are moved out from under it.
//!
//! The dock reserves its strip (an appbar) and stays on top. An app that restores a saved position
//! or places itself (Snipping Tool opening a snip from a notification) can still put its title bar
//! in that strip: hidden behind the dock, with no way to move or close the window. When a captioned
//! window appears, Strata checks it a few times over the next ~1.5 s (apps often move themselves
//! right after showing) and moves it just inside the work area. Only on appearing: a window you drag
//! up there later stays where you put it. Maximised and full-screen windows are left alone.

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows::Win32::UI::WindowsAndMessaging::*;

unsafe extern "system" fn on_show(_h: HWINEVENTHOOK, _e: u32, hwnd: HWND, id_object: i32, _c: i32, _t: u32, _ms: u32) {
    if id_object != OBJID_WINDOW.0 || hwnd.0.is_null() { return }
    let raw = hwnd.0 as isize;
    std::thread::spawn(move || {
        for wait in [120u64, 450, 900] {
            std::thread::sleep(std::time::Duration::from_millis(wait));
            if fix(HWND(raw as _)) { break }
        }
    });
}

/// Must be called on a thread with a message loop (the main thread).
pub fn install() {
    unsafe {
        let _ = SetWinEventHook(EVENT_OBJECT_SHOW, EVENT_OBJECT_SHOW, None, Some(on_show), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS);
    }
}

/// Move the window out of the reserved strip if it's in it. True when it was moved.
fn fix(h: HWND) -> bool {
    unsafe {
        if !IsWindow(Some(h)).as_bool() || !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() || IsZoomed(h).as_bool() { return false }
        if GetAncestor(h, GA_ROOT) != h || GetWindow(h, GW_OWNER).is_ok_and(|o| !o.0.is_null()) { return false }
        let style = GetWindowLongW(h, GWL_STYLE) as u32;
        let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
        if style & WS_CAPTION.0 != WS_CAPTION.0 || ex & WS_EX_TOOLWINDOW.0 != 0 { return false }
        let mon = MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(mon, &mut mi).as_bool() { return false }
        let (m, w) = (mi.rcMonitor, mi.rcWork);
        // The visible frame (GetWindowRect includes invisible resize borders).
        let mut vis = RECT::default();
        if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut vis as *mut _ as *mut _, std::mem::size_of::<RECT>() as u32).is_err() { return false }
        let mut wr = RECT::default();
        if GetWindowRect(h, &mut wr).is_err() { return false }
        // Full screen (games, presentations): not ours to move.
        if vis.left <= m.left && vis.top <= m.top && vis.right >= m.right && vis.bottom >= m.bottom { return false }
        let resizable = style & WS_THICKFRAME.0 != 0;
        let (dy, shrink) = if w.top > m.top && vis.top < w.top && vis.top >= m.top - 8 {
            // Strip at the top: move down; shrink if it would now run past the work area.
            let dy = w.top - vis.top;
            (dy, (vis.bottom + dy - w.bottom).max(0))
        } else if w.bottom < m.bottom && vis.bottom > w.bottom && vis.bottom <= m.bottom + 8 && vis.top >= w.top {
            // Strip at the bottom: move up as far as the work area allows.
            let dy = -(vis.bottom - w.bottom).min(vis.top - w.top);
            if dy == 0 { return false }
            (dy, 0)
        } else {
            return false;
        };
        let shrink = if resizable { shrink } else { 0 };
        let r = SetWindowPos(h, None, wr.left, wr.top + dy, wr.right - wr.left, wr.bottom - wr.top - shrink, SWP_NOZORDER | SWP_NOACTIVATE | if shrink == 0 { SWP_NOSIZE } else { SET_WINDOW_POS_FLAGS(0) });
        log::info!("moved a window out from under the dock ({}): {dy} px{}", class(h), if shrink > 0 { format!(", {shrink} px shorter") } else { String::new() });
        r.is_ok()
    }
}

fn class(h: HWND) -> String {
    let mut c = [0u16; 128];
    let n = unsafe { GetClassNameW(h, &mut c) } as usize;
    String::from_utf16_lossy(&c[..n])
}
