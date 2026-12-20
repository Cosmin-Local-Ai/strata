//! GIF widget: search, save and serve the picture on the tile.
//! Search: GIPHY with your own free key (Credential Manager), else Wikimedia Commons, which needs none.
//! A link works too: a direct picture link, or a GIPHY / Tenor / other page that names its GIF.
//! The chosen file is kept in %APPDATA%\Strata\gifs, so the tile never goes back to the network.

use serde::Serialize;
use serde_json::Value;
use std::path::PathBuf;

#[derive(Serialize)]
pub struct Found { pub title: String, pub preview: String, pub url: String }
#[derive(Serialize)]
pub struct Results { pub source: &'static str, pub items: Vec<Found>, pub next: Option<u32> }

const MAX: u64 = 25 << 20;
const KEEP: usize = 24;

fn dir() -> PathBuf { let d = crate::config::data_dir().join("gifs"); let _ = std::fs::create_dir_all(&d); d }
fn agent() -> ureq::Agent {
    ureq::Agent::config_builder().http_status_as_error(false).user_agent("Strata-dock (Windows desktop app)").timeout_global(Some(std::time::Duration::from_secs(40))).build().new_agent()
}

pub fn search(q: &str, offset: u32) -> Result<Results, String> {
    match crate::secrets::get("giphy")? { Some(k) => giphy(&k, q, offset), None => commons(q, offset) }
}

fn giphy(key: &str, q: &str, offset: u32) -> Result<Results, String> {
    let e = crate::services::urlencode;
    let base = if q.trim().is_empty() { "https://api.giphy.com/v1/gifs/trending?".to_string() } else { format!("https://api.giphy.com/v1/gifs/search?q={}&", e(q.trim())) };
    let mut r = agent().get(format!("{base}api_key={}&limit=24&offset={offset}&rating=pg-13", e(key))).call().map_err(|_| "Couldn't reach GIPHY")?;
    match r.status().as_u16() {
        200 => {}
        401 | 403 => return Err("GIPHY refused the key. Check it, or remove it to search Wikimedia.".into()),
        429 => return Err("GIPHY's limit for free keys (100 searches an hour) is used up.".into()),
        c => return Err(format!("GIPHY answered {c}")),
    }
    let v: Value = r.body_mut().read_json().map_err(|e| e.to_string())?;
    let items: Vec<Found> = v["data"].as_array().into_iter().flatten().filter_map(|g| {
        let im = &g["images"];
        let url = ["downsized", "fixed_height", "original"].iter().find_map(|k| im[*k]["url"].as_str())?;
        Some(Found { title: g["title"].as_str().unwrap_or("").into(), preview: im["fixed_width_small"]["url"].as_str().unwrap_or(url).into(), url: url.into() })
    }).collect();
    let more = v["pagination"]["total_count"].as_u64().unwrap_or(0) > (offset as u64 + items.len() as u64);
    Ok(Results { source: "GIPHY", next: (more && !items.is_empty()).then_some(offset + 24), items })
}

fn commons(q: &str, offset: u32) -> Result<Results, String> {
    let q = if q.trim().is_empty() { "cat" } else { q.trim() };
    let u = format!("https://commons.wikimedia.org/w/api.php?action=query&format=json&generator=search&gsrnamespace=6&gsrlimit=24&gsroffset={offset}&gsrsearch={}&prop=imageinfo&iiprop=url%7Csize%7Cmime&iiurlwidth=200", crate::services::urlencode(&format!("{q} filemime:image/gif")));
    let mut r = agent().get(u).call().map_err(|_| "Couldn't reach Wikimedia")?;
    if r.status().as_u16() != 200 { return Err(format!("Wikimedia answered {}", r.status().as_u16())) }
    let v: Value = r.body_mut().read_json().map_err(|e| e.to_string())?;
    let mut pages: Vec<&Value> = v["query"]["pages"].as_object().into_iter().flat_map(|o| o.values()).collect();
    pages.sort_by_key(|p| p["index"].as_u64().unwrap_or(0));
    let items = pages.into_iter().filter_map(|p| {
        let i = &p["imageinfo"][0];
        if i["size"].as_u64()? > MAX { return None }
        let url = i["url"].as_str()?;
        Some(Found { title: p["title"].as_str().unwrap_or("").trim_start_matches("File:").trim_end_matches(".gif").into(), preview: i["thumburl"].as_str().unwrap_or(url).into(), url: url.into() })
    }).collect();
    Ok(Results { source: "Wikimedia Commons", items, next: v["continue"]["gsroffset"].as_u64().map(|n| n as u32) })
}

fn ext(b: &[u8]) -> Option<&'static str> {
    if b.starts_with(b"GIF8") { Some("gif") }
    else if b.len() > 12 && &b[..4] == b"RIFF" && &b[8..12] == b"WEBP" { Some("webp") }
    else if b.starts_with(&[0x89, b'P', b'N', b'G']) { Some("png") }
    else if b.starts_with(&[0xFF, 0xD8, 0xFF]) { Some("jpg") }
    else { None }
}

fn fetch(url: &str) -> Result<Vec<u8>, String> {
    if !url.starts_with("https://") { return Err("Paste a link that starts with https://".into()) }
    let mut r = agent().get(url).call().map_err(|e| format!("Couldn't open the link: {e}"))?;
    if r.status().as_u16() != 200 { return Err(format!("The link answered {}", r.status().as_u16())) }
    r.body_mut().with_config().limit(MAX).read_to_vec().map_err(|_| "That picture is too large (25 MB at most)".into())
}

/// The GIF a web page is about: GIPHY by its ID, others by the page's own preview picture.
fn gif_in_page(url: &str, html: &str) -> Option<String> {
    if url.contains("giphy.com/") {
        let id = url.split(['?', '#']).next()?.trim_end_matches('/').rsplit(['/', '-']).next()?;
        if id.len() > 6 && id.chars().all(|c| c.is_ascii_alphanumeric()) { return Some(format!("https://i.giphy.com/media/{id}/giphy.gif")) }
    }
    let links: Vec<&str> = html.split(['"', '\'']).filter(|s| s.starts_with("https://")).collect();
    links.iter().find(|s| s.split('?').next().unwrap_or("").ends_with(".gif")).map(|s| s.replace("&amp;", "&"))
}

fn store(b: &[u8]) -> Result<String, String> {
    use sha2::Digest;
    let ext = ext(b).ok_or("That isn't a GIF or picture")?;
    let name: String = sha2::Sha256::digest(b).iter().take(8).map(|x| format!("{x:02x}")).collect();
    let p = dir().join(format!("{name}.{ext}"));
    std::fs::write(&p, b).map_err(|e| e.to_string())?;
    Ok(p.to_string_lossy().into())
}

/// Save the GIF behind `url`; returns the saved file.
pub fn save(url: &str) -> Result<String, String> {
    let b = fetch(url.trim())?;
    if ext(&b).is_some() { return store(&b) }
    let g = gif_in_page(url, &String::from_utf8_lossy(&b)).ok_or("No GIF found at that link")?;
    store(&fetch(&g)?)
}
pub fn import(path: &str) -> Result<String, String> {
    if std::fs::metadata(path).map_err(|e| e.to_string())?.len() > MAX { return Err("That picture is too large (25 MB at most)".into()) }
    store(&std::fs::read(path).map_err(|e| e.to_string())?)
}

/// Saved GIFs, newest first. The oldest beyond 24 go, except those on the dock (`used`).
pub fn recent(used: &[String]) -> Vec<String> {
    let mut v: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(dir()).into_iter().flatten().flatten()
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path()))).collect();
    v.sort_by(|a, b| b.0.cmp(&a.0));
    v.into_iter().enumerate().filter_map(|(i, (_, p))| {
        let s = p.to_string_lossy().into_owned();
        if i >= KEEP && !used.iter().any(|u| u.eq_ignore_ascii_case(&s)) { let _ = std::fs::remove_file(&p); return None }
        Some(s)
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn page_links() {
        assert_eq!(gif_in_page("https://giphy.com/gifs/cat-funny-JIX9t2j0ZTN9S", "").unwrap(), "https://i.giphy.com/media/JIX9t2j0ZTN9S/giphy.gif");
        assert_eq!(gif_in_page("https://tenor.com/view/x-1", r#"<meta content="https://media1.tenor.com/m/abc/x.gif">"#).unwrap(), "https://media1.tenor.com/m/abc/x.gif");
        assert!(gif_in_page("https://example.com", "<p>no</p>").is_none());
    }
}
