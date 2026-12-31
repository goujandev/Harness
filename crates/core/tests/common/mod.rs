//! A scripted fake API and an engine wired to it.
#![allow(dead_code)]
use harness_core::{agent::Engine, model::*, store::Store};
use serde_json::{Value, json};
use std::{collections::VecDeque, sync::{Arc, Mutex}, time::Duration};
use tokio::{io::{AsyncReadExt, AsyncWriteExt}, sync::mpsc};


pub type Log = Arc<Mutex<Vec<Value>>>;
pub fn text(t: &str) -> Value { json!({"content": t}) }
pub fn call(name: &str, args: Value) -> Value { raw(name, &args.to_string()) }
pub fn raw(name: &str, args: &str) -> Value { json!({"tool_calls": [{"index": 0, "id": format!("c{}", rand()), "function": {"name": name, "arguments": args}}]}) }
pub fn rand() -> u64 { use std::hash::{BuildHasher, Hasher}; std::hash::RandomState::new().build_hasher().finish() }

/// Replies in order. The last reply repeats.
pub async fn api(replies: Vec<Value>) -> (String, Log) {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let (url, log) = (format!("http://{}", l.local_addr().unwrap()), Log::default());
    let (q, lg) = (Arc::new(Mutex::new(VecDeque::from(replies))), log.clone());
    tokio::spawn(async move {
        while let Ok((mut s, _)) = l.accept().await {
            let (q, lg) = (q.clone(), lg.clone());
            tokio::spawn(async move {
                let (mut b, mut t) = (Vec::new(), [0u8; 65536]);
                let body = loop {
                    let n = s.read(&mut t).await.unwrap_or(0);
                    if n == 0 { return; }
                    b.extend_from_slice(&t[..n]);
                    if let Some(h) = b.windows(4).position(|w| w == b"\r\n\r\n") {
                        let len: usize = String::from_utf8_lossy(&b[..h]).lines().find_map(|l| l.to_lowercase().strip_prefix("content-length:").map(|x| x.trim().parse().unwrap())).unwrap_or(0);
                        if b.len() >= h + 4 + len { break serde_json::from_slice::<Value>(&b[h + 4..h + 4 + len]).unwrap(); }
                    }
                };
                lg.lock().unwrap().push(body);
                let r = { let mut q = q.lock().unwrap(); if q.len() > 1 { q.pop_front().unwrap() } else { q[0].clone() } };
                if let Some(ms) = r["fixture_delay_ms"].as_u64() {
                    tokio::time::sleep(Duration::from_millis(ms)).await;
                }
                let fin = if r["tool_calls"].is_array() { "tool_calls" } else { "stop" };
                let out = format!("HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\n\r\ndata: {}\n\ndata: {}\n\ndata: {}\n\ndata: [DONE]\n\n",
                    json!({"choices": [{"delta": {"reasoning_content": "I should look at this carefully. "}}]}), json!({"choices": [{"delta": r}]}),
                    json!({"choices": [{"delta": {}, "finish_reason": fin}], "usage": {"prompt_tokens": 1000, "completion_tokens": 100}}));
                let _ = s.write_all(out.as_bytes()).await;
                let _ = s.shutdown().await;
            });
        }
    });
    (url, log)
}

pub struct T { pub e: Arc<Engine>, pub rx: mpsc::UnboundedReceiver<Event>, pub dir: tempfile::TempDir, pub log: Log, pub chat: i64 }
impl T {
    pub async fn new(replies: Vec<Value>, tweak: impl FnOnce(&mut Settings)) -> T {
        let (url, log) = api(replies).await;
        let store = Store::memory().unwrap();
        let mut s = Settings::default();
        s.providers[0].base = url;
        tweak(&mut s);
        store.put("app", &s).unwrap();
        let (tx, rx) = mpsc::unbounded_channel();
        let e = Engine::new(store, Arc::new(move |ev| { let _ = tx.send(ev); }), Arc::new(|k| (k == "near-api-key").then(|| "k".into())));
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.txt"), "one\n").unwrap();
        let chat = e.new_chat(dir.path().to_str().unwrap(), &NewMessage::default()).unwrap();
        T { e, rx, dir, log, chat }
    }
    pub fn send(&self, t: &str) { self.e.send(self.chat, NewMessage { text: t.into(), ..Default::default() }).unwrap(); }
    pub async fn next(&mut self) -> Event { tokio::time::timeout(Duration::from_secs(20), self.rx.recv()).await.expect("timed out").unwrap() }
    pub async fn done(&mut self) -> &'static str { loop { if let Event::Done { outcome, chat, .. } = self.next().await && chat == self.chat { return outcome; } } }
    pub async fn ask(&mut self) -> Ask { loop { if let Event::State { live, .. } = self.next().await && let Some(a) = live.asks.first() { return a.clone(); } } }
    pub fn tools(&self) -> Vec<(bool, String)> { self.e.store.items(self.chat).unwrap().into_iter().filter_map(|r| match r.item { Item::Tool { ok, text, .. } => Some((ok, text)), _ => None }).collect() }
    pub fn file(&self, n: &str) -> Option<String> { std::fs::read_to_string(self.dir.path().join(n)).ok() }
    pub fn requests(&self) -> Vec<Value> { self.log.lock().unwrap().clone() }
}
