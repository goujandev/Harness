//! Optional image-only turn on the same signed-in ChatGPT connection. No API
//! key, tool host, project history or project directory is handed to this turn.
use super::{Client, IO_ERROR, Model, Reply, UNSAFE_RESULT, Usage, connect, limits};
use base64::Engine as _;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

const UNAVAILABLE: &str = "This Codex connection did not provide image generation. Do not retry or use a paid API. A project SVG is an option if it fits the request.";
const FAILED: &str = "ChatGPT could not complete this image request. No API fallback was used.";
const RULES: &str = "Generate the requested image using only the built-in image generation capability. The user may supply reference images. Do not use any other tool or read or change project files. If the image cannot be generated, stop and say so.";

pub(in crate::cli) async fn generate(
    client: &Client,
    model: &Model,
    prompt: &str,
    refs: Vec<(String, Vec<u8>)>,
) -> Result<Reply, String> {
    if prompt.trim().is_empty() || prompt.len() > 32_000 {
        return Err("Supply a short image description.".into());
    }
    let (mut rpc, _job, _child) = connect(client, true).await?;
    let caps = rpc
        .request("modelProvider/capabilities/read", json!({}))
        .await
        .map_err(|_| UNAVAILABLE)?;
    if caps["imageGeneration"] != true {
        return Err(UNAVAILABLE.into());
    }
    // Thread config merges tables by name. An empty table by itself does not
    // disable existing MCP servers. Override each one just for this thread.
    let config = rpc
        .request(
            "config/read",
            json!({"cwd":client.work.path(),"includeLayers":false}),
        )
        .await?;
    let config = config
        .get("config")
        .and_then(Value::as_object)
        .ok_or(UNSAFE_RESULT)?;
    let mut mcp = serde_json::Map::new();
    if let Some(servers) = config.get("mcp_servers").filter(|x| !x.is_null()) {
        for name in servers.as_object().ok_or(UNSAFE_RESULT)?.keys() {
            mcp.insert(name.to_owned(), json!({"enabled":false}));
        }
    }
    let start = rpc
        .request(
            "thread/start",
            json!({
                "model": model.remote(), "modelProvider": "openai", "ephemeral":true,
                "experimentalRawEvents":true, "allowProviderModelFallback":false,
                "cwd":client.work.path(), "approvalPolicy":"never", "sandbox":"read-only",
                "config":{"mcp_servers":mcp}, "baseInstructions":RULES
            }),
        )
        .await
        .map_err(|_| FAILED)?;
    if start["modelProvider"] != "openai"
        || start["sandbox"]["type"] != "readOnly"
        || start["sandbox"]["networkAccess"] != false
        || start["approvalPolicy"] != "never"
    {
        return Err(UNSAFE_RESULT.into());
    }
    let thread = start["thread"]["id"].as_str().ok_or(IO_ERROR)?;
    let mut input = vec![json!({"type":"text","text":prompt})];
    for (mime, bytes) in refs {
        let data = base64::engine::general_purpose::STANDARD.encode(bytes);
        input.push(json!({"type":"image","url":format!("data:{mime};base64,{data}")}));
    }
    let response = rpc
        .request("turn/start", json!({"threadId":thread,"input":input}))
        .await
        .map_err(|_| FAILED)?;
    let turn = response["turn"]["id"].as_str().ok_or(IO_ERROR)?;
    receive(&mut rpc, client, thread, turn).await
}

async fn receive(
    rpc: &mut super::Rpc,
    client: &Client,
    thread: &str,
    turn: &str,
) -> Result<Reply, String> {
    let mut reply = Reply::default();
    loop {
        let message = rpc.read().await?;
        let p = &message["params"];
        match message["method"].as_str().unwrap_or("") {
            "account/rateLimits/updated" => reply.limits = limits(&p["rateLimits"]),
            "thread/tokenUsage/updated" if p["threadId"] == thread => {
                let u = &p["tokenUsage"]["total"];
                if let (Some(prompt), Some(completion)) =
                    (u["inputTokens"].as_u64(), u["outputTokens"].as_u64())
                {
                    reply.usage = Usage {
                        prompt,
                        completion,
                        cached: u["cachedInputTokens"]
                            .as_u64()
                            .unwrap_or_default()
                            .min(prompt),
                    };
                    reply.usage_reported = true;
                }
            }
            // Some Codex builds only send a completed Responses image item
            // for inline data. Ignore all other raw events, including text.
            "rawResponseItem/completed" if p["item"]["type"] == "image_generation_call" => {
                if p["threadId"] != thread || p["turnId"] != turn {
                    return Err(UNSAFE_RESULT.into());
                }
                let item = &p["item"];
                if item["status"] == "completed"
                    && let Some(data) = item["result"].as_str().filter(|s| !s.is_empty())
                {
                    crate::images::collect(&mut reply.images, data)?;
                }
            }
            "item/started" | "item/completed" => {
                if p["threadId"] != thread || p["turnId"] != turn {
                    return Err(UNSAFE_RESULT.into());
                }
                let item = &p["item"];
                match item["type"].as_str() {
                    Some("userMessage" | "agentMessage" | "reasoning") => {}
                    Some("imageGeneration") => {
                        if message["method"] != "item/completed" {
                            continue;
                        }
                        if item["status"] != "completed" || !item["failure"].is_null() {
                            return Err(FAILED.into());
                        }
                        if let Some(data) = item["result"].as_str().filter(|s| !s.is_empty()) {
                            crate::images::collect(&mut reply.images, data)?;
                        } else if let Some(path) = item["savedPath"].as_str() {
                            let bytes =
                                read_generated(&codex_home(client)?, thread, Path::new(path))?;
                            crate::images::collect_bytes(&mut reply.images, bytes)?;
                        }
                    }
                    _ => return Err(UNSAFE_RESULT.into()),
                }
            }
            "turn/completed" if p["threadId"] == thread && p["turn"]["id"] == turn => {
                if p["turn"]["status"] != "completed" {
                    return Err(FAILED.into());
                }
                if reply.images.is_empty() {
                    return Err(UNAVAILABLE.into());
                }
                return Ok(reply);
            }
            "error" if p["willRetry"] != true => return Err(FAILED.into()),
            _ => {}
        }
    }
}

fn codex_home(_client: &Client) -> Result<PathBuf, String> {
    #[cfg(test)]
    {
        Ok(_client.work.path().into())
    }
    #[cfg(not(test))]
    {
        std::env::var_os("CODEX_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("USERPROFILE").map(|p| PathBuf::from(p).join(".codex")))
            .ok_or(FAILED.into())
    }
}

// Accept only an image event from this ephemeral thread. Markdown and
// assistant text can never authorize a read outside the open project.
fn read_generated(home: &Path, thread: &str, path: &Path) -> Result<Vec<u8>, String> {
    if thread.is_empty() || !thread.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-') {
        return Err(UNSAFE_RESULT.into());
    }
    let home = crate::paths::plain(&home.canonicalize().map_err(|_| FAILED)?);
    let output = home.join("generated_images").join(thread);
    if path.parent() != Some(&output)
        || !path.file_name().and_then(|n| n.to_str()).is_some_and(|s| {
            s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_'))
        })
    {
        return Err(UNSAFE_RESULT.into());
    }
    let file = crate::paths::plain(&path.canonicalize().map_err(|_| FAILED)?);
    if file != path {
        return Err(UNSAFE_RESULT.into());
    }
    crate::images::preview(&file)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    #[ignore = "Requires Codex CLI. Uses a temporary client profile and a loopback image response."]
    async fn installed_client_delivers_inline_image() {
        use crate::cli::{METADATA, args, loopback};
        use crate::model::ProviderKind;
        use tokio::{net::TcpListener, time::timeout};
        const PNG: &[u8] = include_bytes!("../../../../../src-tauri/icons/32x32.png");
        let client = Client::locate(ProviderKind::Codex).unwrap();
        let server = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let host = format!("http://{}/v1", server.local_addr().unwrap());
        let mut flags = args(&[
            "app-server",
            "--listen",
            "stdio://",
            "--enable",
            "image_generation",
            "-c",
            "model_provider=\"fixture\"",
            "-c",
            "model_providers.fixture.name=\"Fixture\"",
            "-c",
            &format!("model_providers.fixture.base_url=\"{host}\""),
            "-c",
            "model_providers.fixture.wire_api=\"responses\"",
            "-c",
            "model_providers.fixture.requires_openai_auth=false",
            "-c",
            "web_search=\"disabled\"",
            "-c",
            "project_doc_max_bytes=0",
        ]);
        super::super::disable_tools(&mut flags);
        let mut cmd = loopback::isolated(&client, &flags);
        cmd.env("OPENAI_BASE_URL", host);
        let turn =
            async {
                let (mut rpc, _job, _child) = super::super::rpc_start(cmd, true).await.unwrap();
                let session = rpc.request("thread/start",json!({
                "model":"gpt-6", "modelProvider":"fixture", "ephemeral":true,
                "experimentalRawEvents":true, "allowProviderModelFallback":false,
                "cwd":client.work.path(), "approvalPolicy":"never", "sandbox":"read-only",
                "baseInstructions":RULES
            })).await.unwrap();
                assert_eq!(session["modelProvider"], "fixture");
                assert_eq!(session["sandbox"]["networkAccess"], false);
                let thread = session["thread"]["id"].as_str().unwrap();
                let start = rpc
                    .request(
                        "turn/start",
                        json!({"threadId":thread,
                "input":[{"type":"text","text":"Return a fixture."}]}),
                    )
                    .await
                    .unwrap();
                receive(
                    &mut rpc,
                    &client,
                    thread,
                    start["turn"]["id"].as_str().unwrap(),
                )
                .await
                .unwrap()
            };
        let mut events = loopback::codex_events();
        let item = json!({"id":"ig_1","type":"image_generation_call","status":"completed",
            "result":base64::engine::general_purpose::STANDARD.encode(PNG)});
        events.insert(1, json!({"type":"response.output_item.added","output_index":1,
            "item":{"id":"ig_1","type":"image_generation_call","status":"in_progress","result":""}}));
        events.insert(
            2,
            json!({"type":"response.output_item.done","output_index":1,"item":item}),
        );
        events.last_mut().unwrap()["response"]["output"]
            .as_array_mut()
            .unwrap()
            .push(item);
        let server = loopback::serve_reply(server, ProviderKind::Codex, events);
        let (request, result) = timeout(METADATA, async { tokio::join!(server, turn) })
            .await
            .unwrap();
        assert_eq!(request["model"], "gpt-6");
        assert_eq!(result.images, [PNG]);
        assert!(result.content.is_empty() && result.reasoning.is_empty());
    }

    #[test]
    fn only_a_current_thread_artifact_can_be_read() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().join("generated_images").join("a1-2b");
        std::fs::create_dir_all(&base).unwrap();
        let file = base.join("exec-012.png");
        std::fs::write(
            &file,
            include_bytes!("../../../../../src-tauri/icons/32x32.png"),
        )
        .unwrap();
        assert!(read_generated(dir.path(), "a1-2b", &file).is_ok());
        assert!(read_generated(dir.path(), "../a1-2b", &file).is_err());
        assert!(read_generated(dir.path(), "c3-4d", &file).is_err());
        assert!(read_generated(dir.path(), "a1-2b", &dir.path().join("private.png")).is_err());
    }
}
