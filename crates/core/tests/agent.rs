//! Agent loop tests against a scripted fake API.
#[path = "common/mod.rs"]
mod common;
use common::*;
use harness_core::model::*;
use serde_json::{Value, json};
use std::time::Duration;

fn edit() -> Value { call("edit_file", json!({"path": "a.txt", "find": "one", "replace": "two"})) }

async fn next_question(t: &mut T, previous: u64) -> Ask {
    loop {
        match t.next().await {
            Event::State { live, .. } if live.asks.iter().any(|a| a.id > previous) =>
                return live.asks.into_iter().find(|a| a.id > previous).unwrap(),
            Event::Done { .. } => panic!("missing approval request after {previous}: {:?}", t.tools()),
            _ => {}
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn smart_folder_covers_native_and_command_reads_but_never_writes_or_shell() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().join("ChessCoach");
    let neighbor = d.path().join("ChessCoach-other");
    std::fs::create_dir_all(root.join("source files")).unwrap();
    std::fs::create_dir(&neighbor).unwrap();
    let file = root.join("source files/game.txt");
    std::fs::write(&file, "rook").unwrap();
    let cmd = format!("Get-ChildItem '{}' -Force | Select-Object Mode, Length, Name | Format-Table -AutoSize", root.display());
    let run = |cmd: &str| call("run_command", json!({"command":cmd}));
    let mut t = T::new(vec![
        run(&cmd),
        call("list_files",json!({"path":root})),
        call("read_file",json!({"path":file})),
        call("search_text",json!({"path":root, "pattern":"rook"})),
        run(&format!("Get-Content '{}' -Raw", file.display())),
        run(&format!("Test-Path '{}'", file.display())),
        call("write_file",json!({"path":file, "content":"gone"})),
        call("edit_file",json!({"path":file, "find":"rook", "replace":"rook!"})),
        run(&format!("Get-Content '{}'; Remove-Item '{}'", file.display(),file.display())),
        call("list_files",json!({"path":root.join("../ChessCoach-other")})),
        text("done"),
        call("read_file",json!({"path":file})), text("again"),
        call("list_files",json!({"path":root})), text("after revoke"),
    ], |_| {}).await;
    t.e.set_mode(t.chat, ApprovalMode::Smart);
    t.send("check");
    let ask = next_question(&mut t,0).await;
    assert_eq!(ask.kind,"read");
    assert_eq!(ask.detail, cmd);
    let folder = ask.read_folder.unwrap();
    assert_eq!(std::path::Path::new(&folder),root);
    assert!(t.tools().is_empty());
    t.e.answer(t.chat,ask.id,serde_json::from_str(r#"{"choice":"session_read"}"#).unwrap());
    let danger = next_question(&mut t,ask.id).await;
    assert_eq!(danger.kind,"command");
    assert!(danger.read_folder.is_none() && danger.always.is_none());
    assert!(danger.detail.contains("Remove-Item"));
    t.e.answer(t.chat,danger.id,Decision::Deny {reason:String::new()});
    let outside = next_question(&mut t,danger.id).await;
    assert_eq!(outside.read_folder.as_deref(),neighbor.to_str());
    t.e.answer(t.chat,outside.id,Decision::Deny {reason:String::new()});
    assert_eq!(t.done().await,"done");
    let results = t.tools();
    assert!(results[..6].iter().all(|(ok,_)| *ok), "{results:?}");
    assert!(results[0].1.contains("source files") && results[1].1.contains("game.txt"));
    assert!(results[2..5].iter().all(|(_,text)| text.contains("rook")));
    assert!(results[6..].iter().all(|(ok,_)| !ok));
    assert_eq!(std::fs::read_to_string(&file).unwrap(),"rook");
    assert!(t.e.store.allows().unwrap().is_empty());
    let other = t.e.new_chat(t.dir.path().to_str().unwrap(), &NewMessage::default()).unwrap();
    t.e.set_mode(other, ApprovalMode::Smart);
    assert!(t.e.read_folders(other).is_empty());
    t.send("another message");
    assert_eq!(t.done().await,"done");
    assert!(t.tools().last().unwrap().1.contains("rook"));
    t.e.revoke_read(t.chat,&folder);
    t.send("repeat");
    let again = next_question(&mut t,outside.id).await;
    assert_eq!(again.read_folder,Some(folder));
    t.e.answer(t.chat,again.id,Decision::Deny { reason:String::new() });
    t.done().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn smart_folder_once_denial_and_expiry() {
    let d = tempfile::tempdir().unwrap();
    let file = d.path().join("info.txt");
    std::fs::write(&file,"hello").unwrap();
    let read = call("read_file",json!({"path":file}));
    let mut t = T::new(vec![
        read.clone(), call("list_files",json!({"path":d.path()})), read.clone(), text("ok"),
        read, text("end"),
    ], |_| {}).await;
    t.e.set_mode(t.chat,ApprovalMode::Smart);
    t.send("inspect");
    let mut last = 0;
    for decision in [Decision::Allow, Decision::Deny {reason:String::new()}, Decision::SessionRead] {
        let ask = next_question(&mut t,last).await;
        last = ask.id;
        assert_eq!(ask.read_folder.as_deref(),d.path().to_str());
        assert!(t.e.read_folders(t.chat).is_empty());
        t.e.answer(t.chat,ask.id,decision);
    }
    t.done().await;
    assert_eq!(t.e.read_folders(t.chat).len(),1);
    t.e.set_mode(t.chat,ApprovalMode::Ask);
    t.e.set_mode(t.chat,ApprovalMode::Smart);
    assert!(t.e.read_folders(t.chat).is_empty());
    t.send("again");
    let ask = next_question(&mut t,last).await;
    t.e.answer(t.chat,ask.id,Decision::SessionRead);
    t.done().await;
    t.e.clear_modes();
    assert!(t.e.read_folders(t.chat).is_empty());
    assert_eq!(t.tools().iter().map(|(ok,_)| *ok).collect::<Vec<_>>(),[true,false,true,true]);
}

#[tokio::test(flavor = "multi_thread")]
async fn smart_folder_does_not_follow_junctions_out_of_the_grant() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().join("public");
    let private = d.path().join("private");
    std::fs::create_dir(&root).unwrap();
    std::fs::create_dir(&private).unwrap();
    std::fs::write(private.join("secret.txt"), "hidden").unwrap();
    let link = root.join("link");
    assert!(std::process::Command::new("cmd").args(["/C","mklink","/J"]).arg(&link).arg(&private).output().unwrap().status.success());
    let mut t = T::new(vec![
        call("list_files",json!({"path":root})),
        call("search_text",json!({"path":root,"pattern":"hidden"})),
        call("read_file",json!({"path":link.join("secret.txt")})),
        text("end"),
    ], |_| {}).await;
    t.e.set_mode(t.chat,ApprovalMode::Smart);
    t.send("inspect");
    let ask = next_question(&mut t,0).await;
    t.e.answer(t.chat,ask.id,Decision::SessionRead);
    let second = next_question(&mut t,ask.id).await;
    assert_eq!(second.read_folder.as_deref(), private.to_str());
    t.e.answer(t.chat,second.id,Decision::Deny {reason:String::new()});
    t.done().await;
    assert!(t.tools().iter().all(|(_,s)| !s.contains("hidden") && !s.contains("secret.txt")));
}

#[tokio::test(flavor = "multi_thread")]
async fn smart_auto_inspects_and_adds_then_asks_before_replacing_or_erasing() {
    let mut t = T::new(vec![
        call("run_command", json!({"command": "Get-ChildItem -Force | Select-Object Mode, Length, Name | Format-Table -AutoSize"})),
        call("run_command", json!({"command": "Get-Content 'a.txt' -Raw"})),
        call("write_file", json!({"path":"src/new.rs","content":"fn main() {}"})),
        call("edit_file", json!({"path":"a.txt","find":"one","replace":"one more"})),
        edit(),
        call("write_file", json!({"path":"a.txt","content":""})),
        call("edit_file", json!({"path":"a.txt","find":"more","replace":""})),
        call("write_file", json!({"path":"package.json","content":"{}"})),
        text("ok")
    ], |_| {}).await;
    assert_eq!(t.e.mode(t.chat), ApprovalMode::Smart);
    t.e.set_mode(t.chat, ApprovalMode::Smart);
    let other = t.e.new_chat(t.dir.path().to_str().unwrap(), &NewMessage::default()).unwrap();
    assert_eq!(t.e.mode(other), ApprovalMode::Smart);
    t.send("go");
    let mut last = 0;
    for path in ["a.txt","a.txt","a.txt","package.json"] {
        let ask = loop { let a = t.ask().await; if a.id != last { break a; } };
        assert_eq!((ask.kind,ask.detail.as_str()), ("edit",path));
        assert!(ask.always.is_none());
        assert_eq!(t.file("a.txt").as_deref(), Some("one more\n"));
        last = ask.id;
        t.e.answer(t.chat, ask.id, Decision::Deny { reason: String::new() });
    }
    assert_eq!(t.done().await, "done");
    let tools = t.tools();
    assert!(tools[0].1.contains("a.txt") && tools[1].1.contains("one"));
    assert!(tools[..4].iter().all(|(ok,_)| *ok));
    assert!(tools[4..].iter().all(|(ok,_)| !ok));
    assert_eq!(t.file("package.json"), None);
    assert_eq!(t.file("src/new.rs").as_deref(), Some("fn main() {}"));
    let task = t.e.store.items(t.chat).unwrap()[0].id;
    t.e.undo(t.chat,task,false).unwrap();
    assert_eq!(t.file("a.txt").as_deref(),Some("one\n"));
    assert_eq!(t.file("src/new.rs"),None);
}

#[tokio::test(flavor = "multi_thread")]
async fn smart_auto_approving_one_action_does_not_weaken_later_checks() {
    let cmd = call("run_command", json!({"command":"Write-Output 'once'"}));
    let mut t = T::new(vec![cmd.clone(), cmd, edit(), text("ok")], |_| {}).await;
    t.e.set_mode(t.chat, ApprovalMode::Smart);
    t.send("go");
    let first = t.ask().await;
    assert!(first.always.is_none());
    // Even a stale client sending Always must only grant the action on screen.
    t.e.answer(t.chat, first.id, Decision::Always);
    let next = loop { let a = t.ask().await; if a.id != first.id { break a; } };
    assert_eq!(next.kind, "command");
    t.e.answer(t.chat, next.id, Decision::Deny { reason: String::new() });
    let change = loop { let a = t.ask().await; if a.id != next.id { break a; } };
    assert_eq!(change.kind, "edit");
    t.e.answer(t.chat, change.id, Decision::Always);
    assert_eq!(t.done().await, "done");
    assert!(t.e.store.allows().unwrap().is_empty());
    assert_eq!(t.e.mode(t.chat), ApprovalMode::Smart);
    assert_eq!(t.file("a.txt").as_deref(), Some("two\n"));
    assert_eq!(t.tools().iter().map(|x| x.0).collect::<Vec<_>>(), [true, false, true]);
}

#[tokio::test(flavor = "multi_thread")]
async fn smart_auto_requires_one_time_consent_even_with_saved_rules() {
    let commands = ["Remove-Item a.txt", "npm install --help", "Get-Content a.txt; Remove-Item a.txt", "cargo test --help", "git push --help", "Get-Content ../other.txt", "Get-Location"];
    let mut script: Vec<_> = commands.iter().map(|cmd| call("run_command",json!({"command":cmd, "background":*cmd=="Get-Location"}))).collect();
    script.push(text("ok"));
    let mut t = T::new(script, |_| {}).await;
    let folder = t.e.chat(t.chat).unwrap().folder;
    t.e.store.allow(&folder,"command",commands[0]).unwrap();
    t.e.set_mode(t.chat, ApprovalMode::Smart);
    t.send("go");
    let mut last = 0;
    for cmd in commands {
        let ask = loop { let a = t.ask().await; if a.id != last { break a; } };
        assert_eq!(ask.detail, cmd);
        assert!(ask.always.is_none());
        last = ask.id;
        t.e.answer(t.chat, ask.id, Decision::Deny { reason: String::new() });
    }
    assert_eq!(t.done().await, "done");
    assert!(t.tools().iter().all(|(ok,_)| !ok));
    assert_eq!(t.file("a.txt").as_deref(), Some("one\n"));
    assert_eq!(t.e.store.allows().unwrap().len(),1);
}

#[tokio::test(flavor = "multi_thread")]
async fn edit_needs_approval_then_undo_restores() {
    let mut t = T::new(vec![edit(), call("write_file", json!({"path": "new/b.txt", "content": "b"})), text("Done")], |_| {}).await;
    t.e.set_mode(t.chat, ApprovalMode::Ask);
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
    t.e.set_mode(t.chat, ApprovalMode::Edits);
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
    t.e.set_mode(t.chat, ApprovalMode::Ask);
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
    t.e.set_mode(t.chat, ApprovalMode::Smart);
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
    s.providers.push(Provider { id: "other".into(), name: "Other".into(), base: "http://x".into(), kind: ProviderKind::Api });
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

#[tokio::test(flavor = "multi_thread")]
async fn full_access_is_explicit_local_to_one_chat_and_leaves_no_grants() {
    let dir = tempfile::tempdir().unwrap();
    let outside = dir.path().join("outside.txt");
    std::fs::write(&outside, "external sample").unwrap();
    let mut t = T::new(vec![
        call("read_file", json!({"path":outside})), edit(),
        call("run_command", json!({"command":"Write-Output 'local command'"})),
        text("done"),
    ], |_| {}).await;
    assert_eq!(t.e.mode(t.chat), ApprovalMode::Smart);
    t.e.set_mode(t.chat, ApprovalMode::Full);
    t.send("test access");
    assert_eq!(t.done().await, "done");
    assert_eq!(t.tools().len(), 3);
    assert!(t.tools().iter().all(|(ok,_)| *ok));
    assert!(t.tools()[0].1.contains("external sample"));
    assert!(t.tools()[2].1.contains("local command"));
    assert_eq!(t.file("a.txt").unwrap(), "two\n");
    assert!(t.e.read_folders(t.chat).is_empty());
    assert!(t.e.store.allows().unwrap().is_empty());
    let other = t.e.new_chat(t.dir.path().to_str().unwrap(), &NewMessage::default()).unwrap();
    assert_eq!(t.e.mode(other), ApprovalMode::Smart);
    t.e.clear_modes();
    assert_eq!(t.e.mode(t.chat), ApprovalMode::Smart);
    let mut prefs = t.e.store.settings();
    prefs.ask_by_default = true;
    t.e.store.put("app", &prefs).unwrap();
    assert_eq!(t.e.mode(t.chat), ApprovalMode::Smart);
    t.e.clear_modes();
    assert_eq!(t.e.mode(t.chat), ApprovalMode::Ask);
}

#[tokio::test(flavor = "multi_thread")]
async fn full_access_respects_plan_and_explicit_downgrade() {
    let mut t = T::new(vec![edit(), call("run_command", json!({"command":"Write-Output blocked"})), text("Plan"),
        edit(), text("declined")], |_| {}).await;
    t.e.set_mode(t.chat, ApprovalMode::Full);
    t.e.send(t.chat, NewMessage { text: "go".into(), plan: true, ..Default::default() }).unwrap();
    assert_eq!(t.done().await, "done");
    assert!(t.tools().iter().all(|(ok,why)| !ok && why.contains("read-only")));
    t.e.set_mode(t.chat, ApprovalMode::Smart);
    t.send("try");
    let ask = t.ask().await;
    assert_eq!(ask.kind, "edit");
    t.e.answer(t.chat, ask.id, Decision::Deny { reason: String::new() });
    assert_eq!(t.done().await, "done");
    assert_eq!(t.file("a.txt").unwrap(), "one\n");
}
