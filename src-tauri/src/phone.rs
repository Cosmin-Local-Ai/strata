//! Phone widget: files and text between this PC and a phone on the same network, with nothing to
//! install: the phone scans a QR code and gets a small web page (phone.html) served by Strata.
//!
//! The server only runs while you share (it stops by itself after 10 minutes without use), only
//! answers private network addresses, and every address contains a random 128-bit key that changes
//! each time sharing starts. Files from the phone go to Downloads\From phone; the phone can only fetch
//! the files you picked for it.

use serde::Serialize;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use tiny_http::{Header, Method, Request, Response, Server};

const PORT: u16 = 47823;
const IDLE: Duration = Duration::from_secs(600);
const PAGE: &str = include_str!("phone.html");

#[derive(Serialize, Clone)]
pub struct Shared { id: String, name: String, size: u64, #[serde(skip)] path: PathBuf }
#[derive(Serialize, Clone)]
pub struct Received { name: String, path: String, size: u64, at: u64, text: Option<String> }

struct Running { server: Arc<Server>, key: String, port: u16, used: Instant, seen: bool }
static RUN: Mutex<Option<Running>> = Mutex::new(None);
static OUT: Mutex<Vec<Shared>> = Mutex::new(Vec::new());
static IN: Mutex<Vec<Received>> = Mutex::new(Vec::new());

#[derive(Serialize, Clone, Default)]
pub struct State { on: bool, url: String, qr: String, network: String, seen: bool, files: Vec<Shared>, received: Vec<Received> }

/// This PC's address on the home network: a real adapter (Ethernet or Wi-Fi) with a gateway and a
/// private address, so not a VPN's.
fn lan_ip() -> Option<(Ipv4Addr, String)> {
    crate::system::netinfo::lan_adapters().into_iter().find(|l| l.ip.is_private()).map(|l| (l.ip, l.name))
}

fn token() -> String { let mut b = [0u8; 16]; let _ = getrandom::fill(&mut b); b.iter().map(|x| format!("{x:02x}")).collect() }
fn now_ms() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0) }

pub fn state() -> State {
    let g = RUN.lock().unwrap();
    let mut s = State { files: OUT.lock().unwrap().clone(), received: IN.lock().unwrap().clone(), ..Default::default() };
    if let Some(r) = g.as_ref() {
        s.on = true;
        s.seen = r.seen;
        if let Some((ip, net)) = lan_ip() {
            s.url = format!("http://{ip}:{}/{}/", r.port, r.key);
            s.network = net;
            s.qr = qrcode::QrCode::new(&s.url).map(|c| c.render::<qrcode::render::svg::Color>().min_dimensions(180, 180).quiet_zone(true).build()).unwrap_or_default();
        }
    }
    s
}
fn changed(app: &AppHandle) { let _ = app.emit("phone:state", state()); }

pub fn start(app: &AppHandle) -> Result<State, String> {
    {
        let mut g = RUN.lock().unwrap();
        if let Some(r) = g.as_mut() { r.used = Instant::now() } else {
            lan_ip().ok_or("This PC isn't on a home network right now")?;
            // The same port each time, so one firewall permission is enough.
            let server = Server::http(("0.0.0.0", PORT)).or_else(|_| Server::http(("0.0.0.0", 0))).map_err(|e| format!("Couldn't start sharing: {e}"))?;
            let port = server.server_addr().to_ip().map(|a| a.port()).unwrap_or(PORT);
            let server = Arc::new(server);
            let key = token();
            log::info!("phone sharing on, port {port}");
            for _ in 0..4 {
                let (s, k, a) = (server.clone(), key.clone(), app.clone());
                std::thread::spawn(move || loop {
                    match s.recv_timeout(Duration::from_secs(5)) {
                        Ok(Some(rq)) => handle(&a, &k, rq),
                        Ok(None) => {}
                        Err(_) => return,
                    }
                    let mut g = RUN.lock().unwrap();
                    match g.as_ref() {
                        Some(r) if r.key != k => return,
                        None => return,
                        Some(r) if r.used.elapsed() > IDLE => { *g = None; drop(g); log::info!("phone sharing off (not used for 10 minutes)"); changed(&a); return }
                        _ => {}
                    }
                });
            }
            *g = Some(Running { server, key, port, used: Instant::now(), seen: false });
        }
    }
    changed(app);
    Ok(state())
}
pub fn stop(app: &AppHandle) {
    if let Some(r) = RUN.lock().unwrap().take() { r.server.unblock(); log::info!("phone sharing off") }
    changed(app);
}

/// Offer these files to the phone (folders are skipped).
pub fn share(app: &AppHandle, paths: Vec<String>) -> Result<State, String> {
    {
        let mut o = OUT.lock().unwrap();
        for p in paths {
            let path = PathBuf::from(&p);
            let Ok(m) = std::fs::metadata(&path) else { continue };
            if !m.is_file() || o.iter().any(|x| x.path == path) { continue }
            o.push(Shared { id: token(), name: path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), size: m.len(), path });
        }
    }
    start(app)
}
pub fn unshare(app: &AppHandle, id: &str) { OUT.lock().unwrap().retain(|f| f.id != id); changed(app) }
pub fn forget(app: &AppHandle) { IN.lock().unwrap().clear(); changed(app) }

/// A file name from the phone, made safe for this folder: no paths, no reserved names or characters.
fn safe_name(n: &str) -> String {
    let n = n.rsplit(['/', '\\']).next().unwrap_or("");
    let n: String = n.chars().map(|c| if c.is_control() || "<>:\"|?*".contains(c) { '_' } else { c }).collect();
    let n = n.trim().trim_end_matches(['.', ' ']).trim_start_matches('.');
    let (stem, ext) = n.rsplit_once('.').map(|(a, b)| (a, format!(".{}", b.chars().take(12).collect::<String>()))).unwrap_or((n, String::new()));
    let stem: String = stem.chars().take(120).collect();
    let up = stem.split('.').next().unwrap_or("").trim().to_uppercase();
    let reserved = ["CON", "PRN", "AUX", "NUL"].contains(&up.as_str()) || (up.len() == 4 && (up.starts_with("COM") || up.starts_with("LPT")));
    if stem.is_empty() { format!("file{ext}") } else if reserved { format!("_{stem}{ext}") } else { format!("{stem}{ext}") }
}
fn free_path(dir: &Path, name: &str) -> PathBuf {
    let p = dir.join(name);
    if !p.exists() { return p }
    let (stem, ext) = name.rsplit_once('.').map(|(a, b)| (a, format!(".{b}"))).unwrap_or((name, String::new()));
    (2..).map(|i| dir.join(format!("{stem} ({i}){ext}"))).find(|p| !p.exists()).unwrap()
}
pub fn inbox() -> PathBuf {
    let d = crate::local::folder_path("downloads").map(PathBuf::from).unwrap_or_else(|_| std::env::temp_dir()).join("From phone");
    let _ = std::fs::create_dir_all(&d);
    d
}

fn header(k: &str, v: &str) -> Header { Header::from_bytes(k.as_bytes(), v.as_bytes()).unwrap() }
fn text(code: u16, s: impl Into<String>, kind: &str) -> Response<std::io::Cursor<Vec<u8>>> {
    Response::from_string(s).with_status_code(code).with_header(header("Content-Type", kind)).with_header(header("Cache-Control", "no-store")).with_header(header("Referrer-Policy", "no-referrer"))
}

fn local(ip: IpAddr) -> bool {
    match ip { IpAddr::V4(v) => v.is_private() || v.is_loopback() || v.is_link_local(), IpAddr::V6(_) => false }
}

fn handle(app: &AppHandle, key: &str, mut rq: Request) {
    let from = rq.remote_addr().map(|a| a.ip());
    let url = rq.url().to_string();
    let (path, query) = url.split_once('?').unwrap_or((&url, ""));
    let mut parts = path.trim_start_matches('/').splitn(2, '/');
    if !from.is_some_and(local) || parts.next() != Some(key) { let _ = rq.respond(text(404, "Not found", "text/plain")); return }
    let rest = parts.next().unwrap_or("").to_string();
    let first = { let mut g = RUN.lock().unwrap(); g.as_mut().map(|r| { r.used = Instant::now(); !std::mem::replace(&mut r.seen, true) }).unwrap_or(false) };
    if first { changed(app) }
    match (rq.method(), rest.as_str()) {
        (Method::Get, "") => { let _ = rq.respond(text(200, PAGE, "text/html; charset=utf-8")); }
        (Method::Get, "list") => {
            let pc = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "PC".into());
            let _ = rq.respond(text(200, serde_json::json!({ "pc": pc, "files": *OUT.lock().unwrap() }).to_string(), "application/json"));
        }
        (Method::Get, f) if f.starts_with("f/") => {
            let found = OUT.lock().unwrap().iter().find(|x| x.id == f[2..]).cloned();
            match found.and_then(|x| std::fs::File::open(&x.path).ok().map(|h| (x, h))) {
                Some((x, h)) => {
                    let r = Response::from_file(h).with_header(header("Content-Type", "application/octet-stream"))
                        .with_header(header("Content-Disposition", &format!("attachment; filename*=UTF-8''{}", crate::services::urlencode(&x.name))));
                    let _ = rq.respond(r);
                    if let Some(r) = RUN.lock().unwrap().as_mut() { r.used = Instant::now() }
                }
                None => { let _ = rq.respond(text(404, "That file is gone", "text/plain")); }
            }
        }
        (Method::Put, "up") => {
            let name = query.split('&').find_map(|kv| kv.strip_prefix("name=")).map(crate::commands::percent_decode).unwrap_or_default();
            let r = receive(&mut rq, &safe_name(&name));
            match r {
                Ok(got) => {
                    let _ = rq.respond(text(200, "ok", "text/plain"));
                    crate::toasts::push(app, crate::notices::Toast { id: format!("phone-{}", now_ms()), app: "Phone".into(), target: got.path.clone(), title: got.name.clone(), body: "Received from your phone. Click to open it.".into(), source: "strata".into(), at: got.at, ..Default::default() });
                    IN.lock().unwrap().insert(0, got);
                    changed(app);
                }
                Err(e) => { log::warn!("phone upload: {e}"); let _ = rq.respond(text(500, e, "text/plain")); }
            }
        }
        (Method::Post, "text") => {
            let mut t = String::new();
            let ok = rq.as_reader().take(200_000).read_to_string(&mut t).is_ok();
            if ok && !t.trim().is_empty() {
                crate::capture::clipboard_text(&t);
                let at = now_ms();
                crate::toasts::push(app, crate::notices::Toast { id: format!("phone-{at}"), app: "Phone".into(), title: "Text from your phone".into(), body: format!("Copied: {}", t.chars().take(120).collect::<String>()), source: "strata".into(), at, ..Default::default() });
                IN.lock().unwrap().insert(0, Received { name: "Text".into(), path: String::new(), size: t.len() as u64, at, text: Some(t) });
                changed(app);
            }
            let _ = rq.respond(text(if ok { 200 } else { 400 }, "ok", "text/plain"));
        }
        _ => { let _ = rq.respond(text(404, "Not found", "text/plain")); }
    }
}

/// Stream the upload into the inbox (a ".part" file until it is complete).
fn receive(rq: &mut Request, name: &str) -> Result<Received, String> {
    let want = rq.body_length().ok_or("no length")? as u64;
    let dest = free_path(&inbox(), name);
    let part = dest.with_file_name(format!("{}.part", token()));
    let run = || -> std::io::Result<u64> {
        let mut f = std::fs::File::create(&part)?;
        let mut buf = vec![0u8; 256 * 1024];
        let mut n = 0u64;
        let r = rq.as_reader();
        loop {
            let k = r.read(&mut buf)?;
            if k == 0 { break }
            f.write_all(&buf[..k])?;
            n += k as u64;
            if let Some(r) = RUN.lock().unwrap().as_mut() { r.used = Instant::now() }
        }
        Ok(n)
    };
    let done = { let mut run = run; run() };
    match done {
        Ok(n) if n == want => std::fs::rename(&part, &dest).map_err(|e| e.to_string())?,
        Ok(_) => { let _ = std::fs::remove_file(&part); return Err("The phone stopped sending".into()) }
        Err(e) => { let _ = std::fs::remove_file(&part); return Err(e.to_string()) }
    }
    Ok(Received { name: dest.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), path: dest.to_string_lossy().into(), size: want, at: now_ms(), text: None })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_stay_in_the_folder() {
        assert_eq!(safe_name("..\\..\\Windows\\evil.exe"), "evil.exe");
        assert_eq!(safe_name("../../.bashrc"), "bashrc");
        assert_eq!(safe_name("a:b?.txt"), "a_b_.txt");
        assert_eq!(safe_name("CON.txt"), "_CON.txt");
        assert_eq!(safe_name(".."), "file");
        assert_eq!(safe_name(""), "file");
        assert_eq!(safe_name("IMG 1.HEIC"), "IMG 1.HEIC");
        assert!(!local("8.8.8.8".parse().unwrap()) && local("192.168.1.4".parse().unwrap()));
    }
}
