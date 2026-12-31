use super::{Client, IO_ERROR, MAX_OUTPUT, UNSAFE_RESULT, args, failure, protocol};
use crate::api::{Reply, Usage};
use crate::exec::spawn_in_job;
use crate::model::{Limit, Model};
use base64::Engine as _;
use serde_json::{Value, json};
use std::ffi::OsString;
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{ChildStdin, ChildStdout};

mod generated;
pub(super) use generated::generate;

const LOGIN: &str = "Run codex login in a terminal and sign in with ChatGPT. API key sign-in cannot be used for this connection.";
const CATALOG: &str = "Codex could not list models. Update the CLI or add the exact model ID in Settings.";

pub(super) async fn authenticate(client: &Client) -> Result<(), String> {
    let output = client.run(&args(&["login", "status"]), &[]).await?;
    if output.status.success() && [output.stdout, output.stderr].iter().any(|b| {
        String::from_utf8_lossy(b).lines().any(|line| line.trim().starts_with("Logged in using ChatGPT"))
    }) { Ok(()) } else { Err(LOGIN.into()) }
}

struct Rpc {
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    id: u64,
}

impl Rpc {
    async fn read(&mut self) -> Result<Value, String> {
        let mut line = Vec::new();
        let n = (&mut self.stdout).take(MAX_OUTPUT + 1).read_until(b'\n', &mut line).await.map_err(|_| IO_ERROR)?;
        if n == 0 || n as u64 > MAX_OUTPUT { return Err(IO_ERROR.into()); }
        let message = serde_json::from_slice::<Value>(&line).map_err(|_| IO_ERROR)?;
        // No confirmations or delegated functions may be answered by this client.
        if message.get("id").is_some() && message.get("method").is_some() { return Err(UNSAFE_RESULT.into()); }
        Ok(message)
    }

    async fn send(&mut self, message: Value) -> Result<(), String> {
        let line = format!("{message}\n");
        self.stdin.write_all(line.as_bytes()).await.map_err(|_| IO_ERROR)?;
        self.stdin.flush().await.map_err(|_| IO_ERROR.into())
    }

    async fn request(&mut self, method: &str, params: Value) -> Result<Value, String> {
        self.id += 1;
        self.send(json!({"id":self.id,"method":method,"params":params})).await?;
        loop {
            let mut response = self.read().await?;
            if response["id"] != self.id || response.get("method").is_some() { continue; }
            if response.get("error").is_some() { return Err(CATALOG.into()); }
            return Ok(response["result"].take());
        }
    }
}

async fn connect(client: &Client, image: bool) -> Result<(Rpc, super::CliJob, tokio::process::Child), String> {
    let mut flags = args(&["app-server", "--listen", "stdio://", "-c", "model_provider=\"openai\""]);
    if image {
        flags.extend(args(&["-c", "forced_login_method=\"chatgpt\"", "-c", "web_search=\"disabled\"",
            "-c", "project_doc_max_bytes=0", "--enable", "image_generation"]));
        disable_tools(&mut flags);
    }
    let (mut rpc, job, child) = rpc_start(client.command(&flags), image).await?;
    let account = rpc.request("account/read", json!({"refreshToken":false})).await?;
    if account["account"]["type"] != "chatgpt" { return Err(LOGIN.into()); }
    Ok((rpc, job, child))
}

async fn rpc_start(mut cmd: tokio::process::Command, image: bool) -> Result<(Rpc, super::CliJob, tokio::process::Child), String> {
    cmd.stderr(Stdio::null());
    let (mut child, job) = spawn_in_job(&mut cmd).map_err(|_| IO_ERROR)?;
    let job = super::CliJob(job);
    let mut rpc = Rpc {
        stdin: child.stdin.take().ok_or(IO_ERROR)?,
        stdout: BufReader::new(child.stdout.take().ok_or(IO_ERROR)?), id: 0,
    };
    let mut initialize = json!({"clientInfo":{"name":"alloy","title":"Alloy","version":env!("CARGO_PKG_VERSION")}});
    if image { initialize["capabilities"] = json!({"experimentalApi":true}); }
    rpc.request("initialize", initialize).await?;
    rpc.send(json!({"method":"initialized"})).await?;
    Ok((rpc, job, child))
}

/// Read-only account metadata. This never starts a thread.
pub(super) async fn metadata(client: &Client, list_models: bool) -> Result<(Vec<Value>, Vec<Limit>), String> {
    let (mut rpc, _job, _child) = connect(client, false).await?;
    let mut entries = vec![];
    if list_models {
        let mut cursor = Value::Null;
        for _ in 0..100 {
            let page = rpc.request("model/list", json!({"cursor":cursor,"limit":100,"includeHidden":false})).await?;
            entries.extend(page["data"].as_array().ok_or(CATALOG)?.iter().cloned());
            cursor = page["nextCursor"].clone();
            if cursor.as_str().is_none_or(str::is_empty) { break; }
        }
    }
    let limits = match tokio::time::timeout(std::time::Duration::from_secs(8),
        rpc.request("account/rateLimits/read", json!({}))).await {
        Ok(Ok(v)) => limits(&v["rateLimits"]),
        _ => vec![],
    };
    Ok((entries, limits))
}

fn limits(v: &Value) -> Vec<Limit> {
    ["primary","secondary"].into_iter().filter_map(|field| {
        let bucket = &v[field];
        let used = bucket["usedPercent"].as_f64().filter(|n| (0.0..=100.0).contains(n))?;
        let resets_at = bucket["resetsAt"].as_u64().and_then(|seconds| seconds.checked_mul(1000));
        if resets_at.is_some_and(|t| t <= crate::store::now()) { return None; }
        let label = match bucket["windowDurationMins"].as_u64() {
            Some(10080) => "Weekly".to_owned(),
            Some(n) if n > 0 && n % 1440 == 0 => format!("{}d", n / 1440),
            Some(n) if n > 0 && n % 60 == 0 => format!("{}h", n / 60),
            Some(n) if n > 0 => format!("{n}m"),
            _ if field == "primary" => "Primary".into(),
            _ => "Secondary".into(),
        };
        Some(Limit { label, remaining_percent: 100. - used, resets_at, measured_at: None })
    }).collect()
}

fn disable_tools(flags: &mut Vec<OsString>) {
    for feature in ["shell_tool","unified_exec","hooks","apps","plugins","browser_use","computer_use",
        "view_image","multi_agent","multi_agent_v2","skill_mcp_dependency_install","memories","goals"] {
        flags.extend(args(&["--disable", feature]));
    }
}

pub(super) fn turn_args(client: &Client, model: &Model, effort: &str, images: Vec<protocol::Image>) -> Result<Vec<OsString>, String> {
    let mut flags = args(&[
        "exec", "--ignore-user-config", "--ephemeral", "--sandbox", "read-only", "--skip-git-repo-check",
        "--color", "never", "--json", "--model", model.remote(), "-c", "model_provider=\"openai\"",
        "-c", "forced_login_method=\"chatgpt\"", "-c", "approval_policy=\"never\"", "-c", "web_search=\"disabled\"",
        "-c", "project_doc_max_bytes=0",
    ]);
    disable_tools(&mut flags);
    flags.extend(args(&["--disable", "image_generation"]));
    if !effort.is_empty() {
        let value = match effort { "off" => "none", "on" => "medium", e => e };
        flags.extend(args(&["-c", &format!("model_reasoning_effort=\"{value}\"")]));
    }
    let schema = client.work.path().join("schema.json");
    std::fs::write(&schema, protocol::schema()).map_err(|_| IO_ERROR)?;
    flags.push("--output-schema".into());
    flags.push(schema.into_os_string());
    for (i, image) in images.into_iter().enumerate() {
        let ext = image.mime.strip_prefix("image/").ok_or("Unsupported image format.")?;
        let path = client.work.path().join(format!("attachment-{i}.{ext}"));
        let data = base64::engine::general_purpose::STANDARD.decode(image.data).map_err(|_| "Invalid image data.")?;
        std::fs::write(&path, data).map_err(|_| "Could not prepare an image for Codex.")?;
        flags.push("--image".into());
        flags.push(path.into_os_string());
    }
    flags.push("-".into());
    Ok(flags)
}

pub(super) async fn turn(client: &Client, model: &Model, effort: &str, input: protocol::Input, tools: &[Value]) -> Result<Reply, String> {
    let flags = turn_args(client, model, effort, input.images)?;
    let output = client.run(&flags, input.text.as_bytes()).await?;
    if !output.status.success() {
        return Err(failure(client.kind, &[output.stderr,output.stdout].concat()));
    }
    parse(&output.stdout, tools)
}

pub(super) fn parse(output: &[u8], tools: &[Value]) -> Result<Reply, String> {
    let mut final_text = None;
    let mut usage = None;
    let mut quotas = vec![];
    let mut finished = false;
    for line in output.split(|b| *b == b'\n') {
        let Ok(v) = serde_json::from_slice::<Value>(line) else { continue };
        match v["type"].as_str() {
            Some("item.completed" | "item.started") => match v["item"]["type"].as_str() {
                Some("agent_message") if v["type"] == "item.completed" => {
                    final_text = v["item"]["text"].as_str().map(str::to_owned);
                }
                // Codex can emit informational warnings (for example about
                // model metadata) as error items before a successful turn.
                Some("agent_message" | "reasoning" | "todo_list" | "error") => {}
                _ => return Err(UNSAFE_RESULT.into()),
            },
            Some("turn.completed") => {
                let u = &v["usage"];
                if let (Some(prompt), Some(completion)) = (u["input_tokens"].as_u64(), u["output_tokens"].as_u64()) {
                    usage = Some(Usage { prompt, cached: u["cached_input_tokens"].as_u64().unwrap_or(0).min(prompt), completion });
                }
                finished = true;
            }
            Some("account/rateLimits/updated") => quotas = limits(&v["params"]["rateLimits"]),
            Some("turn.failed") => return Err(failure(crate::model::ProviderKind::Codex, output)),
            _ => {}
        }
    }
    if !finished { return Err(IO_ERROR.into()); }
    let envelope = final_text.as_deref().and_then(|text| serde_json::from_str(text).ok()).unwrap_or_default();
    let mut reply = protocol::response(envelope, tools)?;
    reply.usage_reported = usage.is_some();
    reply.usage = usage.unwrap_or_default();
    reply.limits = quotas;
    Ok(reply)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn refuses_native_tool_events() {
        let line = br#"{"type":"item.completed","item":{"type":"command_execution","command":"example"}}"#;
        assert_eq!(parse(line, &[]).unwrap_err(), UNSAFE_RESULT);
    }

    #[test]
    fn only_valid_current_windows_survive() {
        let v = json!({"primary":{"usedPercent":35,"resetsAt":4070908800u64,"windowDurationMins":300},
            "secondary":{"usedPercent":12,"resetsAt":42,"windowDurationMins":10080}});
        assert_eq!(limits(&v), vec![Limit { label:"5h".into(),remaining_percent:65.,resets_at:Some(4070908800000), measured_at:None }]);
        assert!(limits(&json!({"primary":{"usedPercent":-1},"secondary":{"usedPercent":101}})).is_empty());
    }
}
