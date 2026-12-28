//! OpenAI-compatible streaming chat client with retries.
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::time::Duration;
use tokio_util::sync::CancellationToken;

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
    pub reasoning: String,
    pub calls: Vec<Call>,
    pub finish: String,
    pub usage: Usage,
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
    let url = format!("{}/chat/completions", ep.base.trim_end_matches('/'));
    let send = ep.http.post(url).bearer_auth(ep.key).json(&body).send();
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
        let msg: String = msg.chars().take(400).collect();
        return Err(match status {
            401 | 403 => ApiError::Auth,
            429 => ApiError::RateLimited(after),
            408 | 500.. => ApiError::Server(if msg.is_empty() { format!("HTTP {status}") } else { msg }),
            _ => ApiError::Rejected(msg),
        });
    }
    let mut stream = res.bytes_stream();
    let (mut buf, mut acc, mut done) = (Vec::new(), Acc::default(), false);
    while let Some(part) = tokio::time::timeout(IDLE, stream.next()).await
        .map_err(|_| ApiError::Offline("stream stalled".into()))?
    {
        buf.extend_from_slice(&part.map_err(|e| ApiError::Offline(e.without_url().to_string()))?);
        let mut start = 0;
        while let Some(n) = buf[start..].iter().position(|b| *b == b'\n') {
            let line = String::from_utf8_lossy(&buf[start..start + n]).into_owned();
            start += n + 1;
            done |= acc.line(line.trim(), on)?;
        }
        buf.drain(..start);
    }
    if !done && acc.reply.finish.is_empty() {
        return Err(ApiError::Offline("connection dropped".into()));
    }
    Ok(acc.finish())
}

#[derive(Default)]
struct Acc { reply: Reply }

impl Acc {
    /// Returns true on the end marker.
    fn line(&mut self, line: &str, on: &mut (dyn FnMut(Delta) + Send)) -> Result<bool, ApiError> {
        let Some(data) = line.strip_prefix("data:").map(str::trim) else { return Ok(false) };
        if data == "[DONE]" { return Ok(true); }
        let Ok(v) = serde_json::from_str::<Value>(data) else { return Ok(false) };
        if let Some(m) = v["error"]["message"].as_str() { return Err(ApiError::Server(m.into())); }
        let r = &mut self.reply;
        if let Some(u) = v["usage"].as_object() {
            let n = |x: Option<&Value>| x.and_then(Value::as_u64).unwrap_or(0);
            r.usage = Usage {
                prompt: n(u.get("prompt_tokens")),
                cached: n(u.get("prompt_tokens_details").and_then(|d| d.get("cached_tokens"))),
                completion: n(u.get("completion_tokens")),
            };
        }
        let choice = &v["choices"][0];
        if let Some(f) = choice["finish_reason"].as_str() { r.finish = f.into(); }
        let d = &choice["delta"];
        // Providers use either name for the same field.
        if let Some(t) = d["reasoning_content"].as_str().or(d["reasoning"].as_str()).filter(|t| !t.is_empty()) {
            r.reasoning += t;
            on(Delta::Reasoning(t));
        }
        if let Some(t) = d["content"].as_str().filter(|t| !t.is_empty()) {
            r.content += t;
            on(Delta::Content(t));
        }
        for tc in d["tool_calls"].as_array().into_iter().flatten() {
            let i = tc["index"].as_u64().unwrap_or(r.calls.len().saturating_sub(1) as u64).min(63) as usize;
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
        Ok(false)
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
