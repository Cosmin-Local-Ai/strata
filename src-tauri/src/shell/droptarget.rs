//! Files dropped onto the dock (pin by drag and drop), handled by Strata itself.
//!
//! The webview's own drop handling never saw a drag over the dock (nothing was logged on a real
//! drag from Explorer), so the dock window and every window inside it get Strata's OLE drop target
//! instead. It reports the pointer while a drag with files is over the dock (`dock:drag` with
//! client px) and the paths on drop (`dock:drop`); the page decides where a pin goes.

use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use tauri::{AppHandle, Emitter};
use windows::Win32::Foundation::{HWND, LPARAM, POINT, POINTL};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::System::Com::{DVASPECT_CONTENT, FORMATETC, IDataObject, TYMED_HGLOBAL};
use windows::Win32::System::Ole::{
    CF_HDROP, DROPEFFECT, DROPEFFECT_LINK, DROPEFFECT_NONE, IDropTarget, IDropTarget_Impl, OleInitialize, RegisterDragDrop, ReleaseStgMedium,
    RevokeDragDrop,
};
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};
use windows::Win32::UI::WindowsAndMessaging::EnumChildWindows;
use windows::core::{BOOL, implement};

#[implement(IDropTarget)]
struct Target {
    app: AppHandle,
    label: String,
    /// The dock's top-level window: positions are reported in its client coordinates.
    top: isize,
    files: std::cell::Cell<bool>,
}

impl Target {
    fn client(&self, pt: &POINTL) -> (i32, i32) {
        let mut p = POINT { x: pt.x, y: pt.y };
        unsafe { let _ = ScreenToClient(HWND(self.top as _), &mut p); }
        (p.x, p.y)
    }
}

fn paths(data: Option<&IDataObject>) -> Vec<String> {
    let Some(data) = data else { return vec![] };
    let fmt = FORMATETC { cfFormat: CF_HDROP.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
    unsafe {
        let Ok(mut medium) = data.GetData(&fmt) else { return vec![] };
        let hdrop = HDROP(medium.u.hGlobal.0 as _);
        let n = DragQueryFileW(hdrop, 0xFFFF_FFFF, None);
        let mut out = Vec::new();
        for i in 0..n {
            let len = DragQueryFileW(hdrop, i, None) as usize;
            let mut buf = vec![0u16; len + 1];
            DragQueryFileW(hdrop, i, Some(&mut buf));
            out.push(OsString::from_wide(&buf[..len]).to_string_lossy().into_owned());
        }
        ReleaseStgMedium(&mut medium);
        out
    }
}

fn has_files(data: Option<&IDataObject>) -> bool {
    let Some(data) = data else { return false };
    let fmt = FORMATETC { cfFormat: CF_HDROP.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
    unsafe { data.QueryGetData(&fmt).is_ok() }
}

impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, data: windows::core::Ref<'_, IDataObject>, _keys: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> windows::core::Result<()> {
        let files = has_files(data.as_ref());
        self.files.set(files);
        log::info!("dock drag enter ({}): files={files}", self.label);
        if files {
            let (x, y) = self.client(pt);
            let _ = self.app.emit_to(self.label.as_str(), "dock:drag", serde_json::json!({ "x": x, "y": y }));
        }
        unsafe { *effect = if files { DROPEFFECT_LINK } else { DROPEFFECT_NONE } };
        Ok(())
    }
    fn DragOver(&self, _keys: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> windows::core::Result<()> {
        if self.files.get() {
            let (x, y) = self.client(pt);
            let _ = self.app.emit_to(self.label.as_str(), "dock:drag", serde_json::json!({ "x": x, "y": y }));
        }
        unsafe { *effect = if self.files.get() { DROPEFFECT_LINK } else { DROPEFFECT_NONE } };
        Ok(())
    }
    fn DragLeave(&self) -> windows::core::Result<()> {
        let _ = self.app.emit_to(self.label.as_str(), "dock:dragleave", ());
        Ok(())
    }
    fn Drop(&self, data: windows::core::Ref<'_, IDataObject>, _keys: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> windows::core::Result<()> {
        let list = paths(data.as_ref());
        let (x, y) = self.client(pt);
        log::info!("dock drop ({}) at {x},{y}: {list:?}", self.label);
        let _ = self.app.emit_to(self.label.as_str(), "dock:drop", serde_json::json!({ "x": x, "y": y, "paths": list }));
        unsafe { *effect = if list.is_empty() { DROPEFFECT_NONE } else { DROPEFFECT_LINK } };
        Ok(())
    }
}

/// Register on the dock window and every window inside it (the webview's windows, which get the
/// pointer). Must run on the dock's UI thread. Safe to repeat: the webview may recreate its windows.
pub fn attach(app: &AppHandle, label: &str, top: HWND) {
    unsafe {
        // OLE (not just COM) must be initialised on this thread for drag and drop.
        let ole = OleInitialize(None);
        let mut wins = vec![top];
        unsafe extern "system" fn each(h: HWND, lp: LPARAM) -> BOOL {
            unsafe { (*(lp.0 as *mut Vec<HWND>)).push(h) };
            true.into()
        }
        let _ = EnumChildWindows(Some(top), Some(each), LPARAM(&mut wins as *mut _ as isize));
        let mut ok = 0;
        for h in &wins {
            let t: IDropTarget = Target { app: app.clone(), label: label.to_string(), top: top.0 as isize, files: false.into() }.into();
            let _ = RevokeDragDrop(*h);
            match RegisterDragDrop(*h, &t) {
                Ok(()) => ok += 1,
                Err(e) => log::warn!("drop target on {:?}: {e}", h.0),
            }
        }
        log::info!("dock drop targets ({label}): {ok} of {} windows (OLE {ole:?})", wins.len());
    }
}
