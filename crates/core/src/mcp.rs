//! MCP servers: starting, watching and calling them. Servers run outside the folder sandbox.
use rmcp::model::{CallToolRequestParams, ClientCapabilities, ClientConfig, ContentBlock, Implementation, ProtocolVersion};
use rmcp::service::{Peer, RoleClient, RunningService, ServiceError, ServiceExt};
use rmcp::transport::{StreamableHttpClientTransport, TokioChildProcess, streamable_http_client::StreamableHttpClientTransportConfig, which_command};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, atomic::{AtomicU64, Ordering}};
use std::time::Duration;
use tokio::io::AsyncReadExt;
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;

const HANDSHAKE: Duration = Duration::from_secs(60);
/// How long a task waits for a server that is still starting before going on without it.
const PATIENCE: Duration = Duration::from_secs(20);
const SHOWN: usize = 24_000;
const NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Server {
    pub id: String, pub name: String,
    /// Only for this folder; every folder when empty.
    pub folder: Option<String>,
    pub on: bool, pub command: String, pub args: Vec<String>, pub url: String,
    /// Names only. The values live in Credential Manager.
    pub env: Vec<String>, pub headers: Vec<String>,
}
impl Server {
    pub fn secret(&self, name: &str) -> String { format!("mcp-{}-{name}", self.id) }
    pub fn applies(&self, folder: &str) -> bool { self.on && self.folder.as_deref().is_none_or(|f| f == folder) }
    pub fn check(&self) -> Result<(), String> {
        if clean(&self.name).is_empty() { return Err("Give the server a name.".into()); }
        if self.command.trim().is_empty() == self.url.trim().is_empty() { return Err("Enter either a command or a URL.".into()); }
        if !self.url.trim().is_empty() && !self.url.starts_with("http://") && !self.url.starts_with("https://") { return Err("The URL must start with https:// or http://.".into()); }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Tool { pub server: String, pub name: String, pub about: String, #[serde(skip)] pub full: String, #[serde(skip)] schema: Value, #[serde(skip)] pub server_name: String }
#[derive(Debug, Clone, Serialize)]
pub struct Info { pub id: String, pub state: &'static str, pub error: String, pub tools: Vec<Tool>, pub log: String, pub pid: Option<u32> }

struct Conn { state: watch::Sender<St>, tools: Mutex<Vec<Tool>>, peer: Mutex<Option<Peer<RoleClient>>>, log: Arc<Mutex<VecDeque<u8>>>, stop: CancellationToken, ended: CancellationToken, pid: Mutex<Option<u32>> }
#[derive(Debug, Clone, PartialEq)]
enum St { Starting, Ready, Failed(String), Crashed(String) }

pub struct Reply { pub ok: bool, pub text: String, pub images: Vec<Vec<u8>> }
type Keys = Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;

pub struct Mcp { conns: Mutex<HashMap<String, Arc<Conn>>>, long: Mutex<VecDeque<(u64, i64, String)>>, next: AtomicU64, keys: Keys, changed: Arc<dyn Fn() + Send + Sync> }

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> { m.lock().unwrap_or_else(|p| p.into_inner()) }
/// Letters, digits, - and single underscores, so tool names stay valid and `__` always separates server from tool.
fn clean(s: &str) -> String {
    let mut out = String::new();
    for c in s.trim().chars() { let c = if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }; if !(c == '_' && out.ends_with('_')) { out.push(c); } }
    out.trim_matches('_').into()
}
fn full_name(server: &str, tool: &str, taken: &[Tool]) -> String {
    let tool: String = tool.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
    let mut n: String = format!("mcp__{}__{tool}", clean(server).chars().take(24).collect::<String>()).chars().take(64).collect();
    let mut i = 2;
    while taken.iter().any(|t| t.full == n) { let tail = format!("_{i}"); n = n.chars().take(64 - tail.len()).collect::<String>() + &tail; i += 1; }
    n
}

impl Mcp {
    pub fn new(keys: Keys, changed: Arc<dyn Fn() + Send + Sync>) -> Self { Self { conns: Default::default(), long: Default::default(), next: AtomicU64::new(1), keys, changed } }

    pub fn info(&self) -> Vec<Info> {
        lock(&self.conns).iter().map(|(id, c)| {
            let (state, error) = match &*c.state.borrow() { St::Starting => ("starting", String::new()), St::Ready => ("ready", String::new()), St::Failed(e) => ("failed", e.clone()), St::Crashed(e) => ("crashed", e.clone()) };
            Info { id: id.clone(), state, error, tools: lock(&c.tools).clone(), log: String::from_utf8_lossy(lock(&c.log).make_contiguous()).into_owned(), pid: *lock(&c.pid) }
        }).collect()
    }

    /// Start (or restart) a server in the background.
    pub fn start(&self, s: &Server) {
        self.stop(&s.id);
        let c = Arc::new(Conn { state: watch::Sender::new(St::Starting), tools: Default::default(), peer: Default::default(), log: Default::default(), stop: CancellationToken::new(), ended: CancellationToken::new(), pid: Default::default() });
        lock(&self.conns).insert(s.id.clone(), c.clone());
        let mut vals = HashMap::new();
        for n in s.env.iter().chain(&s.headers) { if let Some(v) = (self.keys)(&s.secret(n)) { vals.insert(n.clone(), v); } }
        let (s, changed) = (s.clone(), self.changed.clone());
        changed();
        tokio::spawn(async move {
            let _ended = c.ended.clone().drop_guard();
            let up = tokio::select! {
                r = tokio::time::timeout(HANDSHAKE, connect(&s, &vals, &c)) => r.unwrap_or_else(|_| Err("It did not answer within 60 seconds.".into())),
                _ = c.stop.cancelled() => return,
            };
            let run = match up { Ok(r) => r, Err(e) => { c.state.send_replace(St::Failed(e)); changed(); return; } };
            *lock(&c.peer) = Some(run.peer().clone());
            c.state.send_replace(St::Ready);
            changed();
            let kill = run.cancellation_token();
            let wait = run.waiting();
            tokio::pin!(wait);
            tokio::select! {
                _ = &mut wait => { *lock(&c.peer) = None; c.state.send_replace(St::Crashed("It stopped unexpectedly.".into())); changed(); }
                _ = c.stop.cancelled() => { *lock(&c.peer) = None; kill.cancel(); let _ = tokio::time::timeout(Duration::from_secs(5), wait).await; }
            }
        });
    }
    pub fn stop(&self, id: &str) { if let Some(c) = lock(&self.conns).remove(id) { c.stop.cancel(); (self.changed)(); } }
    /// Stop every server and wait briefly for them to go.
    pub async fn stop_all(&self) {
        let all: Vec<_> = lock(&self.conns).drain().map(|x| x.1).collect();
        for c in &all { c.stop.cancel(); }
        let _ = tokio::time::timeout(Duration::from_secs(4), futures_util::future::join_all(all.iter().map(|c| c.ended.cancelled()))).await;
    }

    /// Smart Auto may use already-started servers, but must never launch a package runner on its own.
    pub async fn tools(&self, servers: &[Server], folder: &str, cancel: &CancellationToken, autostart: bool) -> Vec<Tool> {
        let mut on: Vec<&Server> = servers.iter().filter(|s| s.applies(folder)).collect();
        on.sort_by(|a, b| (&a.name, &a.id).cmp(&(&b.name, &b.id)));
        for s in &on {
            // A crash gets a fresh start with each task. A server that never worked waits for the user.
            let go = lock(&self.conns).get(&s.id).is_none_or(|c| matches!(*c.state.borrow(), St::Crashed(_)));
            if go && autostart { self.start(s); }
        }
        let conns: Vec<Arc<Conn>> = on.iter().filter_map(|s| lock(&self.conns).get(&s.id).cloned()).collect();
        let ready = futures_util::future::join_all(conns.iter().map(|c| { let mut rx = c.state.subscribe(); async move { let _ = rx.wait_for(|s| *s != St::Starting).await; } }));
        tokio::select! { _ = tokio::time::timeout(PATIENCE, ready) => {}, _ = cancel.cancelled() => {} }
        let mut out: Vec<Tool> = vec![];
        for c in conns {
            if *c.state.borrow() != St::Ready { continue; }
            for mut t in lock(&c.tools).clone() { t.full = full_name(&t.server_name, &t.name, &out); out.push(t); }
        }
        out
    }

    pub async fn call(&self, t: &Tool, args: &Value, limit: Duration, cancel: &CancellationToken) -> Result<Reply, String> {
        let gone = || format!("The {} server is not running. The user can restart it in Settings.", t.server_name);
        let c = lock(&self.conns).get(&t.server).cloned().ok_or_else(gone)?;
        let peer = lock(&c.peer).clone().ok_or_else(gone)?;
        let mut p = CallToolRequestParams::new(t.name.clone());
        if let Value::Object(m) = args { p = p.with_arguments(m.clone()); }
        // Dropping the call tells the server it was cancelled.
        let r = tokio::select! {
            r = peer.call_tool(p) => r,
            _ = tokio::time::sleep(limit) => return Err(format!("{} did not finish within {} seconds. It may still have had an effect.", t.name, limit.as_secs())),
            _ = cancel.cancelled() => return Err("Stopped by the user.".into()),
        };
        let r = match r {
            Ok(r) => r,
            Err(ServiceError::McpError(e)) => return Err(format!("{} refused the call: {}", t.server_name, e.message)),
            Err(error @ (ServiceError::TransportClosed | ServiceError::TransportSend(_))) => {
                // A failed call can return before the background waiter notices
                // the disconnect. Never hand a closed peer to the next tool.
                if matches!(error, ServiceError::TransportClosed) && lock(&c.peer).take().is_some() {
                    c.state.send_replace(St::Crashed("It stopped unexpectedly.".into()));
                    (self.changed)();
                }
                return Err(format!("The {} server stopped during this call. It may or may not have finished the work. The user can restart it in Settings.", t.server_name));
            }
            Err(e) => return Err(format!("The call to {} failed: {e}", t.server_name)),
        };
        let (mut text, mut images) = (vec![], vec![]);
        for b in &r.content {
            match b {
                ContentBlock::Text(x) => text.push(x.text.to_string()),
                ContentBlock::Image(i) => { use base64::Engine as _; match base64::engine::general_purpose::STANDARD.decode(&i.data) { Ok(b) if images.len() < 4 => images.push(b), Ok(_) => text.push("(another image was left out)".into()), Err(_) => text.push("(an unreadable image)".into()) } }
                ContentBlock::Resource(x) => { let v = serde_json::to_value(x).unwrap_or_default(); text.push(v["resource"]["text"].as_str().map_or_else(|| "(a binary resource)".into(), String::from)); }
                ContentBlock::ResourceLink(x) => text.push(format!("Resource: {}", x.uri)),
                _ => text.push("(content of a kind Alloy cannot show)".into()),
            }
        }
        if text.is_empty() && let Some(v) = &r.structured_content { text.push(serde_json::to_string_pretty(v).unwrap_or_default()); }
        Ok(Reply { ok: r.is_error != Some(true), text: text.join("\n"), images })
    }

    /// Keep long results and return the first part with instructions for reading on.
    pub fn trim(&self, chat: i64, text: String) -> String {
        if text.len() <= SHOWN { return text; }
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let mut l = lock(&self.long);
        l.push_back((id, chat, text));
        while l.len() > 12 { l.pop_front(); }
        drop(l);
        self.more(chat, id, 0).unwrap_or_default()
    }
    pub fn more(&self, chat: i64, id: u64, from: usize) -> Result<String, String> {
        let l = lock(&self.long);
        let t = &l.iter().find(|x| x.0 == id && x.1 == chat).ok_or("That result is no longer kept. Call the tool again.")?.2;
        let (a, b) = (t.floor_char_boundary(from.min(t.len())), t.floor_char_boundary((from.saturating_add(SHOWN)).min(t.len())));
        Ok(if b < t.len() { format!("{}\n\n[Showing {a}-{b} of {} characters. For the next part call read_result with id {id} and offset {b}.]", &t[a..b], t.len()) } else { t[a..b].to_string() })
    }
}

/// Definitions for the model, plus the tool for reading long results.
pub fn defs(tools: &[Tool]) -> Vec<Value> {
    if tools.is_empty() { return vec![]; }
    let mut v: Vec<Value> = tools.iter().map(|t| json!({"type": "function", "function": {"name": t.full, "description": t.about, "parameters": t.schema}})).collect();
    v.push(json!({"type": "function", "function": {"name": "read_result", "description": "Read the next part of a long result from an mcp__ tool.", "parameters": {"type": "object", "properties": {"id": {"type": "integer"}, "offset": {"type": "integer"}}, "required": ["id", "offset"]}}}));
    v
}

async fn connect(s: &Server, vals: &HashMap<String, String>, c: &Arc<Conn>) -> Result<RunningService<RoleClient, ClientConfig>, String> {
    let mut me = ClientConfig::default();
    me.capabilities = ClientCapabilities::default();
    me.client_info = Implementation::new("alloy", env!("CARGO_PKG_VERSION"));
    let me = me.with_protocol_version(ProtocolVersion::LATEST_WITH_INITIALIZE);
    // ${NAME} in arguments and URLs is filled from the saved values, so secrets need not be written there.
    let fill = |t: &str| vals.iter().fold(t.to_string(), |t, (k, v)| t.replace(&format!("${{{k}}}"), v));
    let run = if !s.command.trim().is_empty() {
        let mut cmd = which_command(s.command.trim()).map_err(|_| format!("Could not find the program {}.", s.command.trim()))?;
        cmd.args(s.args.iter().map(|a| fill(a)));
        for n in &s.env { if let Some(v) = vals.get(n) { cmd.env(n, v); } }
        if let Some(d) = s.folder.clone().or_else(|| std::env::var("USERPROFILE").ok()).filter(|d| Path::new(d).is_dir()) { cmd.current_dir(d); }
        let mut w = process_wrap::tokio::CommandWrap::from(cmd);
        w.wrap(process_wrap::tokio::CreationFlags(NO_WINDOW)).wrap(process_wrap::tokio::KillOnDrop);
        let (t, err) = TokioChildProcess::builder(w).stderr(std::process::Stdio::piped()).spawn().map_err(|e| format!("Could not start {}: {e}", s.command))?;
        *lock(&c.pid) = t.id();
        if let Some(mut err) = err {
            let log = c.log.clone();
            tokio::spawn(async move {
                let mut b = [0u8; 4096];
                while let Ok(n) = err.read(&mut b).await { if n == 0 { break; } let mut l = lock(&log); l.extend(&b[..n]); while l.len() > 8000 { l.pop_front(); } }
            });
        }
        me.serve(t).await.map_err(|e| format!("It started but did not speak MCP: {}", brief(&e.to_string())))?
    } else {
        let mut cfg = StreamableHttpClientTransportConfig::with_uri(fill(s.url.trim()));
        let mut extra = HashMap::new();
        for n in &s.headers {
            let Some(v) = vals.get(n) else { continue };
            if n.eq_ignore_ascii_case("authorization") && let Some(t) = v.strip_prefix("Bearer ") { cfg = cfg.auth_header(t.trim()); continue; }
            let k = http::HeaderName::try_from(n.as_str()).map_err(|_| format!("{n} is not a valid header name."))?;
            let mut v = http::HeaderValue::try_from(v.as_str()).map_err(|_| format!("The value for {n} is not valid."))?;
            v.set_sensitive(true);
            extra.insert(k, v);
        }
        me.serve(StreamableHttpClientTransport::from_config(cfg.custom_headers(extra))).await.map_err(|e| format!("Could not connect: {}", brief(&e.to_string())))?
    };
    let mut tools: Vec<Tool> = run.peer().list_all_tools().await.map_err(|e| format!("Could not list its tools: {}", brief(&e.to_string())))?.into_iter().map(|t| {
        let mut schema = Value::Object(Map::clone(&t.input_schema));
        if !schema["properties"].is_object() { schema["properties"] = json!({}); }
        Tool { server: s.id.clone(), server_name: s.name.clone(), name: t.name.to_string(), about: t.description.unwrap_or_default().chars().take(4000).collect(), full: String::new(), schema }
    }).collect();
    tools.sort_by(|a, b| a.name.cmp(&b.name));
    *lock(&c.tools) = tools;
    Ok(run)
}
fn brief(s: &str) -> String { s.lines().next().unwrap_or("").chars().take(220).collect() }

pub type ImportedServer = (Server, BTreeMap<String, String>);

/// Read the usual `mcpServers` JSON. Returns servers with their secret values, which the caller stores.
pub fn parse(text: &str) -> Result<Vec<ImportedServer>, String> {
    let v: Value = serde_json::from_str(text.trim()).or_else(|_| serde_json::from_str(&format!("{{{}}}", text.trim().trim_end_matches(',')))).map_err(|e| format!("That is not valid JSON: {e}"))?;
    let m = [&v["mcpServers"], &v["servers"], &v].into_iter().find_map(|x| x.as_object()).filter(|m| !m.is_empty() && m.values().all(|x| x["command"].is_string() || x["url"].is_string() || x["serverUrl"].is_string())).ok_or("No servers found. Paste JSON with an mcpServers section.")?;
    m.iter().map(|(name, x)| {
        let mut vals = BTreeMap::new();
        let mut take = |k: &str| -> Vec<String> {
            x[k].as_object().into_iter().flatten().map(|(n, v)| { vals.insert(n.clone(), v.as_str().map_or_else(|| v.to_string(), String::from)); n.clone() }).collect()
        };
        let (env, headers) = (take("env"), take("headers"));
        let s = Server {
            name: name.clone(), on: x["disabled"] != true, command: x["command"].as_str().unwrap_or("").into(), env, headers,
            args: x["args"].as_array().into_iter().flatten().map(|a| a.as_str().map_or_else(|| a.to_string(), String::from)).collect(),
            url: x["url"].as_str().or(x["serverUrl"].as_str()).unwrap_or("").into(), ..Default::default()
        };
        s.check().map_err(|e| format!("{name}: {e}"))?;
        Ok((s, vals))
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_standard_json() {
        let s = parse(r#"{"mcpServers":{"files":{"command":"npx","args":["-y","x"],"env":{"TOKEN":"secret"}},"web":{"url":"https://a.b/mcp","headers":{"Authorization":"Bearer t"},"disabled":true}}}"#).unwrap();
        assert_eq!((s.len(), s[0].0.args.len(), s[0].0.env[0].as_str(), s[0].1["TOKEN"].as_str(), s[1].0.on), (2, 2, "TOKEN", "secret", false));
        assert!(!serde_json::to_string(&s[0].0).unwrap().contains("secret"), "values must not be stored with the settings");
        assert_eq!(parse(r#""a": {"command": "x"},"#).unwrap()[0].0.name, "a");
        for bad in ["nope", "{}", r#"{"mcpServers":{"a":{}}}"#] { assert!(parse(bad).is_err()); }
    }
    #[test]
    fn names_are_valid_and_unique() {
        let mut all = vec![];
        for t in ["get.item", "get_item", &"x".repeat(90), &"x".repeat(91)] { let full = full_name("My  server__!", t, &all); assert!(full.len() <= 64); all.push(Tool { server: "".into(), server_name: "".into(), name: t.into(), about: "".into(), full, schema: Value::Null }); }
        assert_eq!(all[0].full, "mcp__My_server__get_item");
        assert_eq!(all.iter().map(|t| &t.full).collect::<std::collections::HashSet<_>>().len(), 4);
    }
    #[test]
    fn long_results_can_be_read_in_parts() {
        let m = Mcp::new(Arc::new(|_| None), Arc::new(|| {}));
        let text = "é".repeat(20_000);
        let first = m.trim(1, text.clone());
        assert!(first.contains("read_result with id 1 and offset 24000"));
        assert!(m.more(2, 1, 0).is_err(), "another chat must not read it");
        let rest = m.more(1, 1, 24_000).unwrap();
        assert_eq!(first.split("\n\n[").next().unwrap().to_string() + &rest, text);
    }
}
