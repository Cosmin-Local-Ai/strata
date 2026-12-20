//! Ask widget: the AI that already runs on this PC. Strata has no AI and no server of its own: it
//! talks to any OpenAI-compatible server (Basalt, llama.cpp and its forks, LM Studio, Ollama, Jan,
//! KoboldCpp), found on the usual local ports or at the address you set. Answers stream to the card.

use serde::Serialize;
use serde_json::{json, Value};
use std::io::BufRead;
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

#[derive(Serialize, Clone)]
pub struct Server { pub name: String, pub url: String, pub models: Vec<String>, /** Still reading its model into memory. */ pub loading: bool }

const PORTS: &[(u16, &str)] = &[(8080, "Local AI"), (1234, "LM Studio"), (11434, "Ollama"), (1337, "Jan"), (5001, "KoboldCpp")];

fn agent(t: Duration) -> ureq::Agent {
    ureq::Agent::config_builder().http_status_as_error(false).timeout_connect(Some(Duration::from_millis(400))).timeout_global(Some(t)).build().new_agent()
}

/// "localhost:8080", "http://…/v1/" → "http://localhost:8080"
fn clean(u: &str) -> String {
    let u = u.trim().trim_end_matches('/').trim_end_matches("/v1").trim_end_matches('/');
    if u.is_empty() || u.contains("://") { u.into() } else { format!("http://{u}") }
}

fn probe(url: &str, name: &str) -> Option<Server> {
    let mut r = agent(Duration::from_millis(1500)).get(format!("{url}/v1/models")).call().ok()?;
    if r.status().as_u16() != 200 { return None }
    let server = r.headers().get("server").and_then(|v| v.to_str().ok()).unwrap_or("").to_lowercase();
    let v: Value = r.body_mut().read_json().ok()?;
    let models: Vec<String> = v["data"].as_array()?.iter().filter_map(|m| m["id"].as_str().map(String::from)).filter(|m| !m.to_lowercase().contains("embed") && !m.to_lowercase().contains("rerank")).collect();
    let owner = v["data"][0]["owned_by"].as_str().unwrap_or("").to_lowercase();
    let name = if server.contains("basalt") || owner.contains("basalt") { "Basalt" } else if owner.contains("llamacpp") { "llama.cpp" } else { name };
    let loading = v["data"].as_array().is_some_and(|a| a.iter().all(|m| m["status"]["value"] == "loading"));
    (!models.is_empty()).then(|| Server { name: name.into(), url: url.into(), models, loading })
}

/// The servers answering now: your own address if set, else the usual ports (asked at the same time).
pub fn servers(app: &AppHandle) -> Vec<Server> {
    let own = clean(&app.state::<crate::AppState>().store.get().ai_url);
    if !own.is_empty() { return probe(&own, "Your server").into_iter().collect() }
    let mut found: Vec<Server> = PORTS.iter().map(|(p, n)| std::thread::spawn(move || probe(&format!("http://127.0.0.1:{p}"), n))).collect::<Vec<_>>()
        .into_iter().filter_map(|t| t.join().ok().flatten()).collect();
    // One that is ready goes before one that is loading.
    found.sort_by_key(|s| s.loading);
    found
}

/// The newest question; an older one still streaming stops when it changes.
static CURRENT: AtomicU64 = AtomicU64::new(0);
pub fn stop() { CURRENT.fetch_add(1, SeqCst); }

/// Ask the model. Text arrives as `ai:text` events ({id, text}: everything so far); returns the whole answer.
pub fn ask(app: &AppHandle, id: &str, messages: Value) -> Result<String, String> {
    let me = CURRENT.fetch_add(1, SeqCst) + 1;
    let s = servers(app).into_iter().next().ok_or("no-ai")?;
    if s.loading { return Err(format!("{} is still loading its model. Try again in a moment.", s.name)) }
    let want = app.state::<crate::AppState>().store.get().ai_model;
    let model = if s.models.contains(&want) { want } else { s.models[0].clone() };
    // Short answers, without the long thinking these models do by default. Servers that don't know the
    // two extra fields ignore them; one that refuses them gets the plain request.
    let plain = json!({ "model": model, "messages": messages, "stream": true, "temperature": 0.3, "max_tokens": 1500 });
    let mut quick = plain.clone();
    quick["chat_template_kwargs"] = json!({ "enable_thinking": false });
    quick["reasoning_effort"] = json!("low");
    let http = agent(Duration::from_secs(180));
    let post = |b: &Value| http.post(format!("{}/v1/chat/completions", s.url)).send_json(b).map_err(|e| format!("The AI server didn't answer: {e}"));
    let mut r = post(&quick)?;
    if r.status().as_u16() == 400 || r.status().as_u16() == 422 { r = post(&plain)? }
    if r.status().as_u16() != 200 {
        let code = r.status().as_u16();
        let t = r.body_mut().read_to_string().unwrap_or_default();
        return Err(format!("The AI server answered {code}: {}", t.chars().take(200).collect::<String>()));
    }
    let mut text = String::new();
    let mut last = std::time::Instant::now();
    for line in std::io::BufReader::new(r.into_body().into_reader()).lines() {
        if CURRENT.load(SeqCst) != me { return Err("stopped".into()) }
        let line = line.map_err(|e| format!("The AI server stopped: {e}"))?;
        let Some(d) = line.strip_prefix("data:").map(str::trim) else { continue };
        if d == "[DONE]" { break }
        let Ok(v) = serde_json::from_str::<Value>(d) else { continue };
        if let Some(e) = v["error"]["message"].as_str() { return Err(e.into()) }
        if let Some(t) = v["choices"][0]["delta"]["content"].as_str() { text.push_str(t) }
        if last.elapsed() > Duration::from_millis(50) {
            last = std::time::Instant::now();
            let _ = app.emit_to(crate::cards::LABEL, "ai:text", json!({ "id": id, "text": without_thinking(&text) }));
        }
    }
    Ok(without_thinking(&text).to_string())
}

/// Some servers put the model's thinking in the answer: <think>…</think>.
fn without_thinking(t: &str) -> &str {
    let t = t.trim_start();
    if !t.starts_with("<think>") { return t }
    t.split_once("</think>").map(|x| x.1.trim_start()).unwrap_or("")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn addresses_and_thinking() {
        assert_eq!(clean(" localhost:8080/v1/ "), "http://localhost:8080");
        assert_eq!(clean("https://pc.lan/v1"), "https://pc.lan");
        assert_eq!(clean(""), "");
        assert_eq!(without_thinking("<think>a</think>\n\nHi"), "Hi");
        assert_eq!(without_thinking("<think>still"), "");
        assert_eq!(without_thinking("Hi"), "Hi");
    }
}
