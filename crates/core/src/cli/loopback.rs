//! Optional transport checks against installed binaries. All prompts and
//! responses are synthetic. Configuration and endpoints are local to the test.
use super::*;
use serde_json::json;
use tokio::net::TcpListener;

const ANSWER: &str = r#"{"content":"Local test","calls":[]}"#;

pub(super) fn isolated(client: &Client, args: &[OsString]) -> Command {
    let mut cmd = client.command(args);
    for key in ["HOME", "USERPROFILE", "APPDATA", "LOCALAPPDATA", "CODEX_HOME", "CLAUDE_CONFIG_DIR"] {
        cmd.env(key, client.work.path());
    }
    cmd
}

fn input() -> protocol::Input {
    protocol::Input {
        text: "Return a short hello with no calls.".into(),
        images: vec![protocol::Image { mime: "image/png".into(),
            data: "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=".into() }],
    }
}

async fn exchange(kind: ProviderKind, client: &Client) -> (Value, Output) {
    let server = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let host = format!("http://{}", server.local_addr().unwrap());
    let (cmd, input) = match kind {
        ProviderKind::Codex => {
            let model = Model { id:"gpt-5.4".into(),..Default::default() };
            let input = input();
            let mut flags = codex::turn_args(client, &model, "high", input.images).unwrap();
            let i = flags.iter().position(|v| v == "model_provider=\"openai\"").unwrap();
            flags[i] = "model_provider=\"fixture\"".into();
            let provider = args(&[
                "-c","model_providers.fixture.name=\"Fixture\"",
                "-c",&format!("model_providers.fixture.base_url=\"{host}/v1\""),
                "-c","model_providers.fixture.wire_api=\"responses\"",
                "-c","model_providers.fixture.requires_openai_auth=false",
            ]);
            flags.splice(i + 1..i + 1, provider);
            let mut cmd = isolated(client, &flags);
            cmd.env("OPENAI_BASE_URL",format!("{host}/v1"));
            (cmd, input.text)
        }
        ProviderKind::Claude => {
            let model = Model { id:"claude-sonnet-5-5".into(),..Default::default() };
            let (flags, input) = claude::turn_input(&model, "high", input());
            let mut cmd = isolated(client, &flags);
            cmd.env("ANTHROPIC_API_KEY","local-test-only").env("ANTHROPIC_BASE_URL",host);
            (cmd, input)
        }
        _ => unreachable!(),
    };
    let events = if kind == ProviderKind::Claude { claude_events() } else { codex_events() };
    let serve = serve_reply(server,kind,events);
    let (request, output) = timeout(METADATA, async { tokio::join!(serve, Client::execute(cmd, input.as_bytes())) }).await.unwrap();
    let output = output.unwrap();
    assert!(output.status.success());
    (request,output)
}

pub(super) async fn serve_reply(server: TcpListener, kind: ProviderKind, events: Vec<Value>) -> Value {
    let (mut socket, _) = server.accept().await.unwrap();
    let mut bytes = vec![];
    let request: Value = loop {
        let mut buf = [0; 8192];
        let n = socket.read(&mut buf).await.unwrap();
        assert!(n > 0 && bytes.len() < 4 * 1024 * 1024);
        bytes.extend_from_slice(&buf[..n]);
        if let Some(header) = bytes.windows(4).position(|w| w == b"\r\n\r\n") {
            let headers = String::from_utf8_lossy(&bytes[..header]).to_ascii_lowercase();
            let path = if kind == ProviderKind::Claude { "/v1/messages" } else { "/v1/responses" };
            assert!(headers.starts_with(&format!("post {path}")));
            let len: usize = headers.lines().find_map(|s| s.strip_prefix("content-length:")?.trim().parse().ok()).unwrap();
            if bytes.len() >= header + 4 + len {
                break serde_json::from_slice(&bytes[header + 4..header + 4 + len]).unwrap();
            }
        }
    };
    let body = events.iter().map(|event| format!("event: {}\ndata: {event}\n\n",event["type"].as_str().unwrap())).collect::<String>();
    socket.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",body.len()).as_bytes()).await.unwrap();
    socket.shutdown().await.unwrap();
    request
}

pub(super) fn codex_events() -> Vec<Value> {
    let mut item = json!({"id":"msg_test","type":"message","role":"assistant","status":"in_progress","content":[]});
    let start = json!({"type":"response.output_item.added","output_index":0,"item":item});
    item["status"] = json!("completed");
    item["content"] = json!([{"type":"output_text","text":ANSWER,"annotations":[]}]);
    let usage = json!({"input_tokens":100,"input_tokens_details":{"cached_tokens":30},"output_tokens":12,
        "output_tokens_details":{"reasoning_tokens":1},"total_tokens":112});
    vec![
        json!({"type":"response.created","response":{"id":"resp_test","status":"in_progress"}}),
        start,
        json!({"type":"response.output_text.delta","item_id":"msg_test","output_index":0,"content_index":0,"delta":ANSWER}),
        json!({"type":"response.output_item.done","output_index":0,"item":item}),
        json!({"type":"response.completed","response":{"id":"resp_test","status":"completed","output":[item],"usage":usage}}),
    ]
}

fn claude_events() -> Vec<Value> {
    let message = json!({"id":"msg_test","type":"message","model":"claude-sonnet-5-5","role":"assistant",
        "stop_reason":null,"stop_sequence":null,"content":[],"usage":{"input_tokens":40,"output_tokens":1,
        "cache_creation_input_tokens":0,"cache_read_input_tokens":3}});
    vec![
        json!({"type":"message_start","message":message}),
        json!({"type":"content_block_start","index":0,"content_block":{"type":"tool_use","id":"tool_test","name":"StructuredOutput","input":{}}}),
        json!({"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":ANSWER}}),
        json!({"type":"content_block_stop","index":0}),
        json!({"type":"message_delta","delta":{"stop_reason":"tool_use","stop_sequence":null},"usage":{"output_tokens":10}}),
        json!({"type":"message_stop"}),
    ]
}

#[tokio::test]
#[ignore = "Requires Codex CLI. Uses a loopback Responses fixture."]
async fn installed_codex_structured_turn() {
    let client = Client::locate(ProviderKind::Codex).unwrap();
    let (request,out) = exchange(client.kind,&client).await;
    assert_eq!(request["text"]["format"]["type"], "json_schema");
    assert!(request["input"].to_string().contains("input_image"));
    for tool in request["tools"].as_array().unwrap() {
        assert_eq!(tool["name"], "message_user");
        for function in tool["tools"].as_array().unwrap() { assert_eq!(function["name"], "request_user_input"); }
    }
    let reply = codex::parse(&out.stdout, &[]).unwrap();
    assert_eq!(reply.content, "Local test");
    assert_eq!(reply.usage.cached, 30);
}

#[tokio::test]
#[ignore = "Requires Claude Code. Uses a loopback Messages fixture."]
async fn installed_claude_structured_turn() {
    let client = Client::locate(ProviderKind::Claude).unwrap();
    let (request,out) = exchange(client.kind,&client).await;
    assert!(request["messages"].to_string().contains("image/png"));
    for tool in request["tools"].as_array().unwrap() {
        assert!(matches!(tool["name"].as_str(),Some("StructuredOutput" | "DeferredToolPlaceholder")));
    }
    let events = out.stdout.split(|b| *b == b'\n').filter_map(|line| serde_json::from_slice::<Value>(line).ok()).collect::<Vec<_>>();
    let init = events.iter().find(|e| e["subtype"] == "init").unwrap();
    assert_eq!(init["tools"],json!(["StructuredOutput"]));
    let result = events.iter().find(|e| e["type"] == "result").unwrap();
    assert_eq!(result["structured_output"]["content"], "Local test");
    assert_eq!(result["usage"]["input_tokens"], 40);
}
