use super::*;
use crate::{api::Usage, prompt};
use serde_json::json;

fn fixture(kind: ProviderKind) -> Client {
    let exe = std::env::split_paths(&std::env::var_os("PATH").unwrap())
        .map(|dir| dir.join("node.exe")).find(|path| path.is_file()).expect("Node is required for CLI fixture tests");
    let work = tempfile::tempdir().unwrap();
    let script = work.path().join("cli.cjs");
    std::fs::write(&script, include_str!("fixture.cjs")).unwrap();
    Client { exe, work, kind, fixture: Some(script) }
}

fn model() -> Model { Model { id: "local-key".into(), remote_id: "remote".into(), ..Default::default() } }

#[tokio::test]
async fn images_require_the_same_chatgpt_account_capability_and_isolated_thread() {
    let c = fixture(ProviderKind::Codex);
    let result = codex::generate(&c, &model(), "Draw a pixel.", vec![]).await.unwrap();
    assert_eq!(result.images.len(), 1);
    assert_eq!(crate::images::prepare(&result.images[0]).unwrap().w, 1);
    assert_eq!(result.usage.prompt, 81);
    assert!(!prompt::plan_tool("generate_image"));
    for flag in ["raw-only", "both"] {
        std::fs::write(c.work.path().join(flag), []).unwrap();
        let more = codex::generate(&c, &model(), "Draw a pixel.", vec![]).await.unwrap();
        assert_eq!(more.images,result.images);
        assert!(more.content.is_empty() && more.reasoning.is_empty());
    }
    for (flag, reason) in [("unsafe","native tool"), ("unavailable","did not provide image generation"), ("api-key-only","sign in")] {
        std::fs::write(c.work.path().join(flag), []).unwrap();
        let err = codex::generate(&c, &model(), "Draw a pixel.", vec![]).await.unwrap_err();
        assert!(err.contains(reason), "{err}");
    }
}
fn messages() -> Value {
    json!([
        {"role":"assistant","content":"Previous","reasoning_content":"PRIVATE REASONING"},
        {"role":"user","content":[{"type":"text","text":"read a.txt"},
            {"type":"image_url","image_url":{"url":"data:image/png;base64,ZmFrZSBpbWFnZQ=="}}]}
    ])
}

#[tokio::test]
async fn subscriptions_return_only_structured_calls_and_token_usage() {
    for kind in [ProviderKind::Codex, ProviderKind::Claude] {
        let c = fixture(kind);
        let r = timeout(Duration::from_secs(8), c.turn(&model(), "high", messages(), &prompt::read_tools())).await.unwrap().unwrap();
        assert_eq!(r.content, "Checking the file");
        assert!(r.reasoning.is_empty());
        assert_eq!(r.calls.len(), 1);
        assert_eq!(r.calls[0].name, "read_file");
        assert_eq!(r.calls[0].args, r#"{"path":"a.txt"}"#);
        assert_eq!(r.usage, Usage { prompt: 120, completion: 20, cached: 50 });
        assert!(r.usage_reported);
        if kind == ProviderKind::Claude {
            assert_eq!(r.context, Some(47));
            assert_eq!(r.context_window, Some(200000));
            assert_eq!(r.limits[0].remaining_percent, 75.);
        }
    }
}

#[tokio::test]
async fn subscription_reviewers_return_tool_free_verdicts() {
    for kind in [ProviderKind::Codex, ProviderKind::Claude] {
        let c = fixture(kind);
        let messages = json!([
            {"role":"system","content":"Return a permission decision."},
            {"role":"user","content":"ALLOY_REVIEW_FIXTURE"}
        ]);
        let r = timeout(Duration::from_secs(8), c.turn(&model(), "high", messages, &[])).await.unwrap().unwrap();
        assert_eq!(r.finish, "stop");
        assert!(r.calls.is_empty() && r.images.is_empty() && r.reasoning.is_empty());
        let verdict: Value = serde_json::from_str(&r.content).unwrap();
        assert_eq!(verdict, json!({"decision":"approve","reason":"Routine requested change."}));
        assert_eq!(r.usage.prompt, 120);
    }
}

#[tokio::test]
async fn cli_catalogs_are_read_only_and_follow_pagination() {
    let codex = fixture(ProviderKind::Codex);
    let (entries, limits) = timeout(Duration::from_secs(8), codex::metadata(&codex, true)).await.unwrap().unwrap();
    assert_eq!(entries, [json!({"id":"one"}), json!({"id":"two"})]);
    assert_eq!(limits[0].remaining_percent, 71.);
    let claude = fixture(ProviderKind::Claude);
    let models = claude::models(&claude).await.unwrap();
    assert_eq!(models[0]["resolvedModel"], "test-id");
}

#[tokio::test]
async fn api_logins_never_start_subscription_turns() {
    for kind in [ProviderKind::Codex, ProviderKind::Claude] {
        let c = fixture(kind);
        std::fs::write(c.work.path().join("api-key-only"), []).unwrap();
        let err = c.turn(&model(), "high", messages(), &prompt::read_tools()).await.unwrap_err();
        assert!(err.contains("sign in"), "{err}");
        if kind == ProviderKind::Codex {
            let err = codex::metadata(&c, true).await.unwrap_err();
            assert!(err.contains("sign in"), "{err}");
        }
    }
}

#[tokio::test]
async fn dropping_a_turn_closes_the_job() {
    let client = fixture(ProviderKind::Codex);
    let root = client.work.path().to_owned();
    std::fs::write(root.join("hang"), []).unwrap();
    let task = tokio::spawn(async move {
        client.turn(&model(), "high", messages(), &prompt::read_tools()).await
    });
    timeout(Duration::from_secs(10), async {
        while !root.join("started").exists() {
            tokio::time::sleep(Duration::from_millis(15)).await;
        }
    }).await.expect("fixture did not start");
    task.abort();
    assert!(task.await.unwrap_err().is_cancelled());
    timeout(Duration::from_secs(1), async {
        while root.exists() { tokio::time::sleep(Duration::from_millis(10)).await; }
    }).await.expect("the CLI working directory remained in use");
}

#[test]
fn unavailable_calls_and_untrusted_output_do_not_escape() {
    let envelope = json!({"content":"test","calls":[{"name":"run_command","arguments":"{}"}]});
    assert!(protocol::response(envelope, &prompt::read_tools()).is_err());
    let envelope = json!({"content":"test","calls":[],"private_reasoning":"hidden"});
    assert!(protocol::response(envelope, &[]).is_err());
    let text = failure(ProviderKind::Codex, b"secret, unknown option");
    assert!(!text.contains("secret"));
}

#[tokio::test]
#[ignore = "Requires current installations of both official CLIs. No login, project or inference."]
async fn installed_cli_options_and_claude_initialize() {
    let codex = Client::locate(ProviderKind::Codex).unwrap();
    let mut flags = codex::turn_args(&codex, &model(), "high", vec![]).unwrap();
    flags.pop();
    flags.push("--help".into());
    let help = codex.run(&flags, &[]).await.unwrap();
    assert!(help.status.success());
    let claude = Client::locate(ProviderKind::Claude).unwrap();
    let mut flags = claude::flags();
    flags.extend(args(&["--json-schema", &protocol::schema(), "--effort","high","--model","sonnet","--help"]));
    let help = claude.run(&flags, &[]).await.unwrap();
    assert!(help.status.success());
    let models = timeout(METADATA, claude::models(&claude)).await.unwrap().unwrap();
    assert!(models.iter().any(|entry| entry["resolvedModel"].is_string()));
}
