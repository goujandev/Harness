//! MCP through the whole engine, against a real child process that misbehaves.
#[path = "common/mod.rs"]
mod common;
use common::*;
use harness_core::{mcp::Server, model::*};
use serde_json::json;
use std::time::{Duration, Instant};

fn server(mode: &str) -> Server { Server { name: "fake".into(), on: true, command: "node".into(), args: vec![concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fake_mcp.cjs").into(), mode.into(), "${TOKEN}".into()], env: vec!["TOKEN".into()], ..Default::default() } }
fn state(t: &T) -> (&'static str, String, Option<u32>) { let i = t.e.mcp.info().into_iter().next().unwrap(); (i.state, i.error + &i.log, i.pid) }
fn alive(pid: u32) -> bool { String::from_utf8_lossy(&std::process::Command::new("tasklist").args(["/FI", &format!("PID eq {pid}"), "/NH"]).output().unwrap().stdout).contains("node.exe") }

#[tokio::test(flavor = "multi_thread")]
async fn smart_auto_never_launches_a_stopped_server_for_discovery() {
    let mut t = T::new(vec![text("ok")], |_| {}).await;
    t.e.set_mode(t.chat, ApprovalMode::Ask);
    t.e.save_server(server("ok")).unwrap();
    t.e.mcp.stop_all().await;
    t.e.set_mode(t.chat, ApprovalMode::Smart);
    t.send("go");
    assert_eq!(t.done().await, "done");
    assert!(t.e.mcp.info().is_empty());
    assert!(!t.requests()[0]["tools"].to_string().contains("mcp__"));
}

#[tokio::test(flavor = "multi_thread")]
async fn smart_auto_does_not_trust_saved_mcp_rules() {
    let mut t = T::new(vec![call("mcp__fake__echo",json!({"say":"hi"})), text("ok")], |_| {}).await;
    t.e.set_mode(t.chat, ApprovalMode::Ask);
    t.e.save_server(server("ok")).unwrap();
    t.e.store.allow("", "mcp", "fake: echo").unwrap();
    t.e.set_mode(t.chat, ApprovalMode::Smart);
    t.send("go");
    let ask = t.ask().await;
    assert!(ask.kind == "mcp" && ask.always.is_none());
    t.e.answer(t.chat, ask.id, Decision::Deny { reason: String::new() });
    assert_eq!(t.done().await, "done");
    assert!(!t.tools()[0].0);
    t.e.mcp.stop_all().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn approval_results_images_and_long_text() {
    let mut t = T::new(vec![
        call("mcp__fake__echo", json!({"say": "hi"})), call("mcp__fake__echo", json!({"say": "again"})), call("mcp__fake__image", json!({})), call("mcp__fake__big", json!({})),
        call("read_result", json!({"id": 1, "offset": 24000})), call("mcp__fake__fail", json!({})), text("Done"),
    ], |_| {}).await;
    t.e.set_mode(t.chat, ApprovalMode::Ask);
    t.e.save_server(server("ok")).unwrap();
    t.send("go");
    let a = t.ask().await;
    assert_eq!((a.kind, a.title.as_str(), a.detail.contains("hi")), ("mcp", "Call echo on fake", true));
    t.e.answer(t.chat, a.id, Decision::Always);
    // The second echo is covered by the rule, so the next question is about another tool.
    for name in ["image", "big", "fail"] { let a = loop { let a = t.ask().await; if a.title.contains(name) { break a; } }; t.e.answer(t.chat, a.id, Decision::Allow); }
    assert_eq!(t.done().await, "done");
    let r = t.tools();
    assert_eq!((r[0].1.as_str(), r[1].1.as_str()), ("you said hi", "you said again"));
    assert!(t.e.store.items(t.chat).unwrap().iter().any(|r| matches!(&r.item, Item::Tool { images, .. } if images.len() == 1)));
    assert!(r[3].1.contains("read_result with id 1") && r[3].1.len() < 25_000 && r[4].1.starts_with("line") | r[4].1.starts_with("ine") | r[4].1.contains("line"));
    assert_eq!((r[5].0, r[5].1.as_str()), (false, "bad input"));
    let names: Vec<Vec<String>> = t.requests().iter().map(|q| q["tools"].as_array().unwrap().iter().map(|x| x["function"]["name"].as_str().unwrap().into()).collect()).collect();
    assert!(names.iter().all(|n| *n == names[0]) && names[0].contains(&"mcp__fake__crash".to_string()));
    // Changing what the server runs drops its saved approvals.
    let mut s = t.e.servers().remove(0);
    s.args.push("x".into());
    t.e.save_server(s).unwrap();
    assert!(t.e.store.allows().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn crash_mid_call_is_reported_and_next_task_restarts_it() {
    let mut t = T::new(vec![call("mcp__fake__crash", json!({})), call("mcp__fake__echo", json!({"say": "x"})), text("It crashed"), call("mcp__fake__echo", json!({"say": "back"})), text("Fine")], |_| {}).await;
    t.e.set_mode(t.chat, ApprovalMode::Ask);
    t.e.save_server(server("ok")).unwrap();
    for tool in ["crash", "echo"] { t.e.store.allow("", "mcp", &format!("fake: {tool}")).unwrap(); }
    let start = Instant::now();
    t.send("go");
    assert_eq!(t.done().await, "done");
    assert!(start.elapsed() < Duration::from_secs(10), "a crash must not hang the task");
    let r = t.tools();
    assert!(!r[0].0 && r[0].1.contains("stopped during this call"), "{}", r[0].1);
    assert!(!r[1].0 && r[1].1.contains("not running"), "{}", r[1].1);
    assert_eq!(state(&t).0, "crashed");
    t.send("again");
    assert_eq!(t.done().await, "done");
    assert_eq!(t.tools()[2], (true, "you said back".into()));
}

#[tokio::test(flavor = "multi_thread")]
async fn slow_calls_time_out_and_can_be_stopped() {
    let mut t = T::new(vec![call("mcp__fake__slow", json!({})), text("Slow")], |s| s.command_timeout = 1).await;
    t.e.set_mode(t.chat, ApprovalMode::Ask);
    t.e.save_server(server("ok")).unwrap();
    t.e.store.allow("", "mcp", "fake: slow").unwrap();
    t.send("go");
    assert_eq!(t.done().await, "done");
    assert!(t.tools()[0].1.contains("did not finish within 1 seconds"), "{:?} {:?}", t.tools(), t.e.mcp.info());
    let pid = state(&t).2.unwrap();
    assert!(alive(pid));
    let start = Instant::now();
    t.e.stop_everything().await;
    assert!(start.elapsed() < Duration::from_secs(5) && !alive(pid), "servers must stop with the app");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_broken_server_does_not_block_work() {
    let mut t = T::new(vec![text("Hello")], |_| {}).await;
    t.e.set_mode(t.chat, ApprovalMode::Ask);
    t.e.save_server(server("broken")).unwrap();
    t.send("go");
    assert_eq!(t.done().await, "done");
    let (s, why, _) = state(&t);
    assert!(s == "failed" && why.contains("no config found"), "{s} {why}");
    // Plan mode never reaches a server, and an unknown folder gets none of its tools.
    let mut s = t.e.servers().remove(0);
    s.folder = Some("C:\\elsewhere".into());
    t.e.save_server(s).unwrap();
    t.send("go");
    t.done().await;
    assert!(!t.requests().last().unwrap()["tools"].to_string().contains("mcp__"));
}

#[tokio::test(flavor = "multi_thread")]
async fn full_access_calls_enabled_tools_without_storing_rules() {
    let mut t = T::new(vec![call("mcp__fake__echo",json!({"say":"hello"})), text("done")], |_| {}).await;
    t.e.set_mode(t.chat, ApprovalMode::Full);
    t.e.save_server(server("ok")).unwrap();
    t.send("go");
    assert_eq!(t.done().await, "done");
    assert_eq!(t.tools()[0], (true, "you said hello".into()));
    assert!(t.e.store.allows().unwrap().is_empty());
    t.e.stop_everything().await;
}
