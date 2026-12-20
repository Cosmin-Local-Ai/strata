//! Arrange rules: put chosen apps in fixed places of a komorebi workspace, e.g. on workspace "I"
//! (UltrawideVerticalStack): the browser in the middle, Discord on the left, Spotify on the right.
//!
//! komorebi has no "this app goes in that column" rule, but its layouts fill containers in order
//! (UltrawideVerticalStack: 1st = middle, 2nd = left, the rest stack on the right) and `promote`
//! moves the focused window to the first slot. Promoting the apps in reverse order leaves them in
//! the listed order.
//!
//! It happens once, after you sign in to Windows: as soon as every listed app is open, or when only
//! some of them have come up after a while. From then on your windows are yours: opening a browser,
//! restarting Strata or komorebi, or moving things yourself never sets it off again (D-061).

use super::{komorebic, KState};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ArrangeRule {
    /// Workspace name, e.g. "I".
    pub workspace: String,
    /// Places in layout order; each lists the exes that may take it (e.g. any browser).
    pub slots: Vec<Vec<String>>,
}

/// How long after sign-in arranging may still happen.
const WINDOW: Duration = Duration::from_secs(5 * 60);
/// With only some of the apps open, how long to wait for the others.
const PATIENCE: Duration = Duration::from_secs(90);

/// Arranged this session, or too late to.
static DONE: AtomicBool = AtomicBool::new(false);
static FIRST_PAIR: Mutex<Option<Instant>> = Mutex::new(None);

/// Time since this user signed in (locking the PC doesn't restart it). Unknown counts as long ago.
fn signed_in_for() -> Duration {
    use windows::Win32::System::RemoteDesktop::{WTSFreeMemory, WTSQuerySessionInformationW, WTSSessionInfo, WTSINFOW, WTS_CURRENT_SESSION};
    unsafe {
        let mut p = windows::core::PWSTR::null();
        let mut n = 0u32;
        if WTSQuerySessionInformationW(None, WTS_CURRENT_SESSION, WTSSessionInfo, &mut p, &mut n).is_err() || p.is_null() { return Duration::MAX }
        let i = &*(p.0 as *const WTSINFOW);
        let t = if n as usize >= std::mem::size_of::<WTSINFOW>() && i.LogonTime > 0 { i.CurrentTime - i.LogonTime } else { i64::MAX };
        WTSFreeMemory(p.0 as _);
        if t < 0 { Duration::MAX } else { Duration::from_millis((t / 10_000) as u64) }
    }
}

/// The open app for each place, in the rule's order: the first name in a place's list that is open.
fn wanted(rule: &ArrangeRule, open: &[String]) -> Vec<String> {
    rule.slots.iter().filter_map(|alts| alts.iter().find_map(|a| open.iter().find(|c| a.eq_ignore_ascii_case(c)))).cloned().collect()
}

pub fn check(s: &KState, rules: &[ArrangeRule]) {
    if rules.is_empty() || !s.online || s.paused || DONE.load(Ordering::SeqCst) {
        return;
    }
    if signed_in_for() > WINDOW {
        DONE.store(true, Ordering::SeqCst);
        return;
    }
    for m in &s.monitors {
        for w in &m.workspaces {
            let Some(rule) = rules.iter().find(|r| r.workspace.eq_ignore_ascii_case(&w.name)) else { continue };
            if w.monocle || w.maximized || m.focused_workspace != w.index {
                continue;
            }
            let wanted = wanted(rule, &w.containers);
            if wanted.len() < 2 {
                continue;
            }
            let since = *FIRST_PAIR.lock().unwrap().get_or_insert_with(Instant::now);
            if wanted.len() < rule.slots.len() && since.elapsed() < PATIENCE {
                continue;
            }
            if DONE.swap(true, Ordering::SeqCst) {
                return;
            }
            let in_place = w.containers.iter().zip(&wanted).all(|(c, want)| c.eq_ignore_ascii_case(want));
            if in_place {
                return;
            }
            log::info!("komorebi arrange (once after sign-in): workspace {} -> {:?}", w.name, wanted);
            std::thread::spawn(move || {
                // Let the new window finish appearing before moving things around.
                std::thread::sleep(Duration::from_millis(800));
                let back = unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() }.0 as i64;
                super::without_animation(|| for exe in wanted.iter().rev() {
                    let _ = komorebic(&["eager-focus", exe]);
                    // Promote acts on the focused window: wait until it really is this app's.
                    if !wait_foreground(exe) {
                        log::warn!("komorebi arrange: {exe} did not take focus; stopping");
                        break;
                    }
                    let _ = komorebic(&["promote"]);
                    std::thread::sleep(Duration::from_millis(150));
                });
                if back != 0 {
                    crate::system::winlist::activate(back, false, None);
                }
            });
            return;
        }
    }
}

/// Up to 1.5 s for the foreground window to belong to `exe`.
fn wait_foreground(exe: &str) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    for _ in 0..30 {
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid)); }
        let path = crate::shell::gamemode::process_path(pid);
        if path.rsplit(['\\', '/']).next().is_some_and(|n| n.eq_ignore_ascii_case(exe)) {
            std::thread::sleep(Duration::from_millis(80));
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn first_name_wins_and_sign_in_time_is_known() {
        let r = ArrangeRule { workspace: "I".into(), slots: vec![vec!["vivaldi.exe".into(), "chrome.exe".into()], vec!["Discord.exe".into()], vec!["Spotify.exe".into()]] };
        let open = |l: &[&str]| l.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(wanted(&r, &open(&["chrome.exe", "Spotify.exe", "Vivaldi.exe", "discord.exe"])), ["Vivaldi.exe", "discord.exe", "Spotify.exe"]);
        assert_eq!(wanted(&r, &open(&["chrome.exe", "Spotify.exe"])), ["chrome.exe", "Spotify.exe"]);
        assert!(signed_in_for() < Duration::from_secs(400 * 24 * 3600));
        println!("signed in for {:?}", signed_in_for());
    }
}
