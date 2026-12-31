use super::{Client, IO_ERROR, UNSAFE_RESULT, args, failure, protocol};
use crate::api::{Reply, Usage};
use crate::model::{Limit, Model};
use serde_json::{Value, json};
use std::ffi::OsString;

const LOGIN: &str = "Run claude auth login in a terminal and sign in with a Claude subscription. API keys and third-party gateways cannot be used for this connection.";

pub(super) async fn authenticate(client: &Client) -> Result<(), String> {
    let output = client.run(&args(&["--restricted","--safe-mode","auth","status","--json"]), &[]).await?;
    let status: Value = serde_json::from_slice(&output.stdout).unwrap_or_default();
    if output.status.success() && status["loggedIn"] == true && status["authMethod"] == "claude.ai"
        && status["apiProvider"] == "firstParty"
        && status["apiKeySource"].as_str().is_none_or(|s| s == "none") {
        Ok(())
    } else { Err(LOGIN.into()) }
}

pub(super) fn flags() -> Vec<OsString> {
    args(&["--print", "--restricted", "--safe-mode", "--strict-mcp-config", "--tools", "",
        "--permission-mode", "dontAsk", "--disable-slash-commands", "--no-session-persistence",
        "--input-format", "stream-json", "--output-format", "stream-json", "--verbose"])
}

/// Send the SDK initialization message alone. No user prompt or model call.
pub(super) async fn models(client: &Client) -> Result<Vec<Value>, String> {
    let input = json!({"type":"control_request","request_id":"catalog","request":{"subtype":"initialize"}});
    let output = client.run(&flags(), format!("{input}\n").as_bytes()).await?;
    if !output.status.success() { return Err(failure(client.kind, &output.stderr)); }
    for line in output.stdout.split(|b| *b == b'\n') {
        let Ok(v) = serde_json::from_slice::<Value>(line) else { continue };
        if v["type"] == "control_response" && v["response"]["request_id"] == "catalog"
            && let Some(entries) = v["response"]["response"]["models"].as_array() {
            return Ok(entries.clone());
        }
    }
    Err("Claude Code did not report a model list. Update it or enter an exact model ID.".into())
}

pub(super) fn turn_input(model: &Model, effort: &str, input: protocol::Input) -> (Vec<OsString>, String) {
    let mut flags = flags();
    flags.extend(args(&["--model",model.remote(),"--json-schema",&protocol::schema()]));
    if matches!(effort, "on" | "off") {
        flags.extend(args(&["--settings", &json!({"alwaysThinkingEnabled":effort == "on"}).to_string()]));
    } else if !effort.is_empty() {
        flags.extend(args(&["--effort",effort]));
    }
    let mut content = vec![json!({"type":"text","text":input.text})];
    content.extend(input.images.into_iter().map(|image| json!({
        "type":"image","source":{"type":"base64","media_type":image.mime,"data":image.data}
    })));
    let user = json!({"type":"user","message":{"role":"user","content":content},"parent_tool_use_id":null});
    (flags, format!("{user}\n"))
}

pub(super) async fn turn(client: &Client, model: &Model, effort: &str, input: protocol::Input, tools: &[Value]) -> Result<Reply, String> {
    let (flags, user) = turn_input(model, effort, input);
    let output = client.run(&flags, user.as_bytes()).await?;
    if !output.status.success() { return Err(failure(client.kind, &[output.stderr,output.stdout].concat())); }
    parse(&output.stdout, tools)
}

fn usage(u: &Value) -> Option<Usage> {
    // Claude reports uncached input, cache writes and cache reads separately.
    let cached = u["cache_read_input_tokens"].as_u64().unwrap_or_default();
    let written = u["cache_creation_input_tokens"].as_u64().unwrap_or_default();
    let prompt = u["input_tokens"].as_u64()?.saturating_add(cached).saturating_add(written);
    Some(Usage { prompt, cached, completion: u["output_tokens"].as_u64()? })
}

fn limit(v: &Value) -> Option<Limit> {
    let used = v["utilization"].as_f64().filter(|n| (0.0..=1.0).contains(n))?;
    let reset = v["resetsAt"].as_u64()?.checked_mul(1000)?;
    let now = crate::store::now();
    if reset <= now || reset - now > 31 * 86_400_000 { return None; }
    let label = match v["rateLimitType"].as_str() {
        Some("five_hour") => "5h", Some("seven_day") => "Weekly", _ => "Claude",
    };
    Some(Limit { label: label.into(), remaining_percent: (1. - used) * 100., resets_at: Some(reset), measured_at: None })
}

fn parse(output: &[u8], tools: &[Value]) -> Result<Reply, String> {
    let mut last = None;
    let mut quotas = vec![];
    let mut result = None;
    for line in output.split(|b| *b == b'\n') {
        let Ok(v) = serde_json::from_slice::<Value>(line) else { continue };
        match v["type"].as_str() {
            Some("system") if v["subtype"] == "init" => {
                if v["apiKeySource"].as_str().is_some_and(|s| s != "none") { return Err(LOGIN.into()); }
            }
            Some("assistant") => {
                let message = &v["message"];
                for block in message["content"].as_array().into_iter().flatten() {
                    if (block["type"] == "tool_use" && block["name"] != "StructuredOutput")
                        || block["type"] == "server_tool_use" { return Err(UNSAFE_RESULT.into()); }
                }
                if let Some(u) = usage(&message["usage"]) { last = Some(u.prompt.saturating_add(u.completion)); }
            }
            Some("rate_limit_event") => {
                if let Some(l) = limit(&v["rate_limit_info"]) { quotas.push(l); }
            }
            Some("result") => result = Some(v),
            _ => {}
        }
    }
    let mut r = result.ok_or(IO_ERROR)?;
    if r["is_error"] == true || r["subtype"] != "success" {
        return Err(failure(crate::model::ProviderKind::Claude, output));
    }
    let mut reply = protocol::response(r["structured_output"].take(), tools)?;
    if let Some(u) = usage(&r["usage"]) { reply.usage_reported = true; reply.usage = u; }
    reply.context = last;
    reply.context_window = r["modelUsage"].as_object().filter(|all| all.len() == 1)
        .and_then(|all| all.values().next()?["contextWindow"].as_u64());
    reply.limits = quotas;
    Ok(reply)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_native_tool_events_and_api_key_sessions() {
        let event = br#"{"type":"assistant","message":{"content":[{"type":"tool_use","name":"Bash"}]}}"#;
        assert_eq!(parse(event, &[]).unwrap_err(), UNSAFE_RESULT);
        let event = br#"{"type":"system","subtype":"init","apiKeySource":"ANTHROPIC_API_KEY"}"#;
        assert_eq!(parse(event, &[]).unwrap_err(), LOGIN);
    }
}
