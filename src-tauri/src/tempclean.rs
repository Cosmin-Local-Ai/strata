//! Storage widget: temporary files. Looks at your temp folder and Windows' own (where Windows allows),
//! and only ever touches things nothing has created or changed for a day and no program has open:
//! * a top-level folder counts as old only when everything inside it is;
//! * before a folder is deleted it is renamed; Windows refuses that while any file in it is in use,
//!   so a running program never loses half of its unpacked files;
//! * links (junctions, symlinks) are never followed, only skipped.

use serde::Serialize;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

const DAY: Duration = Duration::from_secs(24 * 3600);
const REPARSE: u32 = 0x400;

#[derive(Serialize, Clone, Copy, Default, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Temp {
    /// Old enough to clean.
    pub bytes: u64,
    pub items: u64,
    /// Left alone: newer than a day or in use.
    pub kept: u64,
}

fn roots() -> Vec<PathBuf> {
    let mut v = vec![std::env::temp_dir()];
    if let Some(w) = std::env::var_os("WINDIR") { v.push(PathBuf::from(w).join("Temp")) }
    v
}

/// Newest change inside `p` and its size; None when part of it can't be read or is a link.
fn measure(p: &Path) -> Option<(SystemTime, u64)> {
    let m = std::fs::symlink_metadata(p).ok()?;
    if m.file_attributes() & REPARSE != 0 { return None }
    let mut newest = m.modified().ok()?.max(m.created().ok()?);
    if !m.is_dir() { return Some((newest, m.len())) }
    let mut total = 0;
    for e in std::fs::read_dir(p).ok()? {
        let (t, b) = measure(&e.ok()?.path())?;
        newest = newest.max(t);
        total += b;
    }
    Some((newest, total))
}

fn walk(roots: &[PathBuf], older: Duration, mut each: impl FnMut(&Path, u64) -> bool) -> Temp {
    let mut t = Temp::default();
    let now = SystemTime::now();
    for r in roots {
        for e in std::fs::read_dir(r).into_iter().flatten().flatten() {
            let p = e.path();
            match measure(&p) {
                Some((newest, bytes)) if now.duration_since(newest).is_ok_and(|d| d >= older) => {
                    if each(&p, bytes) { t.bytes += bytes; t.items += 1 } else { t.kept += 1 }
                }
                _ => t.kept += 1,
            }
        }
    }
    t
}

fn remove(p: &Path) -> bool {
    if !p.is_dir() { return std::fs::remove_file(p).is_ok() }
    let Some(parent) = p.parent() else { return false };
    let away = parent.join(format!("strata-clean-{:x}", SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0)));
    if std::fs::rename(p, &away).is_err() { return false }
    std::fs::remove_dir_all(&away).is_ok()
}

pub fn scan() -> Temp { walk(&roots(), DAY, |_, _| true) }
pub fn clean() -> Temp {
    let t = walk(&roots(), DAY, |p, _| remove(p));
    log::info!("temporary files cleaned: {t:?}");
    t
}

#[cfg(test)]
mod tests {
    use super::*;
    fn age(p: &Path) {
        let old = SystemTime::now() - Duration::from_secs(3 * 24 * 3600);
        use std::os::windows::fs::{FileTimesExt, OpenOptionsExt};
        // 0x02000000: FILE_FLAG_BACKUP_SEMANTICS, needed to open a folder.
        let f = std::fs::OpenOptions::new().write(true).custom_flags(0x0200_0000).open(p).unwrap();
        f.set_times(std::fs::FileTimes::new().set_modified(old).set_created(old)).unwrap();
    }
    #[test]
    fn cleans_only_old_unused_entries() {
        let r = std::env::temp_dir().join(format!("strata-test-{}", std::process::id()));
        let mk = |n: &str, old: bool| { let d = r.join(n); std::fs::create_dir_all(&d).unwrap(); let f = d.join("a.bin"); std::fs::write(&f, [0u8; 1000]).unwrap(); if old { age(&f); age(&d) } };
        mk("old", true);
        mk("fresh", false);
        mk("busy", true);
        // Old folder, one new file inside: in use by something, stays whole.
        mk("mixed", true);
        std::fs::write(r.join("mixed").join("new.bin"), [0u8; 10]).unwrap();
        std::fs::write(r.join("old.tmp"), [0u8; 500]).unwrap();
        age(&r.join("old.tmp"));
        // Someone else's files reached through a link must survive.
        let outside = std::env::temp_dir().join(format!("strata-test-out-{}", std::process::id()));
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("keep.txt"), b"keep").unwrap();
        let linked = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(r.join("link")).arg(&outside).output().unwrap().status.success();
        assert!(linked);
        let open = std::fs::File::open(r.join("busy").join("a.bin")).unwrap();
        let roots = [r.clone()];
        assert_eq!(walk(&roots, DAY, |_, _| true).bytes, 2500);
        let t = walk(&roots, DAY, |p, _| remove(p));
        assert_eq!((t.bytes, t.items), (1500, 2));
        drop(open);
        assert!(!r.join("old").exists() && !r.join("old.tmp").exists());
        assert!(r.join("fresh/a.bin").exists() && r.join("mixed/a.bin").exists() && r.join("busy/a.bin").exists());
        assert!(outside.join("keep.txt").exists());
        std::fs::remove_dir(r.join("link")).unwrap();
        std::fs::remove_dir_all(&r).unwrap();
        std::fs::remove_dir_all(&outside).unwrap();
    }
}
