//! Live check of both NEAR models. Costs a fraction of a cent.
//! cargo test -p harness-core --test api_live -- --ignored --nocapture
use base64::Engine;
use futures_util::{StreamExt, future::join_all};
use serde_json::{Value, json};
use std::{sync::Arc, time::{Duration, Instant}};
use tokio::sync::Semaphore;

const URL: &str = "https://cloud-api.near.ai/v1/chat/completions";
const MODELS: [&str; 2] = [
    "deepseek-ai/DeepSeek-V4.1-Flash-1214-abliterated",
    "deepseek-ai/DeepSeek-V4.1-Flash-1017-abliterated",
];

#[derive(Clone)]
struct Api { http: reqwest::Client, key: Arc<String>, model: &'static str, gate: Arc<Semaphore> }

#[derive(Default, Debug)]
struct Out {
    content: String, reasoning: String, calls: Vec<Value>, finish: String, usage: Value,
    chunks: usize, first_ms: u128, total_ms: u128, keys: Vec<String>, order_ok: bool,
}

impl Api {
    async fn send(&self, mut body: Value) -> Result<reqwest::Response, String> {
        body["model"] = json!(self.model);
        let r = self.http.post(URL).bearer_auth(self.key.as_str()).json(&body).send().await.map_err(|e| e.to_string())?;
        if r.status().is_success() { return Ok(r); }
        let status = r.status().as_u16();
        let text = r.text().await.unwrap_or_default();
        Err(format!("HTTP {status}: {}", text.chars().take(240).collect::<String>()))
    }
    async fn once(&self, body: Value) -> Result<Value, String> {
        let _p = self.gate.acquire().await.unwrap();
        self.send(body).await?.json().await.map_err(|e| e.to_string())
    }
    async fn stream(&self, mut body: Value) -> Result<Out, String> {
        let _p = self.gate.acquire().await.unwrap();
        body["stream"] = json!(true);
        body["stream_options"] = json!({"include_usage": true});
        let t = Instant::now();
        let mut s = self.send(body).await?.bytes_stream();
        let (mut buf, mut o) = (Vec::<u8>::new(), Out { order_ok: true, ..Default::default() });
        while let Some(part) = s.next().await {
            buf.extend_from_slice(&part.map_err(|e| e.to_string())?);
            while let Some(i) = buf.iter().position(|b| *b == b'\n') {
                let line: Vec<u8> = buf.drain(..=i).collect();
                let line = String::from_utf8_lossy(&line);
                let Some(d) = line.trim().strip_prefix("data:") else { continue };
                if d.trim() == "[DONE]" { continue; }
                let v: Value = serde_json::from_str(d.trim()).map_err(|e| format!("bad chunk {e}: {d}"))?;
                if o.chunks == 0 { o.first_ms = t.elapsed().as_millis(); }
                o.chunks += 1;
                if v["usage"].is_object() { o.usage = v["usage"].clone(); }
                let c = &v["choices"][0];
                if let Some(f) = c["finish_reason"].as_str() { o.finish = f.into(); }
                if let Some(m) = c["delta"].as_object() {
                    for (k, x) in m { if !x.is_null() && !o.keys.contains(k) { o.keys.push(k.clone()); } }
                }
                if let Some(x) = c["delta"]["reasoning_content"].as_str().or(c["delta"]["reasoning"].as_str()) {
                    if !x.is_empty() && !o.content.is_empty() { o.order_ok = false; }
                    o.reasoning += x;
                }
                if let Some(x) = c["delta"]["content"].as_str() { o.content += x; }
                for tc in c["delta"]["tool_calls"].as_array().into_iter().flatten() {
                    let i = tc["index"].as_u64().unwrap_or(0) as usize;
                    while o.calls.len() <= i { o.calls.push(json!({"id":"","type":"function","function":{"name":"","arguments":""}})); }
                    if let Some(x) = tc["id"].as_str() { o.calls[i]["id"] = json!(x); }
                    for k in ["name", "arguments"] {
                        if let Some(x) = tc["function"][k].as_str() {
                            let cur = o.calls[i]["function"][k].as_str().unwrap().to_string();
                            o.calls[i]["function"][k] = json!(cur + x);
                        }
                    }
                }
            }
        }
        o.total_ms = t.elapsed().as_millis();
        Ok(o)
    }
}

fn tools() -> Value {
    json!([
        {"type":"function","function":{"name":"list_files","description":"List files in the project","parameters":{"type":"object","properties":{},"required":[]}}},
        {"type":"function","function":{"name":"read_file","description":"Read one file","parameters":{"type":"object","properties":{"path":{"type":"string"}},"required":["path"]}}}
    ])
}

/// White image with the number 7291 drawn in black blocks.
fn png() -> String {
    let font = [
        ["11111","00001","00010","00100","01000","01000","01000"],
        ["01110","10001","00001","00110","01000","10000","11111"],
        ["01110","10001","10001","01111","00001","00001","01110"],
        ["00100","01100","00100","00100","00100","00100","01110"],
    ];
    let mut img = image::RgbImage::from_pixel(560, 200, image::Rgb([255; 3]));
    for (n, g) in font.iter().enumerate() {
        for (y, row) in g.iter().enumerate() {
            for (x, b) in row.bytes().enumerate() {
                if b == b'1' {
                    for py in 0..20 { for px in 0..20 {
                        img.put_pixel((30 + n * 130 + x * 20 + px) as u32, (30 + y * 20 + py) as u32, image::Rgb([0; 3]));
                    } }
                }
            }
        }
    }
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).unwrap();
    base64::engine::general_purpose::STANDARD.encode(out.into_inner())
}

async fn streaming(a: Api) -> (bool, String) {
    match a.stream(json!({"messages":[{"role":"user","content":"Is 391 prime? Answer in one sentence."}],"max_tokens":2000})).await {
        Ok(o) => (o.chunks > 3 && !o.content.is_empty() && o.usage.is_object(), format!(
            "chunks={} first={}ms total={}ms finish={} delta_keys={:?} reasoning_before_content={} reasoning_chars={} usage={}",
            o.chunks, o.first_ms, o.total_ms, o.finish, o.keys, o.order_ok, o.reasoning.len(), o.usage)),
        Err(e) => (false, e),
    }
}

async fn tool_loop(a: Api, send_back: bool) -> (bool, String) {
    let mut msgs = vec![
        json!({"role":"system","content":"You are a coding agent. Use tools to inspect files. Do not guess."}),
        json!({"role":"user","content":"Find the port number set in the config file. List the files first, then read the right one."}),
    ];
    let mut trail = vec![];
    for _ in 0..6 {
        let o = match a.stream(json!({"messages":msgs,"tools":tools(),"max_tokens":2000})).await { Ok(o) => o, Err(e) => return (false, format!("{trail:?} {e}")) };
        if o.calls.is_empty() {
            return (o.content.contains("48213") && trail.len() >= 2, format!("steps={trail:?} answer={:?} cached={}", o.content, o.usage["prompt_tokens_details"]["cached_tokens"]));
        }
        let mut m = json!({"role":"assistant","content":o.content,"tool_calls":o.calls});
        if send_back { m["reasoning_content"] = json!(o.reasoning); }
        msgs.push(m);
        for c in &o.calls {
            let name = c["function"]["name"].as_str().unwrap_or("");
            let args = c["function"]["arguments"].as_str().unwrap_or("");
            let valid = serde_json::from_str::<Value>(args).is_ok();
            trail.push(format!("{name}({args}) finish={} id_ok={} json_ok={valid}", o.finish, !c["id"].as_str().unwrap_or("").is_empty()));
            let res = if name == "list_files" { "README.md\nsrc/main.rs\nsettings.toml" } else if args.contains("settings.toml") { "[server]\nport = 48213" } else { "(nothing relevant)" };
            msgs.push(json!({"role":"tool","tool_call_id":c["id"],"content":res}));
        }
    }
    (false, format!("no final answer: {trail:?}"))
}

async fn image_input(a: Api) -> (bool, String) {
    let body = json!({"messages":[{"role":"user","content":[
        {"type":"text","text":"What number is shown in this image? Reply with only the number."},
        {"type":"image_url","image_url":{"url":format!("data:image/png;base64,{}", png())}}]}],"max_tokens":2000});
    match a.stream(body).await {
        Ok(o) => (o.content.contains("7291"), format!("answer={:?} prompt_tokens={}", o.content, o.usage["prompt_tokens"])),
        Err(e) => (false, e),
    }
}

/// Does the server put earlier reasoning_content into the prompt? Compare prompt token counts.
async fn reasoning_replay(a: Api) -> (bool, String) {
    let filler = "I should look at the settings file because it holds the port. ".repeat(20);
    let build = |in_tool_turn: bool, with: bool| {
        let mut m = if in_tool_turn {
            json!({"role":"assistant","content":"","tool_calls":[{"id":"call_1","type":"function","function":{"name":"list_files","arguments":"{}"}}]})
        } else { json!({"role":"assistant","content":"Hello."}) };
        if with { m["reasoning_content"] = json!(filler); }
        let next = if in_tool_turn { json!({"role":"tool","tool_call_id":"call_1","content":"settings.toml"}) } else { json!({"role":"user","content":"Say ok."}) };
        json!({"messages":[{"role":"user","content":"Hi, find the port."}, m, next],"tools":tools(),"max_tokens":16})
    };
    let r = join_all([(true, true), (true, false), (false, true), (false, false)].map(|(t, w)| a.once(build(t, w)))).await;
    let s: Vec<String> = r.iter().map(|x| match x { Ok(v) => v["usage"]["prompt_tokens"].to_string(), Err(e) => e.clone() }).collect();
    (r.iter().all(|x| x.is_ok()), format!("prompt_tokens tool turn with/without={}/{}; finished turn with/without={}/{}", s[0], s[1], s[2], s[3]))
}

async fn effort(a: Api) -> (bool, String) {
    let q = "A farmer has 17 sheep, buys 5 more than half of what he has rounded down, then loses a third of the total rounded up. How many remain?";
    let mut variants: Vec<(String, Value)> = vec![("(unset)".into(), json!({}))];
    for l in ["none", "minimal", "low", "medium", "high", "xhigh", "max", "bogus"] { variants.push((l.into(), json!({"reasoning_effort": l}))); }
    variants.push(("thinking:disabled".into(), json!({"thinking":{"type":"disabled"}})));
    variants.push(("template thinking=false".into(), json!({"chat_template_kwargs":{"thinking":false}})));
    let rows = join_all(variants.into_iter().map(|(n, extra)| { let a = a.clone(); async move {
        let mut b = json!({"messages":[{"role":"user","content":q}],"max_tokens":3000});
        for (k, v) in extra.as_object().unwrap() { b[k] = v.clone(); }
        match a.once(b).await {
            Ok(v) => format!("{n}: ok prompt={} reasoning={}", v["usage"]["prompt_tokens"], v["usage"]["completion_tokens_details"]["reasoning_tokens"]),
            Err(e) => format!("{n}: {e}"),
        }
    }})).await;
    (true, format!("\n      {}", rows.join("\n      ")))
}

async fn caching(a: Api) -> (bool, String) {
    let sys = "Rule: keep answers short and accurate, and never invent file contents. ".repeat(200);
    let mut got = vec![];
    for q in ["Say one.", "Say two.", "Say three."] {
        match a.once(json!({"messages":[{"role":"system","content":sys},{"role":"user","content":q}],"max_tokens":16})).await {
            Ok(v) => got.push(format!("{}/{}", v["usage"]["prompt_tokens_details"]["cached_tokens"], v["usage"]["prompt_tokens"])),
            Err(e) => return (false, e),
        }
    }
    (true, format!("cached/prompt per request: {got:?}"))
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "uses the live API"]
async fn both_models() {
    let key = Arc::new(harness_core::secrets::get("near-api-key").expect("no Harness/near-api-key in Credential Manager"));
    let http = reqwest::Client::builder().timeout(Duration::from_secs(60)).build().unwrap();
    let reports = join_all(MODELS.map(|model| {
        let a = Api { http: http.clone(), key: key.clone(), model, gate: Arc::new(Semaphore::new(8)) };
        async move {
            let (s, l1, l2, i, r, e, c) = tokio::join!(
                streaming(a.clone()), tool_loop(a.clone(), true), tool_loop(a.clone(), false),
                image_input(a.clone()), reasoning_replay(a.clone()), effort(a.clone()), caching(a.clone()));
            (model, [("streaming", s), ("tool loop, reasoning sent back", l1), ("tool loop, reasoning omitted", l2),
                ("image input", i), ("reasoning replay", r), ("reasoning effort", e), ("caching", c)])
        }
    })).await;
    let mut failed = vec![];
    for (model, rows) in reports {
        println!("\n== {model}");
        for (name, (ok, detail)) in rows {
            println!("  [{}] {name}: {detail}", if ok { "PASS" } else { "FAIL" });
            if !ok { failed.push(format!("{model}: {name}")); }
        }
    }
    assert!(failed.is_empty(), "failed: {failed:#?}");
}
