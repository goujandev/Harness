//! OpenAI-compatible streaming chat client with retries.
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::time::Duration;
use tokio_util::sync::CancellationToken;
use crate::model::{Discovery, Limit, Provider, Settings};

const IDLE: Duration = Duration::from_secs(180);
const ATTEMPTS: u32 = 5;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Call {
    pub id: String,
    pub name: String,
    pub args: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Usage {
    pub prompt: u64,
    pub cached: u64,
    pub completion: u64,
}

#[derive(Debug, Clone, Default)]
pub struct Reply {
    pub content: String,
    /// Generated raster images. Never place base64 in visible Markdown, CLI arguments or logs.
    pub images: Vec<Vec<u8>>,
    pub reasoning: String,
    pub calls: Vec<Call>,
    pub finish: String,
    pub usage: Usage,
    /// False when the provider omitted its accounting or only sent a partial total.
    pub usage_reported: bool,
    /// Optional on OpenAI-compatible endpoints. Omission does not mean zero cache hits.
    pub cache_reported: bool,
    pub limits: Vec<Limit>,
    /// Size of the last context, which may be smaller than aggregate token usage.
    pub context: Option<u64>,
    pub context_window: Option<u64>,
}

pub enum Delta<'a> {
    Reasoning(&'a str),
    Content(&'a str),
    /// The connection failed part-way: discard what was streamed for this step.
    Reset,
    Retrying { attempt: u32, wait: Duration, why: &'a str },
}

#[derive(Debug, Clone, PartialEq)]
pub enum ApiError {
    Stopped,
    Auth,
    Offline(String),
    RateLimited(Option<u64>),
    Server(String),
    Rejected(String),
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Self::Stopped => write!(f, "Stopped"),
            Self::Auth => write!(f, "The API key was missing or not accepted. Check it in Settings."),
            Self::Offline(_) => write!(f, "Could not reach the model provider. Check your connection."),
            Self::RateLimited(_) => write!(f, "The provider is rate limiting requests. Try again shortly."),
            Self::Server(m) => write!(f, "The provider had a problem: {m}"),
            Self::Rejected(m) => write!(f, "The provider rejected the request: {m}"),
        }
    }
}

impl ApiError {
    fn retryable(&self) -> bool {
        matches!(self, Self::Offline(_) | Self::RateLimited(_) | Self::Server(_))
    }
}

pub struct Endpoint<'a> {
    pub http: &'a reqwest::Client,
    pub base: &'a str,
    pub key: &'a str,
}

fn parse_endpoint(base: &str, path: &str) -> Result<reqwest::Url, String> {
    let bad = "Enter an HTTPS API base URL without credentials, parameters or fragments. HTTP is available on localhost.";
    let mut url = reqwest::Url::parse(base).map_err(|_| bad)?;
    if !matches!(url.scheme(), "http" | "https") ||
        !url.has_host() || !url.username().is_empty() || url.password().is_some() ||
        url.query().is_some() || url.fragment().is_some() || base.chars().any(|c| c.is_control() || c == '\\') {
        return Err(bad.into());
    }
    url.path_segments_mut().map_err(|_| bad)?.pop_if_empty().extend(path.split('/'));
    Ok(url)
}

/// Applied only to new connections. Stored addresses are immutable.
pub(crate) fn endpoint_url(base: &str, path: &str) -> Result<reqwest::Url, String> {
    let url = parse_endpoint(base, path)?;
    let local = matches!(url.host_str(), Some("localhost" | "[::1]")) ||
        url.host_str().and_then(|s| s.parse::<std::net::Ipv4Addr>().ok()).is_some_and(|ip| ip.is_loopback());
    if url.scheme() == "http" && !local { return Err("Use HTTPS for new API connections outside localhost.".into()); }
    Ok(url)
}

fn lan(ip: std::net::IpAddr) -> bool {
    match ip.to_canonical() {
        std::net::IpAddr::V4(ip) => ip.is_loopback() || ip.is_private() || ip.is_link_local()
            || (ip.octets()[0] == 100 && (64..128).contains(&ip.octets()[1])),
        std::net::IpAddr::V6(ip) => ip.is_loopback() || ip.is_unique_local() || ip.is_unicast_link_local(),
    }
}

/// Keep pre-upgrade LAN endpoints usable. Resolve once and pin the checked
/// addresses. An HTTP redirect or proxy must never re-route a saved key.
async fn stored_endpoint(http: &reqwest::Client, base: &str, path: &str) -> Result<(reqwest::Client, reqwest::Url), String> {
    let url = parse_endpoint(base, path)?;
    if url.scheme() == "https" { return Ok((http.clone(), url)); }
    let bad = "Plain HTTP is limited to loopback and previously saved local-network addresses.";
    let host = url.host_str().ok_or(bad)?.trim_matches(['[',']']);
    let lookup = tokio::net::lookup_host((host, url.port_or_known_default().ok_or(bad)?));
    let addresses: Vec<_> = tokio::time::timeout(Duration::from_secs(10), lookup).await.map_err(|_| bad)?
        .map_err(|_| "Could not resolve the local model server.")?.collect();
    if addresses.is_empty() || addresses.iter().any(|a| !lan(a.ip())) { return Err(bad.into()); }
    let client = reqwest::Client::builder().no_proxy().redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(15)).resolve_to_addrs(host, &addresses).build().map_err(|_| bad)?;
    Ok((client, url))
}

pub(crate) async fn discover(
    http: &reqwest::Client, p: &Provider, settings: &Settings, key: Option<&str>,
) -> Result<Discovery, String> {
    // Some compatible servers (including NEAR) publish their catalog without a key.
    let (http, url) = stored_endpoint(http, &p.base, "models").await?;
    let mut req = http.get(url).timeout(Duration::from_secs(20));
    if let Some(key) = key.filter(|s| !s.is_empty()) { req = req.bearer_auth(key); }
    let res = req.send().await.map_err(|_| "Could not reach this connection. Check the API address and try again.")?;
    match res.status().as_u16() {
        200 => {}
        401 | 403 => return Err(ApiError::Auth.to_string()),
        404 | 405 => return Err("This connection has no models endpoint. Enter the exact model ID manually.".into()),
        code => return Err(format!("The models endpoint returned HTTP {code}. You can still add a model by ID.")),
    }
    let mut body = Vec::new();
    let mut stream = res.bytes_stream();
    while let Some(b) = stream.next().await {
        let b = b.map_err(|_| "The model list was interrupted.")?;
        if body.len() + b.len() > 16 * 1024 * 1024 { return Err("The provider's model list exceeds 16 MB.".into()); }
        body.extend_from_slice(&b);
    }
    let value: Value = serde_json::from_slice(&body).map_err(|_| "Expected a JSON model list. Check the API base URL.")?;
    let entries = value["data"].as_array().or(value.as_array()).or(value["models"].as_array())
        .ok_or("Unknown model list format. You can still add a model by ID.")?;
    let models = crate::catalog::models(settings, p, entries);
    Ok(Discovery { models, status: "Model list retrieved".into(), limits: vec![] })
}

/// Stream one completion, retrying rate limits, server errors and dropped connections.
pub async fn complete(
    ep: &Endpoint<'_>, body: &Value, cancel: &CancellationToken, on: &mut (dyn FnMut(Delta) + Send),
) -> Result<Reply, ApiError> {
    let mut attempt = 1;
    loop {
        let mut streamed = false;
        let result = {
            let mut tap = |d: Delta| { streamed = true; on(d) };
            tokio::select! {
                _ = cancel.cancelled() => return Err(ApiError::Stopped),
                r = once(ep, body, &mut tap) => r,
            }
        };
        let err = match result { Ok(r) => return Ok(r), Err(e) => e };
        if streamed { on(Delta::Reset); }
        if !err.retryable() || attempt >= ATTEMPTS { return Err(err); }
        let wait = match err {
            ApiError::RateLimited(Some(s)) => Duration::from_secs(s.clamp(1, 60)),
            _ => Duration::from_millis(500 * 2u64.pow(attempt)),
        };
        attempt += 1;
        on(Delta::Retrying { attempt, wait, why: &err.to_string() });
        tokio::select! {
            _ = cancel.cancelled() => return Err(ApiError::Stopped),
            _ = tokio::time::sleep(wait) => {}
        }
    }
}

async fn once(ep: &Endpoint<'_>, body: &Value, on: &mut (dyn FnMut(Delta) + Send)) -> Result<Reply, ApiError> {
    let mut body = body.clone();
    body["stream"] = json!(true);
    body["stream_options"] = json!({ "include_usage": true });
    let (http, url) = stored_endpoint(ep.http, ep.base, "chat/completions").await.map_err(ApiError::Rejected)?;
    let send = http.post(url).bearer_auth(ep.key).json(&body).send();
    let res = tokio::time::timeout(IDLE, send).await
        .map_err(|_| ApiError::Offline("timed out".into()))?
        .map_err(|e| ApiError::Offline(e.without_url().to_string()))?;
    let status = res.status().as_u16();
    if status != 200 {
        let after = res.headers().get("retry-after").and_then(|v| v.to_str().ok()?.parse().ok());
        let text = res.text().await.unwrap_or_default();
        let msg = serde_json::from_str::<Value>(&text).ok()
            .and_then(|v| v["error"]["message"].as_str().or(v["message"].as_str()).map(String::from))
            .unwrap_or(text);
        let msg = redact(&msg, ep.key);
        return Err(match status {
            401 | 403 => ApiError::Auth,
            429 => ApiError::RateLimited(after),
            408 | 500.. => ApiError::Server(if msg.is_empty() { format!("HTTP {status}") } else { msg }),
            _ => ApiError::Rejected(msg),
        });
    }
    let mut stream = res.bytes_stream();
    let (mut buf, mut acc, mut done) = (Vec::new(), Acc::default(), false);
    let mut is_json = None;
    let clean = |err| match err {
        ApiError::Server(m) => ApiError::Server(redact(&m, ep.key)),
        other => other,
    };
    while let Some(part) = tokio::time::timeout(IDLE, stream.next()).await
        .map_err(|_| ApiError::Offline("stream stalled".into()))?
    {
        let part = part.map_err(|e| ApiError::Offline(e.without_url().to_string()))?;
        // A provider can return a complete JSON message despite stream:true.
        // Look at the bytes as some proxies also mislabel the content type.
        if is_json.is_none() {
            is_json = part.iter().find(|b| !b.is_ascii_whitespace()).map(|b| *b == b'{');
            if is_json.is_none() { continue; }
        }
        let checked = buf.len();
        buf.extend_from_slice(&part);
        if buf.len() > 48_000_000 {
            return Err(ApiError::Rejected("A single response event was too large.".into()));
        }
        if is_json == Some(true) { continue; }
        // Never rescan an incomplete (possibly multi-megabyte) image event.
        let mut start = 0;
        for (i, _) in part.iter().enumerate().filter(|(_, b)| **b == b'\n') {
            let end = checked + i;
            let line = String::from_utf8_lossy(&buf[start..end]);
            done |= acc.line(line.trim(), on).map_err(clean)?;
            start = end + 1;
        }
        if start > 0 { buf.drain(..start); }
        if done { break; }
    }
    if is_json == Some(true) {
        let v = serde_json::from_slice::<Value>(&buf)
            .map_err(|_| ApiError::Rejected("The provider returned an invalid JSON response.".into()))?;
        acc.frame(&v, on).map_err(clean)?;
        let choice = &v["choices"][0];
        if !choice["message"].is_object() && !choice["delta"].is_object() {
            return Err(ApiError::Rejected("The provider returned no chat message.".into()));
        }
        done = true;
    } else if !done && !buf.is_empty() {
        done = acc.line(String::from_utf8_lossy(&buf).trim(), on).map_err(clean)?;
    }
    if !done && acc.reply.finish.is_empty() {
        return Err(ApiError::Offline("connection dropped".into()));
    }
    Ok(acc.finish())
}

fn redact(text: &str, key: &str) -> String {
    let text = if key.is_empty() { text.to_owned() } else { text.replace(key, "[redacted]") };
    text.chars().take(400).collect()
}

#[derive(Default)]
struct Acc { reply: Reply }

impl Acc {
    /// Returns true on the end marker.
    fn line(&mut self, line: &str, on: &mut (dyn FnMut(Delta) + Send)) -> Result<bool, ApiError> {
        let Some(data) = line.strip_prefix("data:").map(str::trim) else { return Ok(false) };
        if data == "[DONE]" { return Ok(true); }
        let Ok(v) = serde_json::from_str::<Value>(data) else { return Ok(false) };
        self.frame(&v, on)?;
        Ok(false)
    }

    fn frame(&mut self, v: &Value, on: &mut (dyn FnMut(Delta) + Send)) -> Result<(), ApiError> {
        if let Some(m) = v["error"]["message"].as_str() { return Err(ApiError::Server(m.into())); }
        let r = &mut self.reply;
        if let Some(u) = v["usage"].as_object() {
            let n = |x: Option<&Value>| x.and_then(Value::as_u64).unwrap_or(0);
            r.usage_reported = u.get("prompt_tokens").is_some_and(Value::is_u64) && u.get("completion_tokens").is_some_and(Value::is_u64);
            let cached = u.get("prompt_tokens_details").and_then(|d| d.get("cached_tokens"))
                .or(u.get("prompt_cache_hit_tokens")).and_then(Value::as_u64);
            r.cache_reported = cached.is_some();
            r.usage = Usage {
                prompt: n(u.get("prompt_tokens")),
                cached: cached.unwrap_or_default().min(n(u.get("prompt_tokens"))),
                completion: n(u.get("completion_tokens")),
            };
        }
        let choice = &v["choices"][0];
        if let Some(f) = choice["finish_reason"].as_str() { r.finish = f.into(); }
        let d = if choice["delta"].is_object() { &choice["delta"] } else { &choice["message"] };
        // Providers use either name for the same field.
        if let Some(t) = d["reasoning_content"].as_str().or(d["reasoning"].as_str()).filter(|t| !t.is_empty()) {
            r.reasoning += t;
            on(Delta::Reasoning(t));
        }
        if let Some(t) = d["content"].as_str().filter(|t| !t.is_empty()) {
            r.content += t;
            on(Delta::Content(t));
        }
        // Compatible providers use either a separate images array or typed
        // content blocks. Remote image URLs stay links and are never fetched.
        for part in d["images"].as_array().into_iter().chain(d["content"].as_array()).flatten() {
            if let Some(t) = part["text"].as_str() && matches!(part["type"].as_str(), Some("text" | "output_text")) {
                r.content += t;
                on(Delta::Content(t));
            }
            let url = part["image_url"]["url"].as_str().or(part["image_url"].as_str()).or(part["url"].as_str());
            if let Some(data) = url.filter(|s| s.starts_with("data:image/")).or(part["b64_json"].as_str()) {
                crate::images::collect(&mut r.images, data).map_err(ApiError::Rejected)?;
            } else if let Some(link) = url.filter(|s| s.starts_with("https://") && !s.contains(['(', ')', '\n','\r', ' '])) {
                let link = format!("\n\n[Open image]({link})");
                r.content += &link;
                on(Delta::Content(&link));
            }
        }
        for (position, tc) in d["tool_calls"].as_array().into_iter().flatten().enumerate() {
            let fallback = if choice["message"].is_object() { position } else { r.calls.len().saturating_sub(1) };
            let i = tc["index"].as_u64().unwrap_or(fallback as u64).min(63) as usize;
            while r.calls.len() <= i { r.calls.push(Call::default()); }
            let c = &mut r.calls[i];
            if let Some(x) = tc["id"].as_str().filter(|x| !x.is_empty()) { c.id = x.into(); }
            if let Some(x) = tc["function"]["name"].as_str() { c.name += x; }
            match &tc["function"]["arguments"] {
                Value::String(x) => c.args += x,
                x @ Value::Object(_) => c.args = x.to_string(),
                _ => {}
            }
        }
        Ok(())
    }
    fn finish(mut self) -> Reply {
        self.reply.calls.retain(|c| !c.name.is_empty() || !c.args.is_empty());
        for (i, c) in self.reply.calls.iter_mut().enumerate() {
            if c.id.is_empty() { c.id = format!("call_{i}"); }
        }
        self.reply
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, atomic::{AtomicUsize, Ordering}};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[tokio::test]
    async fn stored_lan_endpoints_keep_their_key_but_new_plain_http_is_local_only() {
        let http = reqwest::Client::new();
        for base in ["http://192.168.1.23:8080/v1", "http://[fd00::17]:8080/v1"] {
            assert!(endpoint_url(base, "models").is_err());
            let (client,url) = stored_endpoint(&http,base,"chat/completions").await.unwrap();
            let request = client.post(url).bearer_auth("example").build().unwrap();
            assert_eq!(request.url().as_str(),format!("{base}/chat/completions"));
            assert_eq!(request.headers()["authorization"],"Bearer example");
        }
        assert!(stored_endpoint(&http,"http://203.0.113.1/v1","models").await.is_err());
    }

    #[test]
    fn image_answers_are_kept_out_of_markdown_and_remote_urls_are_only_links() {
        let mut acc = Acc::default();
        let local = "data:image/png;base64,AAECAw==";
        let event = json!({"choices":[{"delta":{"content":[{"type":"text","text":"Here it is."},{"type":"image_url","image_url":{"url":local}}],
            "images":[{"image_url":{"url":local}},{"image_url":{"url":"https://example.invalid/art.jpg"}}]}}]});
        acc.line(&format!("data: {event}"),&mut |_|{}).unwrap();
        let answer = acc.finish();
        assert_eq!(answer.images, [vec![0,1,2,3]]);
        assert!(answer.content.contains("[Open image](https://example.invalid/art.jpg)"));
        assert!(answer.content.contains("Here it is."));
        assert!(!answer.content.contains("base64"));
    }

    #[test]
    fn no_accounting_is_different_from_an_explicit_zero() {
        let mut acc = Acc::default();
        let mut parse = |s: &str| {
            acc.line(s, &mut |_| {}).unwrap();
            (acc.reply.usage_reported, acc.reply.cache_reported, acc.reply.usage.cached)
        };
        assert_eq!(parse(r#"data: {"usage":null}"#), (false, false, 0));
        assert_eq!(parse(r#"data: {"usage":{"prompt_tokens":42}}"#), (false, false, 0));
        assert_eq!(parse(r#"data: {"usage":{"prompt_tokens":42,"completion_tokens":0}}"#), (true, false, 0));
        assert_eq!(parse(r#"data: {"usage":{"prompt_tokens":42,"completion_tokens":1,"prompt_cache_hit_tokens":0}}"#), (true, true, 0));
        assert_eq!(parse(r#"data: {"usage":{"prompt_tokens":42,"completion_tokens":1,"prompt_tokens_details":{"cached_tokens":27}}}"#), (true, true, 27));
    }

    /// Serves one canned raw HTTP response per connection.
    async fn server(responses: Vec<String>) -> (String, Arc<AtomicUsize>) {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let (url, hits) = (format!("http://{}", l.local_addr().unwrap()), Arc::new(AtomicUsize::new(0)));
        let h = hits.clone();
        tokio::spawn(async move {
            for r in responses {
                let (mut s, _) = l.accept().await.unwrap();
                h.fetch_add(1, Ordering::SeqCst);
                let mut b = [0u8; 8192];
                let _ = s.read(&mut b).await;
                s.write_all(r.as_bytes()).await.unwrap();
                let _ = s.shutdown().await;
            }
        });
        (url, hits)
    }
    fn sse(lines: &[&str]) -> String {
        let b: String = lines.iter().map(|l| format!("data: {l}\n\n")).collect();
        format!("HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\n\r\n{b}")
    }
    async fn go(url: &str) -> (Result<Reply, ApiError>, usize) {
        let http = reqwest::Client::new();
        let mut resets = 0;
        let r = complete(&Endpoint { http: &http, base: url, key: "k" }, &json!({"messages":[]}), &CancellationToken::new(),
            &mut |d| if matches!(d, Delta::Reset) { resets += 1 }).await;
        (r, resets)
    }
    const TEXT: &str = r#"{"choices":[{"delta":{"content":"hi"}}]}"#;
    const STOP: &str = r#"{"choices":[{"delta":{},"finish_reason":"stop"}]}"#;

    #[tokio::test]
    async fn nonstreaming_provider_returns_image_and_usage_once() {
        let payload = json!({"choices":[{"message":{
            "content":[{"type":"output_text","text":"Here"},{"type":"image","b64_json":"AAECAw=="}],
            "tool_calls":[{"id":"a","function":{"name":"first"}},{"id":"b","function":{"name":"second"}}]
        }}],"usage":{"prompt_tokens":8,"completion_tokens":12}});
        let (url, hits) = server(vec![format!("HTTP/1.1 200 OK\r\ncontent-type: application/json\r\nconnection: close\r\n\r\n  \n{}", serde_json::to_string_pretty(&payload).unwrap())]).await;
        let reply = go(&url).await.0.unwrap();
        assert_eq!(hits.load(Ordering::SeqCst), 1);
        assert!(reply.usage_reported);
        assert_eq!(reply.content, "Here");
        assert_eq!(reply.calls[1].name, "second");
        assert_eq!(reply.images, vec![vec![0u8,1,2,3]]);
    }
    #[tokio::test]
    async fn accepts_large_events_and_final_unterminated_line() {
        let payload = json!({"choices":[{"delta":{"images":[{"b64_json":"AQID".repeat(90_000)}]}}]});
        let response = sse(&[TEXT, &payload.to_string(), "[DONE]"]);
        let (url, hits) = server(vec![response.trim_end().into()]).await;
        let reply = go(&url).await.0.unwrap();
        assert_eq!(reply.images[0].len(), 270_000);
        assert_eq!(reply.content, "hi");
        assert_eq!(hits.load(Ordering::SeqCst), 1);
    }
    #[tokio::test]
    async fn retries_rate_limit_then_succeeds() {
        let limited = "HTTP/1.1 429 Too Many\r\nretry-after: 1\r\ncontent-length: 0\r\nconnection: close\r\n\r\n".to_string();
        let (url, hits) = server(vec![limited, sse(&[TEXT, STOP, "[DONE]"])]).await;
        assert_eq!(go(&url).await.0.unwrap().content, "hi");
        assert_eq!(hits.load(Ordering::SeqCst), 2);
    }
    #[tokio::test]
    async fn dropped_stream_is_restarted_without_duplicating_text() {
        let (url, _) = server(vec![sse(&[TEXT]), sse(&[TEXT, STOP, "[DONE]"])]).await;
        let (r, resets) = go(&url).await;
        assert_eq!((r.unwrap().content.as_str(), resets), ("hi", 1));
    }
    #[tokio::test]
    async fn bad_key_is_not_retried() {
        let (url, hits) = server(vec!["HTTP/1.1 401 No\r\ncontent-length: 0\r\nconnection: close\r\n\r\n".into()]).await;
        assert_eq!(go(&url).await.0.unwrap_err(), ApiError::Auth);
        assert_eq!(hits.load(Ordering::SeqCst), 1);
    }
    #[tokio::test]
    async fn joins_split_tool_calls() {
        let (url, _) = server(vec![sse(&[
            r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"id":"a","function":{"name":"read_file","arguments":"{\"pa"}}]}}]}"#,
            r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"th\":\"x\"}"}},{"index":1,"function":{"name":"list_files","arguments":"{}"}}]}}]}"#,
            r#"{"choices":[{"delta":{},"finish_reason":"tool_calls"}]}"#, "[DONE]"])]).await;
        let c = go(&url).await.0.unwrap().calls;
        assert_eq!(c[0], Call { id: "a".into(), name: "read_file".into(), args: r#"{"path":"x"}"#.into() });
        assert_eq!(c[1].id, "call_1");
    }
}
