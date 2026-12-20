//! Network widget extras: data used per day, ping to the router and to the internet, speed test.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::Ipv4Addr;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

// ---------------------------------------------------------------- data used per day

#[derive(Serialize, Deserialize, Clone, Copy, Default, PartialEq, Debug)]
pub struct Used { pub down: u64, pub up: u64 }
#[derive(Serialize, Deserialize, Default)]
struct Book { days: BTreeMap<String, Used> }
static BOOK: Mutex<Option<(Book, Instant)>> = Mutex::new(None);

fn path() -> std::path::PathBuf { crate::config::local_dir().join("network-use.json") }
fn load() -> Book { std::fs::read(path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default() }

/// Local calendar day, "2026-12-20".
fn today() -> String {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    format!("{:04}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay)
}

fn add(b: &mut Book, more: Used, day: String) {
    let d = b.days.entry(day).or_default();
    d.down += more.down;
    d.up += more.up;
    while b.days.len() > 31 { b.days.pop_first(); }
}

/// Bytes since the previous stats reading (counted while Strata runs).
pub fn record(down: u64, up: u64) {
    let mut g = BOOK.lock().unwrap();
    let (b, saved) = g.get_or_insert_with(|| (load(), Instant::now()));
    add(b, Used { down, up }, today());
    if saved.elapsed() > Duration::from_secs(60) {
        *saved = Instant::now();
        let _ = std::fs::write(path(), serde_json::to_vec(b).unwrap_or_default());
    }
}
pub fn usage() -> BTreeMap<String, Used> {
    let mut g = BOOK.lock().unwrap();
    g.get_or_insert_with(|| (load(), Instant::now())).0.days.clone()
}

// ---------------------------------------------------------------- ping

#[derive(Serialize, Default)]
pub struct Ping { /** Milliseconds; None = no answer. */ router: Option<f64>, internet: Option<f64>, has_router: bool, ip: String, adapter: String, wifi: bool }

fn icmp(to: Ipv4Addr) -> Option<f64> {
    use windows::Win32::NetworkManagement::IpHelper::{IcmpCloseHandle, IcmpCreateFile, IcmpSendEcho, ICMP_ECHO_REPLY};
    unsafe {
        let h = IcmpCreateFile().ok()?;
        let data = *b"strata";
        let mut reply = [0u64; 32];
        let t = Instant::now();
        let n = IcmpSendEcho(h, u32::from_ne_bytes(to.octets()), data.as_ptr() as _, data.len() as u16, None, reply.as_mut_ptr() as _, 256, 1000);
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        let _ = IcmpCloseHandle(h);
        (n > 0 && (*(reply.as_ptr() as *const ICMP_ECHO_REPLY)).Status == 0).then_some(ms)
    }
}

pub fn ping() -> Ping {
    let lan = super::netinfo::lan_adapters().into_iter().next();
    let gw = lan.as_ref().and_then(|l| l.gateway);
    // At the same time, so one that doesn't answer doesn't hold up the other.
    let r = std::thread::spawn(move || gw.and_then(icmp));
    let internet = icmp(Ipv4Addr::new(1, 1, 1, 1)).or_else(|| icmp(Ipv4Addr::new(8, 8, 8, 8)));
    Ping { router: r.join().ok().flatten(), internet, has_router: gw.is_some(), ip: lan.as_ref().map(|l| l.ip.to_string()).unwrap_or_default(), wifi: lan.as_ref().is_some_and(|l| l.wifi), adapter: lan.map(|l| l.name).unwrap_or_default() }
}

// ---------------------------------------------------------------- speed test (speed.cloudflare.com, no key)

static TESTING: AtomicBool = AtomicBool::new(false);
#[derive(Serialize, Clone)]
struct Progress { phase: &'static str, mbps: f64 }

/// Megabits per second over four connections: 5 s each way, the first second (connections speeding up)
/// not counted.
fn run(app: &AppHandle, phase: &'static str, work: fn(&ureq::Agent, &AtomicU64, &AtomicBool)) -> f64 {
    let (n, stop) = (Arc::new(AtomicU64::new(0)), Arc::new(AtomicBool::new(false)));
    let threads: Vec<_> = (0..4).map(|_| {
        let (n, stop) = (n.clone(), stop.clone());
        std::thread::spawn(move || {
            let a = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(8))).build().new_agent();
            while !stop.load(SeqCst) { let was = n.load(SeqCst); work(&a, &n, &stop); if n.load(SeqCst) == was { std::thread::sleep(Duration::from_millis(200)) } }
        })
    }).collect();
    std::thread::sleep(Duration::from_secs(1));
    let (t, from) = (Instant::now(), n.load(SeqCst));
    let mut mbps = 0.0;
    while t.elapsed() < Duration::from_secs(4) {
        std::thread::sleep(Duration::from_millis(200));
        mbps = (n.load(SeqCst) - from) as f64 * 8.0 / 1e6 / t.elapsed().as_secs_f64();
        let _ = app.emit("net:speed", Progress { phase, mbps });
    }
    stop.store(true, SeqCst);
    for t in threads { let _ = t.join(); }
    mbps
}

fn down(a: &ureq::Agent, n: &AtomicU64, stop: &AtomicBool) {
    let Ok(r) = a.get("https://speed.cloudflare.com/__down?bytes=50000000").call() else { return };
    let mut r = r.into_body().into_reader();
    let mut b = vec![0u8; 64 * 1024];
    while !stop.load(SeqCst) { match r.read(&mut b) { Ok(k) if k > 0 => { n.fetch_add(k as u64, SeqCst); } _ => return } }
}

/// Counts bytes as they're taken for sending; ends early when the test is over.
struct Zeros<'a> { left: usize, n: &'a AtomicU64, stop: &'a AtomicBool }
impl Read for Zeros<'_> {
    fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
        if self.stop.load(SeqCst) { return Ok(0) }
        let k = b.len().min(self.left);
        b[..k].fill(0);
        self.left -= k;
        self.n.fetch_add(k as u64, SeqCst);
        Ok(k)
    }
}
fn up(a: &ureq::Agent, n: &AtomicU64, stop: &AtomicBool) {
    let mut z = Zeros { left: 10_000_000, n, stop };
    let _ = a.post("https://speed.cloudflare.com/__up").content_type("application/octet-stream").send(ureq::SendBody::from_reader(&mut z));
    let _ = std::io::sink().flush();
}

pub fn speed_test(app: &AppHandle) -> Result<(f64, f64), String> {
    if TESTING.swap(true, SeqCst) { return Err("A test is already running".into()) }
    let d = run(app, "down", down);
    let u = if d > 0.0 { run(app, "up", up) } else { 0.0 };
    TESTING.store(false, SeqCst);
    if d <= 0.0 { Err("Couldn't reach the speed test server".into()) } else { Ok((d, u)) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn days_add_up_and_old_ones_go() {
        let mut b = Book::default();
        let u = |d, u| Used { down: d, up: u };
        add(&mut b, u(500, 50), "2026-01-01".into());
        add(&mut b, u(200, 20), "2026-01-01".into());
        assert_eq!(b.days["2026-01-01"], u(700, 70));
        for i in 1..=31 { add(&mut b, u(1, 1), format!("2026-02-{i:02}")) }
        assert_eq!(b.days.len(), 31);
        assert!(!b.days.contains_key("2026-01-01"));
    }
}
