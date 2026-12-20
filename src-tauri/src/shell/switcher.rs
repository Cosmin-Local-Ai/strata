//! Alt+Tab in 3D (Settings → Shortcuts, off by default), and the Ask widget's hotkey.
//!
//! A low-level keyboard hook (only installed while the setting is on) takes Alt+Tab before Windows'
//! own switcher sees it. The hook only passes messages on; a worker thread keeps the list of windows,
//! the selection and the panel (window "switcher", src/card/Switcher.svelte). The panel never takes
//! focus, so every key keeps coming through the hook; releasing Alt switches.
//!
//! Window pictures come from PrintWindow when the panel opens (`http://shot.localhost/<hwnd>`), since
//! DWM's live thumbnails can't be tilted in 3D. Minimised windows show their last picture.
//! Windows' own Alt+Tab stays in charge over full-screen games and over windows that run as
//! administrator (their keys never reach other programs).

use crate::system::winlist::{self, AppWindow};
use serde::Serialize;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering::SeqCst};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const LABEL: &str = "switcher";
/// A full-screen app is in front (set by the game-mode watcher): leave Alt+Tab to Windows.
pub static FULLSCREEN: AtomicBool = AtomicBool::new(false);

/// The switcher is open (the hook takes its keys).
static ACTIVE: AtomicBool = AtomicBool::new(false);
static THREAD: AtomicU32 = AtomicU32::new(0);
static HOOK: AtomicIsize = AtomicIsize::new(0);
static WANT_HOOK: AtomicBool = AtomicBool::new(false);
static WANT_KEY: Mutex<String> = Mutex::new(String::new());
/// Whether the Ask hotkey could be registered (another program may own it).
pub static HOTKEY_OK: AtomicBool = AtomicBool::new(true);
const WM_APPLY: u32 = WM_APP + 1;
const HOTKEY_ID: i32 = 0x5354;

enum Msg { Step(i32), Commit, Cancel, CloseSelected, Pick(usize, bool), CloseAt(usize) }

fn tx() -> &'static Mutex<Option<Sender<Msg>>> {
    static T: OnceLock<Mutex<Option<Sender<Msg>>>> = OnceLock::new();
    T.get_or_init(|| Mutex::new(None))
}
fn send(m: Msg) { if let Some(t) = tx().lock().unwrap().as_ref() { let _ = t.send(m); } }

/// The panel is open, or was a moment ago (Windows takes a second to notice it has gone).
pub fn just_open() -> bool { ACTIVE.load(SeqCst) || CLOSED.lock().unwrap().is_some_and(|t| t.elapsed() < Duration::from_secs(3)) }
static CLOSED: Mutex<Option<Instant>> = Mutex::new(None);

fn held(vk: VIRTUAL_KEY) -> bool { unsafe { GetAsyncKeyState(vk.0 as i32) as u16 & 0x8000 != 0 } }

unsafe extern "system" fn hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if code == HC_ACTION as i32 {
            let k = &*(lp.0 as *const KBDLLHOOKSTRUCT);
            let vk = VIRTUAL_KEY(k.vkCode as u16);
            let down = wp.0 as u32 == WM_KEYDOWN || wp.0 as u32 == WM_SYSKEYDOWN;
            let alt = k.flags.0 & LLKHF_ALTDOWN.0 != 0;
            let open = ACTIVE.load(SeqCst);
            if vk == VK_TAB && down && (open || (alt && !held(VK_CONTROL) && !held(VK_LWIN) && !held(VK_RWIN) && !FULLSCREEN.load(SeqCst))) {
                ACTIVE.store(true, SeqCst);
                send(Msg::Step(if held(VK_SHIFT) { -1 } else { 1 }));
                return LRESULT(1);
            }
            if open {
                if !down && matches!(vk, VK_MENU | VK_LMENU | VK_RMENU) {
                    ACTIVE.store(false, SeqCst);
                    send(Msg::Commit);
                } else {
                    let m = match vk {
                        VK_ESCAPE => Some(Msg::Cancel),
                        VK_RIGHT | VK_DOWN => Some(Msg::Step(1)),
                        VK_LEFT | VK_UP => Some(Msg::Step(-1)),
                        VK_RETURN | VK_SPACE => Some(Msg::Commit),
                        VK_DELETE => Some(Msg::CloseSelected),
                        _ => None,
                    };
                    if let Some(m) = m {
                        if down {
                            if matches!(m, Msg::Cancel | Msg::Commit) { ACTIVE.store(false, SeqCst) }
                            send(m);
                        }
                        return LRESULT(1);
                    }
                    // Any other key stays here too. Alt is held, so it would be somebody's shortcut
                    // (a window manager's Alt+T, an app's menu) meant for nobody.
                    let modifier = matches!(vk, VK_SHIFT | VK_LSHIFT | VK_RSHIFT | VK_CONTROL | VK_LCONTROL | VK_RCONTROL | VK_LWIN | VK_RWIN) || k.vkCode == 0xE8;
                    if down && !modifier { return LRESULT(1) }
                }
            }
        }
        CallNextHookEx(None, code, wp, lp)
    }
}

/// Install or remove the hook and the hotkey to match the settings. Any thread.
pub fn apply(app: &AppHandle) {
    let s = app.state::<crate::AppState>().store.get();
    WANT_HOOK.store(s.alt_tab, SeqCst);
    *WANT_KEY.lock().unwrap() = s.ask_hotkey.clone();
    if s.alt_tab { if let Err(e) = ensure(app) { log::warn!("switcher window: {e}") } }
    poke();
}
/// After sleep or unlock: Windows drops hooks that once answered too late, so set it again.
pub fn rehook() { poke() }
fn poke() {
    let t = THREAD.load(SeqCst);
    if t != 0 { unsafe { let _ = PostThreadMessageW(t, WM_APPLY, WPARAM(0), LPARAM(0)); } }
}

fn reapply() {
    unsafe {
        let old = HOOK.swap(0, SeqCst);
        if old != 0 { let _ = UnhookWindowsHookEx(HHOOK(old as _)); }
        if WANT_HOOK.load(SeqCst) {
            match SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), None, 0) {
                Ok(h) => HOOK.store(h.0 as isize, SeqCst),
                Err(e) => log::warn!("Alt+Tab hook: {e}"),
            }
        }
        let _ = UnregisterHotKey(None, HOTKEY_ID);
        let mods = match WANT_KEY.lock().unwrap().as_str() {
            "alt+space" => Some(MOD_ALT),
            "ctrl+alt+space" => Some(MOD_ALT | MOD_CONTROL),
            _ => None,
        };
        let ok = mods.is_none_or(|m| RegisterHotKey(None, HOTKEY_ID, m | MOD_NOREPEAT, VK_SPACE.0 as u32).is_ok());
        if !ok { log::warn!("Ask hotkey is taken by another program") }
        HOTKEY_OK.store(ok, SeqCst);
    }
}

pub fn start(app: AppHandle) {
    let (t, rx) = channel::<Msg>();
    *tx().lock().unwrap() = Some(t);
    let a = app.clone();
    let _ = std::thread::Builder::new().name("strata-keys".into()).spawn(move || unsafe {
        use windows::Win32::System::Threading::{GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_HIGHEST};
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
        let mut m = MSG::default();
        // Creates this thread's message queue before anyone posts to it.
        let _ = PeekMessageW(&mut m, None, 0, 0, PM_NOREMOVE);
        THREAD.store(GetCurrentThreadId(), SeqCst);
        apply(&a);
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            match m.message {
                WM_APPLY => reapply(),
                WM_HOTKEY => { if let Some(l) = a.state::<crate::AppState>().docks.labels().first() { let _ = a.emit_to(l.as_str(), "ask:hotkey", ()); } }
                _ => {}
            }
        }
    });
    let _ = std::thread::Builder::new().name("strata-switcher".into()).spawn(move || worker(app, rx));
}

// ---------------------------------------------------------------- the open switcher

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Item { #[serde(flatten)] win: AppWindow, w: i32, h: i32 }

static ITEMS: Mutex<Vec<Item>> = Mutex::new(Vec::new());
static INDEX: Mutex<usize> = Mutex::new(0);
static GEN: AtomicU32 = AtomicU32::new(0);

#[derive(Serialize, Clone)]
pub struct View { items: Vec<Item>, index: usize, #[serde(rename = "gen")] gen_: u32 }
/// What the panel should show (the page asks when it loads).
pub fn view() -> View { View { items: ITEMS.lock().unwrap().clone(), index: *INDEX.lock().unwrap(), gen_: GEN.load(SeqCst) } }

fn size_of(h: HWND) -> (i32, i32) {
    unsafe {
        let mut p = WINDOWPLACEMENT { length: std::mem::size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        let mut r = RECT::default();
        if IsIconic(h).as_bool() && GetWindowPlacement(h, &mut p).is_ok() { r = p.rcNormalPosition } else { let _ = GetWindowRect(h, &mut r); }
        ((r.right - r.left).max(1), (r.bottom - r.top).max(1))
    }
}

/// Windows in the order you used them, the current one first.
fn windows(app: &AppHandle) -> Vec<Item> {
    let mut v = winlist::enumerate();
    // Strata's own Settings window is a normal window too.
    if let Some(w) = app.get_webview_window(crate::commands::SETTINGS_LABEL) {
        if let (Ok(h), Ok(true)) = (w.hwnd(), w.is_visible()) {
            let h = HWND(h.0 as _);
            v.push(AppWindow {
                hwnd: h.0 as i64, title: "Strata Settings".into(), exe: std::env::current_exe().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default(),
                aumid: String::new(), minimized: unsafe { IsIconic(h).as_bool() }, foreground: unsafe { GetForegroundWindow() } == h, cloaked: false,
            });
        }
    }
    let used = winlist::used();
    let rank = |w: &AppWindow| if w.foreground { -1 } else { used.iter().position(|h| *h == w.hwnd).map(|i| i as i64).unwrap_or(i64::MAX) };
    v.sort_by_key(rank); // stable: windows never used keep Windows' own front-to-back order
    v.into_iter().map(|w| { let (a, b) = size_of(HWND(w.hwnd as _)); Item { win: w, w: a, h: b } }).collect()
}

fn ensure(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    if let Some(w) = app.get_webview_window(LABEL) { return Ok(w) }
    let w = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("index.html#switcher".into()))
        .additional_browser_args(crate::BROWSER_ARGS)
        .title("Strata switcher").transparent(true).decorations(false).shadow(false)
        .always_on_top(true).skip_taskbar(true).resizable(false).visible(false).focused(false)
        .build()?;
    super::winstyle::apply(HWND(w.hwnd()?.0 as _), super::winstyle::ShellStyle { no_activate: true });
    Ok(w)
}

fn show(app: &AppHandle) {
    let h2 = app.clone();
    let _ = app.run_on_main_thread(move || {
        if !ACTIVE.load(SeqCst) { return }
        let Some(w) = h2.get_webview_window(LABEL) else { return };
        let Ok(raw) = w.hwnd() else { return };
        let hwnd = HWND(raw.0 as _);
        let mon = unsafe {
            let fg = GetForegroundWindow();
            let mut p = POINT::default();
            let _ = GetCursorPos(&mut p);
            let m = if fg.0.is_null() { MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST) } else { MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST) };
            let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(m, &mut mi);
            mi.rcMonitor
        };
        let _ = h2.emit_to(LABEL, "switcher:open", view());
        super::winstyle::cloak(hwnd, true);
        let _ = w.set_size(tauri::PhysicalSize::new((mon.right - mon.left) as u32, (mon.bottom - mon.top) as u32));
        crate::cards::set_client_rect(hwnd, mon.left, mon.top, mon.right - mon.left, mon.bottom - mon.top, true);
        // The page says when it has painted (`ready`); this is only the fallback.
        super::winstyle::uncloak_after(hwnd, 350);
    });
}
pub fn ready(app: &AppHandle) {
    if let Some(h) = app.get_webview_window(LABEL).and_then(|w| w.hwnd().ok()) { super::winstyle::cloak(HWND(h.0 as _), false) }
}
fn hide(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(LABEL) {
        if let Ok(h) = w.hwnd() { unsafe { let _ = ShowWindowAsync(HWND(h.0 as _), SW_HIDE); } }
        let _ = w.emit_to(LABEL, "switcher:close", ());
    }
}

pub fn pick(index: usize, commit: bool) { send(Msg::Pick(index, commit)) }
/// The mouse wheel over the panel: one window forward or back.
pub fn step(by: i32) { if ACTIVE.load(SeqCst) { send(Msg::Step(by.signum())) } }
pub fn close_at(index: usize) { send(Msg::CloseAt(index)) }
pub fn cancel() { ACTIVE.store(false, SeqCst); send(Msg::Cancel) }

/// A key Windows ignores, pressed while Alt is down: without it, letting go of Alt would open the
/// front app's menu bar.
fn harmless_key() {
    let k = |up: bool| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(0xE8), dwFlags: if up { KEYEVENTF_KEYUP } else { Default::default() }, ..Default::default() } } };
    unsafe { SendInput(&[k(false), k(true)], std::mem::size_of::<INPUT>() as i32); }
}

fn worker(app: AppHandle, rx: std::sync::mpsc::Receiver<Msg>) {
    let mut opened: Option<Instant> = None;
    let mut shown = false;
    loop {
        let msg = if opened.is_some() {
            match rx.recv_timeout(Duration::from_millis(30)) { Ok(m) => Some(m), Err(RecvTimeoutError::Timeout) => None, Err(_) => return }
        } else {
            match rx.recv() { Ok(m) => Some(m), Err(_) => return }
        };
        // Alt was let go where the hook couldn't see it (a UAC prompt, the lock screen).
        let msg = msg.or_else(|| (opened.is_some() && !held(VK_MENU)).then(|| { ACTIVE.store(false, SeqCst); Msg::Commit }));
        let n = ITEMS.lock().unwrap().len();
        match msg {
            None => {}
            Some(Msg::Step(d)) => {
                if opened.is_none() {
                    harmless_key();
                    let list = windows(&app);
                    if list.is_empty() { ACTIVE.store(false, SeqCst); continue }
                    let first = if list[0].win.foreground { 1 } else { 0 };
                    *INDEX.lock().unwrap() = if d > 0 { first % list.len() } else { list.len() - 1 };
                    *ITEMS.lock().unwrap() = list;
                    GEN.fetch_add(1, SeqCst);
                    opened = Some(Instant::now());
                    shown = false;
                } else if n > 0 {
                    let i = { let mut i = INDEX.lock().unwrap(); *i = (*i as i64 + d as i64).rem_euclid(n as i64) as usize; *i };
                    if shown { let _ = app.emit_to(LABEL, "switcher:index", i); }
                }
            }
            Some(Msg::Pick(i, commit)) if opened.is_some() && i < n => {
                *INDEX.lock().unwrap() = i;
                let _ = app.emit_to(LABEL, "switcher:index", i);
                if commit { ACTIVE.store(false, SeqCst); finish(&app, true); opened = None; }
            }
            Some(Msg::CloseSelected) | Some(Msg::CloseAt(_)) if opened.is_some() && n > 0 => {
                let i = match msg { Some(Msg::CloseAt(i)) if i < n => i, _ => *INDEX.lock().unwrap() };
                let gone = ITEMS.lock().unwrap().remove(i);
                winlist::close(gone.win.hwnd);
                if n == 1 { ACTIVE.store(false, SeqCst); finish(&app, false); opened = None; continue }
                { let mut x = INDEX.lock().unwrap(); if *x > i || *x >= n - 1 { *x = x.saturating_sub(1) } }
                let _ = app.emit_to(LABEL, "switcher:open", view());
            }
            Some(Msg::Commit) if opened.is_some() => { finish(&app, true); opened = None }
            Some(Msg::Cancel) if opened.is_some() => { finish(&app, false); opened = None }
            Some(_) => {}
        }
        // A quick Alt+Tab just switches; the panel appears when Alt stays down.
        if !shown && opened.is_some_and(|t| t.elapsed() >= Duration::from_millis(110)) { shown = true; show(&app) }
    }
}

fn finish(app: &AppHandle, switch: bool) {
    let target = ITEMS.lock().unwrap().get(*INDEX.lock().unwrap()).map(|i| i.win.hwnd);
    if let (true, Some(h)) = (switch, target) { crate::commands::bring_forward(app, h) }
    hide(app);
    *CLOSED.lock().unwrap() = Some(Instant::now());
    ITEMS.lock().unwrap().clear();
}

// ---------------------------------------------------------------- window pictures

static SHOTS: Mutex<Option<HashMap<i64, Vec<u8>>>> = Mutex::new(None);

/// `http://shot.localhost/<hwnd>?w=<px>`: a picture of the window (BMP), or its last one while it's
/// minimised; 404 when there is none (the page shows the app's icon).
pub fn shot_protocol(request: tauri::http::Request<Vec<u8>>, responder: tauri::UriSchemeResponder) {
    std::thread::spawn(move || {
        let uri = request.uri();
        let hwnd: i64 = uri.path().trim_matches('/').parse().unwrap_or(0);
        let w = uri.query().and_then(|q| q.split('&').find_map(|kv| kv.strip_prefix("w="))).and_then(|v| v.parse().ok()).unwrap_or(900);
        // Only windows the switcher is showing.
        let known = ITEMS.lock().unwrap().iter().any(|i| i.win.hwnd == hwnd);
        let img = if known { capture(HWND(hwnd as _), w) } else { None };
        let mut g = SHOTS.lock().unwrap();
        let cache = g.get_or_insert_with(HashMap::new);
        if cache.len() > 40 { cache.retain(|h, _| unsafe { IsWindow(Some(HWND(*h as _))).as_bool() }) }
        let body = match img { Some(b) => { cache.insert(hwnd, b.clone()); Some(b) } None if known => cache.get(&hwnd).cloned(), None => None };
        drop(g);
        // The ring and the strip show the same picture; every opening has its own address (g=).
        let r = tauri::http::Response::builder().header("Cache-Control", "max-age=120").header("Access-Control-Allow-Origin", "*");
        responder.respond(match body { Some(b) => r.header("Content-Type", "image/bmp").body(b), None => r.status(404).body(Vec::new()) }.unwrap());
    });
}

fn capture(h: HWND, width: i32) -> Option<Vec<u8>> {
    use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};
    use windows::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS};
    unsafe {
        // Sizes below are physical pixels whatever the thread's default is.
        windows::Win32::UI::HiDpi::SetThreadDpiAwarenessContext(windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        if IsIconic(h).as_bool() || IsHungAppWindow(h).as_bool() { return None }
        let (mut wr, mut fr) = (RECT::default(), RECT::default());
        GetWindowRect(h, &mut wr).ok()?;
        // Without the invisible resize borders.
        if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut fr as *mut _ as _, std::mem::size_of::<RECT>() as u32).is_err() { fr = wr }
        let (ww, wh) = (wr.right - wr.left, wr.bottom - wr.top);
        let (cx, cy) = ((fr.left - wr.left).max(0), (fr.top - wr.top).max(0));
        let (cw, ch) = ((fr.right - fr.left).min(ww - cx), (fr.bottom - fr.top).min(wh - cy));
        if cw < 8 || ch < 8 { return None }
        let tw = width.clamp(64, 3200).min(cw);
        let th = ((ch as i64 * tw as i64) / cw as i64).max(1) as i32;
        let screen = GetDC(None);
        let (src, dst) = (CreateCompatibleDC(Some(screen)), CreateCompatibleDC(Some(screen)));
        let full = CreateCompatibleBitmap(screen, ww, wh);
        let o1 = SelectObject(src, full.into());
        let printed = PrintWindow(h, src, PRINT_WINDOW_FLAGS(2)).as_bool(); // PW_RENDERFULLCONTENT
        let bi = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: tw, biHeight: th, biPlanes: 1, biBitCount: 24, ..Default::default() }, ..Default::default() };
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let small = CreateDIBSection(Some(screen), &bi, DIB_RGB_COLORS, &mut bits, None, 0);
        let mut out = None;
        if let (true, Ok(small)) = (printed, &small) {
            let o2 = SelectObject(dst, (*small).into());
            SetStretchBltMode(dst, HALFTONE);
            let _ = SetBrushOrgEx(dst, 0, 0, None);
            let _ = StretchBlt(dst, 0, 0, tw, th, Some(src), cx, cy, cw, ch, SRCCOPY);
            let _ = GdiFlush();
            let size = (tw as usize * 3).div_ceil(4) * 4 * th as usize;
            let mut b = Vec::with_capacity(54 + size);
            b.extend_from_slice(b"BM");
            b.extend_from_slice(&((54 + size) as u32).to_le_bytes());
            b.extend_from_slice(&[0; 4]);
            b.extend_from_slice(&54u32.to_le_bytes());
            b.extend_from_slice(std::slice::from_raw_parts(&bi.bmiHeader as *const _ as *const u8, 40));
            let px = std::slice::from_raw_parts(bits as *const u8, size);
            // All black: the app drew nothing into the picture. Its icon says more.
            if px.iter().step_by(101).any(|v| *v > 6) { b.extend_from_slice(px); out = Some(b) }
            SelectObject(dst, o2);
        }
        if let Ok(s) = small { let _ = DeleteObject(s.into()); }
        SelectObject(src, o1);
        let _ = DeleteObject(full.into());
        let _ = DeleteDC(src);
        let _ = DeleteDC(dst);
        ReleaseDC(None, screen);
        out
    }
}
