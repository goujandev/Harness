//! Agent loop tests against a scripted fake API.
#[path = "common/mod.rs"]
mod common;
use common::*;
use harness_core::model::*;
use serde_json::{Value, json};
use std::time::Duration;

fn edit() -> Value { call("edit_file", json!({"path": "a.txt", "find": "one", "replace": "two"})) }

#[tokio::test(flavor = "multi_thread")]
async fn edit_needs_approval_then_undo_restores() {
    let mut t = T::new(vec![edit(), call("write_file", json!({"path": "new/b.txt", "content": "b"})), text("Done")], |_| {}).await;
    t.send("go");
    let a = t.ask().await;
    assert_eq!((a.kind, a.diff.as_ref().unwrap().added), ("edit", 1));
    assert_eq!(t.file("a.txt").unwrap(), "one\n", "written before approval");
    t.e.answer(t.chat, a.id, Decision::Always);
    assert_eq!(t.done().await, "done");
    assert_eq!((t.file("a.txt").unwrap().as_str(), t.file("new/b.txt").as_deref()), ("two\n", Some("b")));
    // Requests share an identical prefix, so input caching works.
    let r = t.requests();
    assert_eq!(r[0]["tools"], r[2]["tools"]);
    let (m0, m2) = (r[0]["messages"].as_array().unwrap(), r[2]["messages"].as_array().unwrap());
    assert_eq!(m0[..], m2[..m0.len()]);
    assert_eq!(m2[2]["reasoning_content"], "I should look at this carefully. ");
    let task = t.e.store.items(t.chat).unwrap()[0].id;
    std::fs::write(t.dir.path().join("a.txt"), "mine").unwrap();
    assert_eq!(t.e.undo(t.chat, task, false).unwrap(), vec!["a.txt"]);
    assert_eq!(t.file("a.txt").unwrap(), "mine", "undo overwrote a newer change without asking");
    t.e.undo(t.chat, task, true).unwrap();
    assert_eq!((t.file("a.txt").unwrap().as_str(), t.file("new/b.txt")), ("one\n", None));
}
#[tokio::test(flavor = "multi_thread")]
async fn rejection_reaches_the_model_and_changes_nothing() {
    let mut t = T::new(vec![edit(), text("Ok")], |_| {}).await;
    t.send("go");
    let a = t.ask().await;
    t.e.answer(t.chat, a.id, Decision::Deny { reason: "use three".into() });
    t.done().await;
    assert_eq!(t.file("a.txt").unwrap(), "one\n");
    assert!(t.requests()[1]["messages"].to_string().contains("rejected this: use three"));
}
#[tokio::test(flavor = "multi_thread")]
async fn auto_edits_never_cover_commands_and_exact_commands_can_be_allowed() {
    let run = |c: &str| call("run_command", json!({"command": c}));
    let mut t = T::new(vec![run("echo hi"), run("echo hi"), run("echo hi "), text("ok")], |_| {}).await;
    t.e.set_auto_edits(t.chat, true);
    t.send("go");
    let a = t.ask().await;
    assert_eq!((a.kind, a.detail.as_str()), ("command", "echo hi"));
    t.e.answer(t.chat, a.id, Decision::Always);
    let b = loop { let b = t.ask().await; if b.id != a.id { break b; } };
    assert_eq!(b.detail, "echo hi ", "a different command must ask again");
    t.e.answer(t.chat, b.id, Decision::Allow);
    t.done().await;
    assert!(t.tools().iter().all(|x| x.0 && x.1.contains("hi")));
}
#[tokio::test(flavor = "multi_thread")]
async fn bad_calls_are_explained_and_history_stays_valid() {
    let mut t = T::new(vec![raw("read_file", "{\"path\": "), call("nope", json!({})), call("read_file", json!({"path": "../x"})), text("ok")], |_| {}).await;
    t.send("go");
    assert_eq!(t.done().await, "done");
    let r = t.tools();
    assert!(r[0].1.contains("not valid JSON") && r[1].1.contains("no tool called nope") && r[2].1.contains("outside the project"), "{r:?}");
    for m in t.requests().last().unwrap()["messages"].as_array().unwrap() {
        for k in m["tool_calls"].as_array().into_iter().flatten() { serde_json::from_str::<Value>(k["function"]["arguments"].as_str().unwrap()).unwrap(); }
    }
}
#[tokio::test(flavor = "multi_thread")]
async fn identical_calls_are_broken_up() {
    let mut t = T::new(vec![call("read_file", json!({"path": "a.txt"}))], |_| {}).await;
    t.send("go");
    assert_eq!(t.done().await, "stuck");
    let r = t.tools();
    assert_eq!((r.len(), r.iter().filter(|x| x.0).count()), (6, 2));
}
#[tokio::test(flavor = "multi_thread")]
async fn stop_ends_a_running_command_quickly() {
    let mut t = T::new(vec![call("run_command", json!({"command": "Start-Sleep 60"})), text("no")], |_| {}).await;
    t.send("go");
    let a = t.ask().await;
    t.e.answer(t.chat, a.id, Decision::Allow);
    tokio::time::sleep(Duration::from_millis(800)).await;
    let at = std::time::Instant::now();
    t.e.stop(t.chat);
    assert_eq!(t.done().await, "stopped");
    assert!(at.elapsed() < Duration::from_secs(2), "{:?}", at.elapsed());
    assert_eq!(t.requests().len(), 1);
}
#[tokio::test(flavor = "multi_thread")]
async fn message_sent_while_working_is_picked_up_next_step() {
    let mut t = T::new(vec![edit(), text("ok")], |_| {}).await;
    t.send("go");
    let a = t.ask().await;
    t.send("also check b");
    t.e.answer(t.chat, a.id, Decision::Allow);
    assert_eq!(t.done().await, "done");
    let r = t.requests();
    assert_eq!(r.len(), 2);
    assert_eq!(r[1]["messages"].as_array().unwrap().last().unwrap()["content"], "also check b");
}
#[tokio::test(flavor = "multi_thread")]
async fn plan_mode_blocks_changes() {
    let mut t = T::new(vec![edit(), call("run_command", json!({"command": "echo x"})), call("read_file", json!({"path": "a.txt"})), text("Plan")], |_| {}).await;
    t.e.send(t.chat, NewMessage { text: "go".into(), plan: true, ..Default::default() }).unwrap();
    assert_eq!(t.done().await, "done");
    assert_eq!(t.tools().iter().map(|x| x.0).collect::<Vec<_>>(), [false, false, true]);
    assert_eq!(t.file("a.txt").unwrap(), "one\n");
    assert!(matches!(t.e.store.items(t.chat).unwrap().last().unwrap().item, Item::Assistant { plan: true, .. }));
}
#[tokio::test(flavor = "multi_thread")]
async fn second_chat_waits_for_the_folder() {
    let mut t = T::new(vec![edit()], |_| {}).await;
    t.send("go");
    t.ask().await;
    let other = t.e.new_chat(t.dir.path().to_str().unwrap(), &NewMessage::default()).unwrap();
    t.e.send(other, NewMessage { text: "go".into(), ..Default::default() }).unwrap();
    loop { if let Event::Live { chat, line, .. } = t.next().await && chat == other && line.contains("Waiting for another chat") { break; } }
    assert!(t.e.live(other).unwrap().asks.is_empty());
    t.e.stop(t.chat);
    loop { if let Event::State { chat, live } = t.next().await && chat == other && !live.asks.is_empty() { break; } }
    t.e.stop(other);
}
#[tokio::test(flavor = "multi_thread")]
async fn task_limit_and_missing_key() {
    let mut t = T::new(vec![call("list_files", json!({}))], |s| s.task_limit = Some(0.0003)).await;
    t.send("go");
    assert_eq!(t.done().await, "limit");
    assert_eq!(t.requests().len(), 1);
    let mut s = t.e.store.settings();
    s.models[0].provider = "other".into();
    s.providers.push(Provider { id: "other".into(), name: "Other".into(), base: "http://x".into() });
    t.e.store.put("app", &s).unwrap();
    t.send("keep me");
    assert_eq!(t.done().await, "error");
    let rows = t.e.store.items(t.chat).unwrap();
    assert!(rows.iter().any(|r| matches!(&r.item, Item::User { msg, .. } if msg.text == "keep me")));
}
#[tokio::test(flavor = "multi_thread")]
async fn long_chats_are_summarised_and_keep_call_results_paired() {
    let mut replies: Vec<Value> = (0..7).map(|i| call("read_file", json!({"path": "a.txt", "offset": 1, "limit": i + 1}))).collect();
    replies.push(text("SUMMARY"));
    replies.push(text("Finished"));
    let mut t = T::new(replies, |s| s.compact_at = 100_000).await;
    t.send("go");
    // Pretend the chat is large once a few steps are in.
    loop { t.next().await; if t.tools().len() >= 6 { break; } }
    let mut s = t.e.store.settings(); s.compact_at = 500; t.e.store.put("app", &s).unwrap();
    assert_eq!(t.done().await, "done");
    t.send("more");
    t.done().await;
    let last = t.requests().last().unwrap()["messages"].as_array().unwrap().clone();
    assert!(last[1]["content"].as_str().unwrap().contains("[Summary of the earlier"), "{last:#?}");
    let (calls, results): (usize, usize) = (last.iter().map(|m| m["tool_calls"].as_array().map_or(0, Vec::len)).sum(), last.iter().filter(|m| m["role"] == "tool").count());
    assert_eq!(calls, results);
}
#[tokio::test(flavor = "multi_thread")]
async fn investigate_returns_a_summary_and_is_read_only() {
    let mut t = T::new(vec![call("investigate", json!({"task": "find one"})), edit(), text("It is in a.txt"), text("Done")], |_| {}).await;
    t.send("go");
    assert_eq!(t.done().await, "done");
    let r = t.tools();
    assert_eq!((r.len(), r[0].1.as_str()), (1, "It is in a.txt"));
    assert_eq!(t.file("a.txt").unwrap(), "one\n");
    let sub = &t.requests()[1];
    assert_eq!(sub["tools"].as_array().unwrap().len(), 4);
    assert!(t.e.store.chat(t.chat).unwrap().cost > 0.0);
}
