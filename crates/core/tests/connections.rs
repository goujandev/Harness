//! Isolated compatibility, routing, billing and privacy checks. No external API.
mod common;
use common::{T, call, text};
use harness_core::{agent::Engine, model::*, store::Store};
use serde_json::{Value, json};
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

#[test]
fn legacy_settings_and_history_keep_their_ids_and_defaults() {
    let mut s: Settings = serde_json::from_value(json!({
        "providers":[{"id":"codex","name":"My API","base":"http://legacy.local/v1"}],
        "models":[{"provider":"codex","id":"legacy-id","price_in":0.2,"label":"Renamed","efforts":["low"]}],
        "model":"legacy-id"
    })).unwrap();
    s.include_cli();
    s.include_cli();
    assert_eq!(s.providers.len(), 3);
    assert_eq!(s.providers[0].kind, ProviderKind::Api);
    assert_ne!(s.providers[1].id, "codex");
    assert_eq!(s.providers[1].kind, ProviderKind::Codex);
    assert_eq!(s.models[0].remote(), "legacy-id");
    assert!(s.models[0].enabled && s.models[0].priced());
    assert_eq!(s.models[0].reasoning, "effort");
    assert_eq!(s.appearance, Value::Null);
    let usage: UsageSummary = serde_json::from_value(json!({"prompt":100,"known":true})).unwrap();
    assert!(usage.providers.is_empty());
    let mut update = s.clone();
    update.models[0].label = "Anything".into();
    assert!(update.validate_update(&s).is_ok());
    let old: Item = serde_json::from_value(json!({
        "kind":"assistant","text":"ok","reasoning":"private","think_ms":42,"calls":[]
    })).unwrap();
    assert!(matches!(old, Item::Assistant { elapsed_ms:0,.. }));
}

#[test]
fn omitted_quota_events_preserve_only_unexpired_windows() {
    let mut reading = LimitSnapshot::default();
    let now = harness_core::store::now();
    let weekly = Limit { label:"Weekly".into(),remaining_percent:75.,resets_at:Some(now + 60_000),measured_at:Some(now - 20_000) };
    let expired = Limit { label:"5h".into(),remaining_percent:12.,resets_at:Some(now - 1),measured_at:None };
    assert!(reading.current().is_none());
    reading.update(&[expired,weekly.clone()]);
    reading.update(&[]);
    assert_eq!(reading.current().unwrap(), std::slice::from_ref(&weekly));
    let next = Limit { remaining_percent:69., measured_at:None, ..weekly };
    reading.update(std::slice::from_ref(&next));
    let actual = reading.current().unwrap();
    assert_eq!(actual[0].remaining_percent, 69.);
    assert!(actual[0].measured_at.is_some_and(|at| at >= now));
    reading.update(&[Limit { measured_at:Some(now - 65_000), ..next }]);
    assert!(reading.current().is_none());
    reading.update(&[Limit { resets_at:Some(now),..Default::default() }]);
    assert!(reading.current().is_none());
}

#[test]
fn unsupported_chat_effort_matches_the_picker_fallback() {
    let mut model = Model { efforts: vec!["low".into(), "medium".into(), "high".into()],..Default::default() };
    assert_eq!(model.effort_for("low"), "low");
    assert_eq!(model.effort_for("xhigh"), "high");
    model.efforts.pop();
    assert_eq!(model.effort_for("max"), "medium");
    model.efforts.pop();
    assert_eq!(model.effort_for("high"), "low");
    model.reasoning = "thinking".into();
    model.efforts = vec!["off".into(), "on".into()];
    assert_eq!(model.effort_for("high"), "on");
    assert_eq!(model.effort_for("off"), "off");
    model.reasoning = "none".into();
    assert_eq!(model.effort_for("on"), "");
}

#[tokio::test]
async fn effort_changes_apply_to_the_next_request_of_the_same_task() {
    let mut t = T::new(vec![call("edit_file",json!({"path":"a.txt","find":"one","replace":"two"})),text("Done")], |_| {}).await;
    let model = t.e.chat(t.chat).unwrap().model;
    t.send("Edit");
    let ask = t.ask().await;
    t.e.store.set_model(t.chat,&model,"low").unwrap();
    t.e.answer(t.chat,ask.id,Decision::Allow);
    assert_eq!(t.done().await, "done");
    let requests = t.requests();
    assert_eq!(requests[0]["reasoning_effort"], "high");
    assert_eq!(requests[1]["reasoning_effort"], "low");
    assert_eq!(requests[0]["model"], requests[1]["model"]);
    assert_eq!(t.e.usage(t.chat).providers, ["near"]);
}

#[tokio::test]
async fn vision_charge_and_main_charge_identify_both_connections_once() {
    let (main_url,log) = common::api(vec![text("Done")]).await;
    let (vision_url,vision_log) = common::api(vec![text("An image")]).await;
    let store = Store::memory().unwrap();
    let mut s = Settings::default();
    s.providers[0].base = main_url;
    s.providers.push(Provider { id:"vision".into(),name:"Image service".into(),kind:ProviderKind::Api,base:vision_url });
    s.models[0].images = false;
    s.models[1].provider = "vision".into();
    s.vision_model = Some(s.models[1].id.clone());
    store.put("app", &s).unwrap();
    let image = store.add_image(&harness_core::images::Image {
        mime:"image/png".into(), w:1, h:1, bytes:vec![0,1,2], parts:vec![],
    }).unwrap();
    let (tx,rx) = tokio::sync::mpsc::unbounded_channel();
    let e = Engine::new(store, Arc::new(move |event| { let _ = tx.send(event); }),
        Arc::new(|key| matches!(key, "near-api-key" | "provider-vision").then(|| "fixture".into())));
    let dir = tempfile::tempdir().unwrap();
    let msg = NewMessage { text:"Describe these".into(), images:vec![image.clone(),image],..Default::default() };
    let chat = e.new_chat(dir.path().to_str().unwrap(),&msg).unwrap();
    let mut t = T { e,rx,dir,log,chat };
    t.e.send(chat,msg).unwrap();
    assert_eq!(t.done().await,"done");
    assert_eq!(vision_log.lock().unwrap().len(),2);
    assert_eq!(t.requests().len(),1);
    let report = t.e.usage(chat);
    assert_eq!(report.providers,["near","vision"]);
    assert_eq!((report.prompt,report.completion),(3000,300));
    assert_eq!(t.e.chat(chat).unwrap().context,1100);
    assert!((t.e.chat(chat).unwrap().cost - 0.00126).abs() < 1e-10);
}

#[test]
fn private_models_use_catalog_mappings_and_reuse_saved_routes_offline() {
    let store = Store::memory().unwrap();
    let mut s = Settings::default();
    s.models[0].enabled = false;
    s.models[0].label = "Custom name".into();
    s.providers.push(Provider { id:"kimi".into(), name:"Private".into(), base:"https://api.moonshot.cn/v1".into(), kind:ProviderKind::Api });
    store.put("app", &s).unwrap();
    let e = Engine::new(store, Arc::new(|_| {}), Arc::new(|_| panic!("Manual models do not require a key")));
    let existing = e.manual_model("near",s.models[0].remote()).unwrap();
    assert!(existing.enabled);
    assert_eq!(existing.id, s.models[0].id);
    assert_eq!(existing.label, "Custom name");
    let m = e.manual_model("kimi"," kimi-k2.6 ").unwrap();
    assert_eq!(m.remote(), "kimi-k2.6");
    assert_eq!(m.reasoning, "thinking");
    assert_eq!(m.efforts, ["off","on"]);
    assert!(e.manual_model("claude", "my-exact-id").unwrap().images);
    assert!(e.manual_model("codex", "--help").is_err());
}

#[test]
fn settings_cannot_retarget_keys_or_history() {
    let s = Settings::default();
    let mut update = s.clone();
    update.providers[0].base = "https://elsewhere.test/v1".into();
    assert!(update.validate_update(&s).is_err());
    let mut update = s.clone();
    update.models[0].provider = "codex".into();
    assert!(update.validate_update(&s).is_err());
    let mut update = s.clone();
    update.models[0].remote_id = "another-model".into();
    assert!(update.validate_update(&s).is_err());
    let mut update = s.clone();
    update.models.push(s.models[0].clone());
    assert!(update.validate_update(&s).is_err());
    for (url, accepted) in [
        ("https://api.example.test/v1", true), ("http://127.0.0.1:8080/v1", true),
        ("http://[::1]:8080/v1", true), ("http://example.test/v1", false),
        ("http://192.168.1.20:8080/v1", false),
        ("https://key@example.test/v1", false), ("https://example.test/v1?key=x", false),
        ("file:///tmp/x", false),
    ] {
        let mut update = s.clone();
        update.providers.push(Provider { id:"other".into(), name:"Other".into(), base:url.into(), kind:ProviderKind::Api });
        assert_eq!(update.validate_update(&s).is_ok(), accepted, "{url}");
    }
}

async fn catalog(response: String) -> Result<Discovery, String> {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut s = Settings::default();
    s.providers[0].base = format!("http://{}/v1/", listener.local_addr().unwrap());
    let store = Store::memory().unwrap();
    store.put("app", &s).unwrap();
    let e = Engine::new(store, Arc::new(|_| {}), Arc::new(|k| {
        assert_eq!(k, "near-api-key");
        Some("fixture-key".into())
    }));
    let serve = tokio::spawn(async move {
        let (mut client, _) = listener.accept().await.unwrap();
        let mut b = [0; 4096];
        let n = client.read(&mut b).await.unwrap();
        let request = String::from_utf8_lossy(&b[..n]).to_ascii_lowercase();
        assert!(request.starts_with("get /v1/models "));
        assert!(request.contains("authorization: bearer fixture-key"));
        client.write_all(response.as_bytes()).await.unwrap();
        client.shutdown().await.unwrap();
    });
    let result = e.discover("near").await;
    serve.await.unwrap();
    result
}

#[tokio::test]
async fn api_catalog_is_opt_in_and_does_not_follow_redirects() {
    let body = json!({"data":[{"id":"exact/id","name":"Hello","context_length":4096,
        "owned_by":"moonshot","reasoning_efforts":["low","high"],"input_modalities":["image"]}]});
    let data = catalog(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n{body}")).await.unwrap();
    let m = &data.models[0];
    assert_eq!(m.remote(), "exact/id");
    assert_eq!(m.provider, "near");
    assert_eq!(m.label, "Hello");
    assert_eq!(m.owner, "moonshot");
    assert_eq!(m.context, 4096);
    assert!(m.images && !m.enabled && !m.priced());
    assert_eq!(m.efforts, ["low","high"]);
    let err = catalog("HTTP/1.1 307 Temporary Redirect\r\nLocation: http://127.0.0.1:1/\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".into()).await.unwrap_err();
    assert!(err.contains("307"));
    let err = catalog("HTTP/1.1 401 Unauthorized\r\nConnection: close\r\n\r\nfixture-key".into()).await.unwrap_err();
    assert!(!err.contains("fixture-key"));
}

#[tokio::test]
async fn remote_ids_and_reasoning_are_independent_of_labels_and_local_keys() {
    for mode in ["effort", "thinking", "none"] {
        let mut t = T::new(vec![text("Done")], |s| {
            let m = &mut s.models[0];
            m.remote_id = "remote/model".into();
            m.label = "My model".into();
            m.reasoning = mode.into();
            if mode == "thinking" { m.efforts = vec!["off".into(),"on".into()]; s.effort = "on".into(); }
        }).await;
        t.send("Hello");
        assert_eq!(t.done().await, "done");
        let body = &t.requests()[0];
        assert_eq!(body["model"], "remote/model");
        assert_eq!(body.get("reasoning_effort").is_some(), mode == "effort");
        assert_eq!(body.get("thinking").is_some(), mode == "thinking");
        if mode == "thinking" { assert_eq!(body["thinking"]["type"], "enabled"); }
    }
}

#[tokio::test]
async fn hidden_models_remain_routable_only_for_existing_chats() {
    let mut t = T::new(vec![text("Done")], |_| {}).await;
    let mut s = t.e.store.settings();
    s.models[0].enabled = false;
    t.e.store.put("app",&s).unwrap();
    let folder = t.dir.path().to_str().unwrap();
    let msg = NewMessage::default();
    assert!(t.e.new_chat(folder, &msg).is_err());
    let id = t.e.new_chat_for(folder, &msg, Some(&s.models[1].id), Some("low")).unwrap();
    let c = t.e.chat(id).unwrap();
    assert_eq!(c.model, s.models[1].id);
    assert_eq!(c.effort, "low");
    t.send("Continue");
    assert_eq!(t.done().await, "done");
    assert_eq!(t.requests()[0]["model"], s.models[0].remote());
}

#[tokio::test]
async fn unavailable_model_cannot_redirect_history_to_a_paid_default() {
    let mut t = T::new(vec![text("wrong connection")], |_| {}).await;
    t.e.store.set_model(t.chat, "missing-model", "").unwrap();
    t.send("Please continue.");
    assert_eq!(t.done().await, "error");
    assert!(t.requests().is_empty());
    assert!(t.e.store.items(t.chat).unwrap().iter().any(|r| matches!(r.item, Item::User { .. })));
}

#[tokio::test]
async fn subscriptions_do_not_use_the_paid_image_fallback() {
    let t = T::new(vec![text("wrong connection")], |s| {
        s.vision_model = Some(s.models[1].id.clone());
        s.models[0].provider = "codex".into();
        s.models[0].images = false;
    }).await;
    let err = t.e.send(t.chat, NewMessage { images:vec!["img".into()],..Default::default() }).unwrap_err();
    assert!(err.contains("subscription"));
    assert!(t.requests().is_empty());
}

#[tokio::test]
async fn approval_time_and_usage_accumulate_while_reasoning_stays_private() {
    let mut t = T::new(vec![call("edit_file",json!({"path":"a.txt","find":"one","replace":"two"})),text("Done")], |_| {}).await;
    t.send("Change a.txt");
    let mut approved = false;
    loop {
        let event = t.next().await;
        assert!(!serde_json::to_string(&event).unwrap().contains("I should look at this carefully"));
        if let Event::State { live,.. } = &event
            && let Some(ask) = live.asks.first() && !approved {
            tokio::time::sleep(std::time::Duration::from_millis(40)).await;
            t.e.answer(t.chat, ask.id, Decision::Allow);
            approved = true;
        }
        if let Event::Done { outcome,.. } = event { assert_eq!(outcome,"done"); break; }
    }
    assert!(approved);
    let rows = t.e.store.items(t.chat).unwrap();
    assert!(matches!(rows.last().unwrap().item, Item::Assistant { elapsed_ms:40..,.. }));
    for row in rows {
        assert!(!row.view().to_string().contains("I should look at this carefully"));
        assert!(!serde_json::to_string(&row.public()).unwrap().contains("I should look at this carefully"));
    }
    let report = t.e.usage(t.chat);
    assert!(report.known && !report.estimated);
    assert!(report.missing_cache && !report.missing_price && !report.missing_context);
    assert_eq!((report.prompt,report.cached,report.completion),(2000,0,200));
    let chat = t.e.chat(t.chat).unwrap();
    assert_eq!(chat.context,1100);
    assert!((chat.cost - 0.00084).abs() < 1e-10);
    t.e.delete_chat(t.chat).unwrap();
    assert!(!t.e.usage(t.chat).known);
}

#[tokio::test]
async fn attaching_a_price_later_does_not_invent_a_zero_bill() {
    let mut t = T::new(vec![text("First"), text("Second")], |s| s.models[0].priced = Some(false)).await;
    t.send("unpriced");
    assert_eq!(t.done().await, "done");
    assert!(t.e.usage(t.chat).missing_price);
    assert_eq!(t.e.chat(t.chat).unwrap().cost, 0.);
    let mut s = t.e.store.settings();
    s.models[0].priced = Some(true);
    t.e.store.put("app", &s).unwrap();
    t.send("priced");
    assert_eq!(t.done().await, "done");
    let report = t.e.usage(t.chat);
    assert!(report.missing_price && report.known);
    assert_eq!(report.prompt, 2000);
    assert!((t.e.chat(t.chat).unwrap().cost - 0.00042).abs() < 1e-10);
}

#[tokio::test]
async fn plan_advertises_only_read_tools_even_when_edits_are_automatic() {
    let mut t = T::new(vec![call("write_file",json!({"path":"new.txt","content":"bad"})),text("The plan")], |_| {}).await;
    t.e.set_mode(t.chat,ApprovalMode::Edits);
    t.e.send(t.chat,NewMessage { text:"Plan this".into(),plan:true,..Default::default() }).unwrap();
    assert_eq!(t.done().await,"done");
    assert!(t.file("new.txt").is_none());
    assert!(!t.tools()[0].0);
    for req in t.requests() {
        for entry in req["tools"].as_array().unwrap() {
            assert!(harness_core::prompt::plan_tool(entry["function"]["name"].as_str().unwrap()));
        }
    }
}

#[tokio::test]
async fn invalid_video_or_silent_video_for_text_only_model_never_calls_provider() {
    let t = T::new(vec![], |s| s.models[0].images = false).await;
    let mut msg = NewMessage { videos: vec![Video {
        id:"private-playback-key".into(), name:"screen.mp4".into(), duration:13.0,
        transcript:"   ".into(), frames:vec![Frame { id:"frame".into(), seconds:7.0 }],
    }], ..Default::default() };
    assert!(t.e.send(t.chat, msg.clone()).unwrap_err().contains("No speech"));
    msg.videos[0].transcript = "Hi".into();
    for seconds in [f64::NAN, f64::INFINITY, -0.5, 14.] {
        msg.videos[0].frames[0].seconds = seconds;
        assert!(t.e.send(t.chat, msg.clone()).is_err());
    }
    msg.videos[0].frames[0].seconds = 0.;
    for duration in [f64::NAN, f64::INFINITY, 0., 3601.] {
        msg.videos[0].duration = duration;
        assert!(t.e.send(t.chat, msg.clone()).is_err());
    }
    assert!(t.requests().is_empty());
}

#[tokio::test]
async fn video_samples_follow_the_selected_model_without_a_second_provider() {
    for vision in [false, true] {
        let mut t = T::new(vec![text("Done")], |s| s.models[0].images = vision).await;
        let id = t.e.store.add_image(&harness_core::images::Image {
            mime:"image/jpeg".into(), w:1, h:1, bytes:vec![0,1,2], parts:vec![],
        }).unwrap();
        let msg = NewMessage { videos: vec![Video {
            id:"private-playback-key".into(), name:"screen.mp4".into(), duration:61.5,
            transcript:"[00:00] fix the controls".into(), frames:vec![Frame { id, seconds:17.5 }],
        }], ..Default::default() };
        t.e.send(t.chat, msg).unwrap();
        assert_eq!(t.done().await, "done");
        let requests = t.requests();
        assert_eq!(requests.len(), 1);
        let wire = requests[0].to_string();
        assert!(!wire.contains("private-playback-key"));
        assert!(wire.contains("fix the controls"));
        assert!(wire.contains("screen.mp4"));
        assert_eq!(wire.contains("data:image/jpeg;base64,AAEC"), vision);
        assert_eq!(wire.contains("17.5 seconds"), vision);
        assert_eq!(wire.contains("No visual input from this video"), !vision);
    }
}
