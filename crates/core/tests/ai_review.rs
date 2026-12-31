//! AI Review integration tests against the local scripted API.
#[path = "common/mod.rs"]
mod common;
use common::*;
use harness_core::model::*;
use serde_json::{Value, json};

fn configure(s: &mut Settings) {
    s.review_by_default = true;
    s.reviewer_model = Some(s.models[1].id.clone());
    s.reviewer_effort = "low".into();
    s.instructions = "PRIVATE_PROJECT_INSTRUCTION".into();
}
#[test]
fn disabling_or_removing_a_reviewer_requires_revoking_its_selection() {
    let mut original = Settings::default();
    configure(&mut original);
    for remove in [false, true] {
        let mut changed = original.clone();
        if remove { changed.models.remove(1); } else { changed.models[1].enabled = false; }
        assert!(changed.validate_update(&original).is_err());
        assert!(original.validate_update(&changed).is_err());
        changed.reviewer_model = None;
        assert!(changed.validate_update(&original).is_ok());
        let mut enabled = original.clone();
        enabled.reviewer_model = None;
        assert!(enabled.validate_update(&changed).is_ok());
        assert!(original.validate_update(&enabled).is_ok());
    }
}

fn edit(from: &str, to: &str) -> Value {
    call("edit_file", json!({"path":"a.txt", "find":from, "replace":to}))
}
fn verdict(decision: &str) -> Value {
    text(&json!({"decision":decision, "reason":"Checked against the requested change."}).to_string())
}
async fn question(t: &mut T, previous: u64) -> Ask {
    loop {
        match t.next().await {
            Event::State { live, .. } => if let Some(a) = live.asks.into_iter().find(|a| a.id > previous) { return a; },
            Event::Done { .. } => panic!("Expected manual approval"),
            _ => {}
        }
    }
}

#[tokio::test]
async fn independent_one_time_reviews_preserve_history_and_charge_once() {
    let mut t = T::new(vec![
        call("read_file", json!({"path":"a.txt"})),
        call("write_file", json!({"path":"new.rs","content":"fn example() {}"})),
        edit("one", "x"), verdict("approve"),
        edit("x", "two"), verdict("deny"), text("done"),
    ], configure).await;
    std::fs::write(t.dir.path().join("AGENTS.md"), "PRIVATE_FILE_INSTRUCTION").unwrap();
    assert_eq!(t.e.mode(t.chat), ApprovalMode::AiReview);
    let settings = t.e.store.settings();
    t.send("Replace one with x in a.txt");
    assert_eq!(t.done().await, "done");
    assert_eq!(t.file("a.txt").as_deref(), Some("x\n"));
    assert_eq!(t.file("new.rs").as_deref(), Some("fn example() {}"));
    assert_eq!(t.tools().iter().map(|x| x.0).collect::<Vec<_>>(), [true,true,true,false]);
    assert!(t.tools()[3].1.contains("AI Review denied"));
    assert!(t.e.store.allows().unwrap().is_empty());
    let requests = t.requests();
    assert_eq!(requests.len(), 7);
    for i in [3,5] {
        let r = &requests[i];
        assert_eq!(r["model"], settings.models[1].remote());
        assert_eq!(r["reasoning_effort"], "low");
        assert!(r.get("tools").is_none());
        assert_eq!(r["messages"].as_array().unwrap().len(), 2);
        let payload = r["messages"][1]["content"].as_str().unwrap();
        assert!(payload.contains("Replace one with x"));
        assert!(payload.contains("a.txt"));
        assert!(!r.to_string().contains("PRIVATE_"));
        assert!(!r.to_string().contains("I should look at this carefully"));
        assert!(!payload.contains("Checked against the requested change"));
    }
    assert_eq!(requests[4]["model"], settings.models[0].remote());
    assert!(!requests[4].to_string().contains("Interrupted before"));
    assert!(!requests[4].to_string().contains("Checked against the requested change"));
    let rows = t.e.store.items(t.chat).unwrap();
    let history: Vec<_> = rows.iter().filter_map(|row| match &row.item {
        Item::Review { decision, usage, cost, .. } => {
            assert_eq!(usage.unwrap().prompt, 1000);
            assert!(cost.unwrap() > 0.);
            Some(decision.as_str())
        }
        _ => None,
    }).collect();
    assert_eq!(history, ["approve", "deny"]);
    let usage = t.e.usage(t.chat);
    assert_eq!((usage.prompt, usage.completion), (7000, 700));
    let chat = t.e.chat(t.chat).unwrap();
    assert_eq!(chat.context, 1100);
    assert!((chat.cost - 7. * 0.00042).abs() < 1e-9);
    t.e.undo(t.chat, rows[0].id, false).unwrap();
    assert_eq!(t.file("a.txt").as_deref(), Some("one\n"));
}

#[tokio::test]
async fn malformed_or_unsafe_answers_require_a_human() {
    for response in [
        text("approved"), verdict("ask"), verdict("always"),
        text(r#"["approve","Looks fine"]"#),
        text(r#"{"decision":"deny","decision":"approve","reason":"Conflicting verdicts"}"#),
        text(r#"{"decision":"approve","reason":"Fine","always":true}"#),
        text(r#"{"decision":"approve","reason":""}"#),
        call("write_file", json!({"path":"unwanted.txt","content":"bad"})),
    ] {
        let mut t = T::new(vec![edit("one", "two"), response, text("done")], configure).await;
        t.send("Change one to two");
        let ask = question(&mut t, 0).await;
        assert!(ask.always.is_none());
        assert!(ask.warn.as_deref().unwrap().contains("AI Review"));
        assert_eq!(t.file("a.txt").as_deref(), Some("one\n"));
        t.e.answer(t.chat, ask.id, Decision::Deny { reason: String::new() });
        assert_eq!(t.done().await, "done");
        assert_eq!(t.file("a.txt").as_deref(), Some("one\n"));
        assert_eq!(t.file("unwanted.txt"), None);
        assert!(t.e.store.allows().unwrap().is_empty());
    }
}

#[tokio::test]
async fn missing_disabled_and_self_reviewers_never_receive_a_request() {
    for case in 0..4 {
        let mut t = T::new(vec![edit("one", "two"), text("done")], |s| {
            configure(s);
            match case {
                0 => s.reviewer_model = None,
                1 => s.models[1].enabled = false,
                2 => s.reviewer_model = Some(s.model.clone()),
                _ => s.models[1].remote_id = s.models[0].remote().to_owned(),
            }
        }).await;
        t.send("Change one to two");
        let ask = question(&mut t, 0).await;
        assert_eq!(t.requests().len(), 1);
        t.e.answer(t.chat, ask.id, Decision::Always);
        assert_eq!(t.done().await, "done");
        assert_eq!(t.e.mode(t.chat), ApprovalMode::AiReview);
        assert!(t.e.store.allows().unwrap().is_empty());
        assert_eq!(t.file("a.txt").as_deref(), Some("two\n"));
    }
}

#[tokio::test]
async fn sensitive_actions_stay_local_and_saved_rules_are_ignored() {
    let mut t = T::new(vec![
        call("run_command", json!({"command":"npm test"})),
        call("run_command", json!({"command":"Get-Date; Remove-Item a.txt"})),
        call("run_command", json!({"command":"Get-Date","background":true})),
        call("write_file", json!({"path":"package.json","content":"{}"})),
        call("write_file", json!({"path":"a.txt","content":""})),
        edit("one", "password field"), text("done"),
    ], configure).await;
    let folder = t.e.chat(t.chat).unwrap().folder;
    t.e.store.allow(&folder, "command", "npm test").unwrap();
    t.send("Check the project");
    let mut last = 0;
    for n in 1..=6 {
        let ask = question(&mut t, last).await;
        last = ask.id;
        assert_eq!(t.requests().len(), n);
        assert!(ask.always.is_none());
        t.e.answer(t.chat, ask.id, Decision::Deny { reason: String::new() });
    }
    assert_eq!(t.done().await, "done");
    assert_eq!(t.file("a.txt").as_deref(), Some("one\n"));
    assert_eq!(t.file("package.json"), None);
    assert_eq!(t.e.store.allows().unwrap().len(), 1);
}

#[tokio::test]
async fn cancelled_or_outdated_reviews_cannot_authorize_edits() {
    for case in ["stop", "switch", "reviewer", "steer"] {
        let mut delayed = verdict("approve");
        delayed["fixture_delay_ms"] = json!(350);
        let mut t = T::new(vec![edit("one", "two"), delayed, text("done")], configure).await;
        t.send("Change one to two");
        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            while t.requests().len() < 2 { tokio::time::sleep(std::time::Duration::from_millis(5)).await; }
        }).await.expect("Reviewer never started");
        assert_eq!(t.file("a.txt").as_deref(), Some("one\n"));
        match case {
            "stop" => t.e.stop(t.chat),
            "switch" => {
                t.e.set_mode(t.chat, ApprovalMode::Smart);
                t.e.set_mode(t.chat, ApprovalMode::AiReview);
            }
            "reviewer" => {
                let mut s = t.e.store.settings();
                s.reviewer_model = None;
                t.e.store.put("app", &s).unwrap();
            }
            _ => t.send("Leave the file alone"),
        }
        if matches!(case, "reviewer" | "steer") {
            let ask = question(&mut t, 0).await;
            assert!(ask.warn.as_deref().unwrap().contains("changed during review"));
            t.e.answer(t.chat, ask.id, Decision::Deny { reason: String::new() });
        }
        assert_eq!(t.done().await, if case == "stop" { "stopped" } else { "done" });
        assert_eq!(t.file("a.txt").as_deref(), Some("one\n"));
        assert!(t.tools().iter().all(|(ok, _)| !ok));
    }
}

#[tokio::test]
async fn external_folder_access_requires_a_human_and_expires_on_mode_change() {
    let external = tempfile::tempdir().unwrap();
    let path = external.path().join("outside.txt");
    std::fs::write(&path, "outside").unwrap();
    let read = call("read_file", json!({"path":path}));
    let mut t = T::new(vec![read.clone(), read.clone(), text("done"), read, text("done")], configure).await;
    t.send("Read the outside file twice");
    let a = question(&mut t, 0).await;
    assert_eq!(a.kind, "read");
    assert_eq!(t.requests().len(), 1);
    t.e.answer(t.chat, a.id, Decision::SessionRead);
    assert_eq!(t.done().await, "done");
    assert_eq!(t.e.read_folders(t.chat).len(), 1);
    assert_eq!(t.requests().len(), 3);
    assert!(t.tools().iter().all(|(ok, _)| *ok));
    t.e.set_mode(t.chat, ApprovalMode::Smart);
    assert!(t.e.read_folders(t.chat).is_empty());
    t.send("Read again");
    let next = question(&mut t, a.id).await;
    t.e.answer(t.chat, next.id, Decision::Deny { reason: String::new() });
    assert_eq!(t.done().await, "done");
    assert!(!t.tools().last().unwrap().0);
}

#[tokio::test]
async fn plan_stays_read_only_and_legacy_defaults_survive() {
    let old: Settings = serde_json::from_value(json!({"ask_by_default":true})).unwrap();
    assert!(old.ask_by_default && !old.review_by_default && old.reviewer_model.is_none());
    assert_eq!(serde_json::to_value(ApprovalMode::AiReview).unwrap(), "ai_review");
    let mut t = T::new(vec![edit("one", "two"), text("plan")], configure).await;
    t.e.send(t.chat, NewMessage { text: "Plan a change".into(), plan: true, ..Default::default() }).unwrap();
    assert_eq!(t.done().await, "done");
    assert_eq!(t.requests().len(), 2);
    assert!(!t.tools()[0].0);
    assert_eq!(t.file("a.txt").as_deref(), Some("one\n"));
    assert!(t.e.store.items(t.chat).unwrap().iter().all(|r| !matches!(r.item, Item::Review { .. })));
}
