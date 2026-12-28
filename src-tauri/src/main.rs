#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! A thin bridge: every command forwards to the engine in harness-core.
use harness_core::{agent::{self, Engine}, files, git, images, mcp, model::*, paths::Sandbox, secrets, store::Store};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, atomic::{AtomicBool, Ordering}};
use tauri::{AppHandle, Manager, State, ipc::{Channel, InvokeBody, Request}};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_opener::OpenerExt;

type Eng<'a> = State<'a, Arc<Engine>>;
type R<T> = Result<T, String>;
#[derive(Default)]
struct Ui { channel: Mutex<Option<Channel<Event>>>, focused: AtomicBool }

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> R<T> + Send + 'static) -> R<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|_| "Something went wrong.".to_string())?
}

#[tauri::command]
async fn boot(app: AppHandle, e: Eng<'_>, ui: State<'_, Arc<Ui>>, events: Channel<Event>) -> R<Value> {
    *ui.channel.lock().unwrap() = Some(events);
    let e = e.inner().clone();
    let version = app.package_info().version.to_string();
    blocking(move || {
        let s = e.store.settings();
        Ok(json!({"version": version, "folders": e.store.folders()?, "chats": e.chats()?, "keys": keys(&s), "settings": s, "procs": e.procs.info(), "mcp": servers(&e)}))
    }).await
}
/// Which secrets exist. Values never reach the UI.
fn keys(s: &Settings) -> Value {
    let mut m = serde_json::Map::new();
    for p in &s.providers { let k = agent::key_name(&p.id); m.insert(k.clone(), secrets::get(&k).is_some().into()); }
    for k in ["search-brave", "search-tavily", "github-token"] { m.insert(k.into(), secrets::get(k).is_some().into()); }
    m.into()
}
#[tauri::command]
fn show(app: AppHandle) { if let Some(w) = app.get_webview_window("main") { let _ = w.show(); let _ = w.set_focus(); } }
#[tauri::command]
async fn set_key(e: Eng<'_>, name: String, value: String) -> R<Value> {
    if value.trim().is_empty() { secrets::delete(&name) } else { secrets::set(&name, value.trim())? }
    Ok(keys(&e.store.settings()))
}
#[tauri::command]
async fn save_settings(e: Eng<'_>, settings: Settings) -> R<Value> { e.store.put("app", &settings)?; Ok(keys(&settings)) }

#[tauri::command]
async fn pick_folder(app: AppHandle, e: Eng<'_>) -> R<Option<String>> {
    let Some(p) = blocking(move || Ok(app.dialog().file().blocking_pick_folder())).await? else { return Ok(None) };
    open_folder(e, p.to_string()).await.map(Some)
}
#[tauri::command]
async fn open_folder(e: Eng<'_>, path: String) -> R<String> {
    let root = Sandbox::new(Path::new(&path))?.root().to_string_lossy().into_owned();
    e.store.touch_folder(&root)?;
    Ok(root)
}
#[tauri::command]
async fn forget_folder(e: Eng<'_>, path: String) -> R<()> {
    if e.chats()?.iter().any(|c| c.folder == path && c.running) { return Err("Stop the tasks in this folder first.".into()); }
    e.store.forget_folder(&path)
}
#[tauri::command]
async fn chat(e: Eng<'_>, id: i64) -> R<Value> {
    let e = e.inner().clone();
    // Read live state first: anything after it still arrives as an event.
    blocking(move || {
        let live = e.live(id);
        Ok(json!({"live": live, "chat": e.chat(id)?, "items": e.store.items(id)?.iter().map(Row::view).collect::<Vec<_>>(), "autoEdits": e.auto_edits(id)}))
    }).await
}
#[tauri::command]
async fn send(e: Eng<'_>, chat: Option<i64>, folder: String, msg: NewMessage, model: Option<String>, effort: Option<String>) -> R<i64> {
    let id = match chat { Some(c) => c, None => { let id = e.new_chat(&folder, &msg)?; if let (Some(m), Some(x)) = (model, effort) { e.store.set_model(id, &m, &x)?; } id } };
    if let Err(x) = e.send(id, msg) { if chat.is_none() { let _ = e.store.delete_chat(id); } return Err(x); }
    Ok(id)
}
#[tauri::command]
async fn stop(e: Eng<'_>, chat: i64) -> R<()> { e.stop(chat); Ok(()) }
#[tauri::command]
async fn answer(e: Eng<'_>, chat: i64, ask: u64, decision: Decision) -> R<()> { e.answer(chat, ask, decision); Ok(()) }
#[tauri::command]
async fn retry(e: Eng<'_>, chat: i64) -> R<()> { e.retry(chat) }
#[tauri::command]
async fn resend(e: Eng<'_>, chat: i64, item: i64, msg: NewMessage) -> R<()> { e.resend(chat, item, msg) }
#[tauri::command]
async fn branch(e: Eng<'_>, chat: i64, item: i64) -> R<i64> { e.store.branch(chat, item) }
#[tauri::command]
async fn rename(e: Eng<'_>, chat: i64, title: String) -> R<()> { e.store.rename(chat, title.trim()) }
#[tauri::command]
async fn delete_chat(e: Eng<'_>, chat: i64) -> R<()> { e.delete_chat(chat) }
#[tauri::command]
async fn search_chats(e: Eng<'_>, text: String) -> R<Vec<i64>> { let e = e.inner().clone(); blocking(move || e.store.search(&text)).await }
#[tauri::command]
async fn undo(e: Eng<'_>, chat: i64, task: i64, force: bool) -> R<Vec<String>> { let e = e.inner().clone(); blocking(move || e.undo(chat, task, force)).await }
#[tauri::command]
async fn set_auto_edits(e: Eng<'_>, chat: i64, on: bool) -> R<()> { e.set_auto_edits(chat, on); Ok(()) }
#[tauri::command]
async fn set_model(e: Eng<'_>, chat: i64, model: String, effort: String) -> R<()> { e.store.set_model(chat, &model, &effort) }
#[tauri::command]
async fn item(e: Eng<'_>, id: i64) -> R<Row> { e.store.item(id) }
#[tauri::command]
async fn live_reasoning(e: Eng<'_>, chat: i64) -> R<String> { Ok(e.live_reasoning(chat)) }

/// Raw image bytes from the clipboard.
#[tauri::command]
async fn add_image(e: Eng<'_>, request: Request<'_>) -> R<Value> {
    let InvokeBody::Raw(b) = request.body() else { return Err("No image data.".into()) };
    let (e, b) = (e.inner().clone(), b.clone());
    blocking(move || store_image(&e, &b)).await
}
fn store_image(e: &Engine, b: &[u8]) -> R<Value> {
    let i = images::prepare(b)?;
    Ok(json!({"id": e.store.add_image(&i)?, "w": i.w, "h": i.h}))
}
/// Files the user dropped or picked: images become images, text becomes read-only attachments.
#[tauri::command]
async fn add_paths(e: Eng<'_>, paths: Vec<String>) -> R<Vec<Value>> {
    let e = e.inner().clone();
    blocking(move || Ok(paths.iter().map(|p| read_path(&e, Path::new(p)).unwrap_or_else(|x| json!({"error": x}))).collect())).await
}
fn read_path(e: &Engine, p: &Path) -> R<Value> {
    let name = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
    if p.is_dir() { return Ok(json!({"folder": p})); }
    if std::fs::metadata(p).map_err(|_| format!("Could not open {name}."))?.len() > 40_000_000 { return Err(format!("{name} is too large.")); }
    let b = std::fs::read(p).map_err(|_| format!("Could not open {name}."))?;
    let ext = p.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    if matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif") { return Ok(json!({"image": store_image(e, &b)?})); }
    if files::is_binary(&b) { return Err(format!("{name} is not a text file or supported image.")); }
    if b.len() > 400_000 { return Err(format!("{name} is too large to attach. Put it in the project folder and mention it with @.")); }
    Ok(json!({"file": {"name": name, "text": String::from_utf8_lossy(&b)}}))
}
#[tauri::command]
async fn pick_files(app: AppHandle, e: Eng<'_>) -> R<Vec<Value>> {
    let Some(p) = blocking(move || Ok(app.dialog().file().blocking_pick_files())).await? else { return Ok(vec![]) };
    add_paths(e, p.into_iter().map(|x| x.to_string()).collect()).await
}
/// Attach a project file chosen with @.
#[tauri::command]
async fn add_project_file(e: Eng<'_>, folder: String, path: String) -> R<Value> {
    let e = e.inner().clone();
    blocking(move || {
        let mut v = read_path(&e, &Sandbox::new(Path::new(&folder))?.resolve(&path)?)?;
        if v["file"].is_object() { v["file"]["name"] = path.into(); }
        Ok(v)
    }).await
}
#[tauri::command]
async fn find_files(folder: String, query: String) -> R<Vec<String>> {
    blocking(move || {
        let sb = Sandbox::new(Path::new(&folder))?;
        let q = query.to_lowercase();
        let mut hits: Vec<(usize, String)> = files::all_files(&sb, 20_000).into_iter().filter_map(|f| {
            let l = f.to_lowercase();
            let name = l.rsplit('/').next().unwrap_or(&l);
            let rank = if q.is_empty() { 3 } else if name.starts_with(&q) { 0 } else if name.contains(&q) { 1 } else if l.contains(&q) { 2 } else { return None };
            Some((rank * 1000 + f.len(), f))
        }).collect();
        hits.sort();
        Ok(hits.into_iter().take(30).map(|h| h.1).collect())
    }).await
}

#[tauri::command]
async fn git_status(folder: String) -> R<git::Status> { Ok(git::status(Path::new(&folder)).await) }
#[tauri::command]
async fn git_diff(folder: String, path: String) -> R<files::Diff> { git::diff(Path::new(&folder), &path).await }
#[tauri::command]
async fn git_commit(folder: String, paths: Vec<String>, message: String) -> R<String> { git::commit(Path::new(&folder), &paths, &message).await }
#[tauri::command]
async fn suggest_commit(e: Eng<'_>, folder: String) -> R<String> { e.suggest_commit(&folder).await }

#[tauri::command]
async fn procs(e: Eng<'_>) -> R<Value> { Ok(json!(e.procs.info())) }
#[tauri::command]
async fn proc_output(e: Eng<'_>, id: u32) -> R<String> { e.procs.get(id).map(|p| p.text()).ok_or("That process is gone.".into()) }
#[tauri::command]
async fn proc_stop(e: Eng<'_>, id: u32) -> R<()> { if let Some(p) = e.procs.get(id) { p.stop() } Ok(()) }
#[tauri::command]
async fn procs_clear(e: Eng<'_>) -> R<()> { e.procs.clear_finished(); Ok(()) }

#[tauri::command]
async fn agents_get(folder: String) -> R<Option<String>> { Ok(agent::agents_md(&Sandbox::new(Path::new(&folder))?)) }
#[tauri::command]
async fn agents_set(folder: String, text: String) -> R<()> {
    let p = Sandbox::new(Path::new(&folder))?.resolve_write("AGENTS.md")?;
    std::fs::write(p, text).map_err(|e| format!("Could not save AGENTS.md: {e}"))
}
#[tauri::command]
async fn allows(e: Eng<'_>) -> R<Vec<(String, String, String)>> { e.store.allows() }
#[tauri::command]
async fn disallow(e: Eng<'_>, folder: String, kind: String, value: String) -> R<()> { e.store.disallow(&folder, &kind, &value) }

fn servers(e: &Engine) -> Value { json!({"servers": e.servers(), "info": e.mcp.info()}) }
#[tauri::command]
async fn mcp_list(e: Eng<'_>) -> R<Value> { Ok(servers(&e)) }
/// Values go straight to Credential Manager. A blank value keeps the one already saved.
fn keep_values(old: Option<&mcp::Server>, s: &mcp::Server, values: &BTreeMap<String, String>) -> R<()> {
    for n in s.env.iter().chain(&s.headers) { if let Some(v) = values.get(n).filter(|v| !v.is_empty()) { secrets::set(&s.secret(n), v)?; } }
    if let Some(o) = old { for n in o.env.iter().chain(&o.headers).filter(|n| !s.env.contains(n) && !s.headers.contains(n)) { secrets::delete(&o.secret(n)); } }
    Ok(())
}
#[tauri::command]
async fn mcp_save(e: Eng<'_>, server: mcp::Server, values: BTreeMap<String, String>) -> R<Value> {
    let old = e.servers().into_iter().find(|s| s.id == server.id);
    // Save switched off first, so it only starts once its values are in place.
    let on = server.on;
    let mut s = e.save_server(mcp::Server { on: false, ..server })?;
    keep_values(old.as_ref(), &s, &values)?;
    if on { s.on = true; e.save_server(s)?; }
    Ok(servers(&e))
}
#[tauri::command]
async fn mcp_paste(e: Eng<'_>, text: String, folder: Option<String>) -> R<Value> {
    for (mut s, values) in mcp::parse(&text)? {
        s.folder = folder.clone();
        let on = s.on;
        s.on = false;
        let mut s = e.save_server(s)?;
        keep_values(None, &s, &values)?;
        if on { s.on = true; e.save_server(s)?; }
    }
    Ok(servers(&e))
}
#[tauri::command]
async fn mcp_restart(e: Eng<'_>, id: String) -> R<()> { if let Some(s) = e.servers().iter().find(|s| s.id == id) { e.mcp.start(s); } Ok(()) }
#[tauri::command]
async fn mcp_remove(e: Eng<'_>, id: String) -> R<Value> {
    if let Some(s) = e.remove_server(&id)? { for n in s.env.iter().chain(&s.headers) { secrets::delete(&s.secret(n)); } }
    Ok(servers(&e))
}

#[tauri::command]
async fn export_backup(app: AppHandle, e: Eng<'_>) -> R<Option<String>> {
    let e = e.inner().clone();
    blocking(move || {
        let Some(p) = app.dialog().file().set_file_name("harness-backup.db").add_filter("Harness backup", &["db"]).blocking_save_file() else { return Ok(None) };
        let p = PathBuf::from(p.to_string());
        e.store.export(&p)?;
        Ok(Some(p.to_string_lossy().into_owned()))
    }).await
}
#[tauri::command]
async fn import_backup(app: AppHandle, e: Eng<'_>) -> R<bool> {
    if e.running() > 0 { return Err("Stop all tasks first.".into()); }
    let e = e.inner().clone();
    blocking(move || {
        let Some(p) = app.dialog().file().add_filter("Harness backup", &["db"]).blocking_pick_file() else { return Ok(false) };
        e.store.import(Path::new(&p.to_string()))?;
        Ok(true)
    }).await
}

/// Open a project file in the default editor. Scripts and programs open as text, so a click never runs them.
#[tauri::command]
async fn open_file(app: AppHandle, folder: String, path: String) -> R<()> {
    let p = Sandbox::new(Path::new(&folder))?.resolve(&path)?;
    if !p.exists() { return Err(format!("{path} does not exist.")); }
    if p.is_dir() { return app.opener().reveal_item_in_dir(&p).map_err(|e| e.to_string()); }
    let ext = p.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    let plain = ["png", "jpg", "jpeg", "webp", "gif", "svg", "pdf", "txt", "md", "json", "toml", "yaml", "yml", "rs", "ts", "tsx", "jsx", "svelte", "vue", "css", "scss", "c", "h", "cpp", "hpp", "cs", "go", "java", "kt", "lua", "luau", "swift", "xml", "ini", "log", "csv", "sql"];
    if plain.contains(&ext.as_str()) && app.opener().open_path(p.to_string_lossy(), None::<&str>).is_ok() { return Ok(()); }
    app.opener().open_path(p.to_string_lossy(), Some("notepad.exe")).map_err(|e| e.to_string())
}
#[tauri::command]
async fn open_url(app: AppHandle, url: String) -> R<()> {
    if !(url.starts_with("https://") || url.starts_with("http://")) { return Err("Only web links can be opened.".into()); }
    app.opener().open_url(url, None::<&str>).map_err(|e| e.to_string())
}

fn main() {
    let ui = Arc::new(Ui::default());
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| if let Some(w) = app.get_webview_window("main") { let _ = w.unminimize(); let _ = w.show(); let _ = w.set_focus(); }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .register_asynchronous_uri_scheme_protocol("img", |ctx, req, out| {
            let (e, id) = (ctx.app_handle().state::<Arc<Engine>>().inner().clone(), req.uri().path().trim_start_matches('/').to_string());
            tauri::async_runtime::spawn_blocking(move || {
                let r = tauri::http::Response::builder();
                out.respond(match e.store.image(&id) {
                    Some((mime, b)) => r.header("content-type", mime).header("cache-control", "max-age=31536000, immutable").body(b),
                    None => r.status(404).body(vec![]),
                }.unwrap());
            });
        })
        .manage(ui.clone())
        .on_window_event({ let ui = ui.clone(); move |_, ev| if let tauri::WindowEvent::Focused(f) = ev { ui.focused.store(*f, Ordering::Relaxed) } })
        .setup(move |app| {
            // HARNESS_DATA lets tests use a separate data folder.
            let dir = std::env::var_os("HARNESS_DATA").map(PathBuf::from).map_or_else(|| app.path().app_local_data_dir(), Ok)?;
            let (h, u) = (app.handle().clone(), ui.clone());
            let emit = Arc::new(move |ev: Event| {
                let toast = match &ev {
                    Event::Done { title, outcome, .. } => Some((title.clone(), match *outcome { "done" => "Finished", "stopped" => return send_ui(&u, ev), "error" => "Stopped by an error", _ => "Paused and needs you" }.to_string())),
                    Event::Asked { title, what, .. } => Some((title.clone(), format!("Needs approval: {what}"))),
                    _ => None,
                };
                if let Some((t, b)) = toast && !u.focused.load(Ordering::Relaxed) { let _ = h.notification().builder().title(t).body(b).show(); }
                send_ui(&u, ev);
            });
            app.manage(Engine::new(Store::open(&dir.join("harness.db"))?, emit, Arc::new(secrets::get)));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![boot, show, set_key, save_settings, pick_folder, open_folder, forget_folder, chat, send, stop, answer, retry, resend, branch, rename, delete_chat,
            search_chats, undo, set_auto_edits, set_model, item, live_reasoning, add_image, add_paths, pick_files, add_project_file, find_files, git_status, git_diff, git_commit, suggest_commit, procs, proc_output,
            proc_stop, procs_clear, agents_get, agents_set, allows, disallow, mcp_list, mcp_save, mcp_paste, mcp_restart, mcp_remove, export_backup, import_backup, open_file, open_url])
        .build(tauri::generate_context!()).expect("could not start");
    app.run(|app, ev| if let tauri::RunEvent::Exit = ev { tauri::async_runtime::block_on(app.state::<Arc<Engine>>().stop_everything()); });
}
fn send_ui(u: &Ui, ev: Event) { if let Some(c) = &*u.channel.lock().unwrap() { let _ = c.send(ev); } }
