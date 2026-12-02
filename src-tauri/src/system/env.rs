//! What programs started from Strata inherit: a fresh environment and a sensible start folder.
//!
//! Children inherit Strata's environment block, which Windows captured when Strata started. A tool that
//! later adds itself to PATH (Docker, Node, ...) stayed invisible to them until Strata restarted.
//! Explorer rebuilds its block when Windows broadcasts an environment change; Strata does the same,
//! just before it starts something: the user's current system + user variables
//! (CreateEnvironmentBlock, what Explorer uses) replace the inherited ones. Variables only Strata has
//! are left alone.
//!
//! Strata's own start folder (system32 after a sign-in autostart) is also what children got when
//! nothing else was given: it is set to the profile folder at startup, as Explorer gives them.

use std::sync::Mutex;
use std::time::{Duration, Instant};

static LAST: Mutex<Option<Instant>> = Mutex::new(None);

/// Start in the user's profile folder (what Explorer gives a program without a "Start in").
pub fn init() {
    if let Ok(home) = std::env::var("USERPROFILE") {
        let _ = std::env::set_current_dir(&home);
    }
    refresh();
}

/// The profile folder, for launches that need an explicit start folder.
pub fn home() -> String {
    std::env::var("USERPROFILE").unwrap_or_else(|_| "C:\\".into())
}

/// Bring Strata's environment up to date with the registry (at most every 2 s; it takes ~1 ms).
pub fn refresh() {
    {
        let mut last = LAST.lock().unwrap();
        if last.is_some_and(|t| t.elapsed() < Duration::from_secs(2)) { return }
        *last = Some(Instant::now());
    }
    let Some(vars) = user_block() else { return };
    for (k, v) in vars {
        // Per-process values Windows keeps in the block (=C:, =ExitCode) aren't variables.
        if k.is_empty() || k.starts_with('=') { continue }
        if std::env::var(&k).ok().as_deref() != Some(v.as_str()) {
            // SAFETY: set_var is unsafe because another thread reading the environment at the same
            // time could see a torn value; Windows' environment functions take a lock (no tearing).
            unsafe { std::env::set_var(&k, &v) };
        }
    }
}

fn user_block() -> Option<Vec<(String, String)>> {
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::Security::TOKEN_QUERY;
    use windows::Win32::System::Environment::{CreateEnvironmentBlock, DestroyEnvironmentBlock};
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY | windows::Win32::Security::TOKEN_DUPLICATE, &mut token).ok()?;
        let mut block: *mut core::ffi::c_void = std::ptr::null_mut();
        let made = CreateEnvironmentBlock(&mut block, Some(token), false);
        let _ = CloseHandle(token);
        made.ok()?;
        // A list of NUL-terminated UTF-16 "NAME=value" strings, ended by an empty one.
        let mut out = Vec::new();
        let mut p = block as *const u16;
        loop {
            let mut len = 0;
            while *p.add(len) != 0 { len += 1 }
            if len == 0 { break }
            let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, len));
            // Skip the first char when looking for '=' (names like "=C:" start with one).
            if let Some((i, _)) = s.char_indices().skip(1).find(|c| c.1 == '=') {
                out.push((s[..i].to_string(), s[i + 1..].to_string()));
            }
            p = p.add(len + 1);
        }
        let _ = DestroyEnvironmentBlock(block);
        Some(out)
    }
}
