//! SQLite storage for chats, images, settings, snapshots and always-allow rules.
use crate::model::*;
use rusqlite::{Connection, OptionalExtension, params};
use std::path::Path;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

pub struct Store { db: Mutex<Connection> }
pub struct Snap { pub path: String, pub before: Option<Vec<u8>>, pub after: Vec<u8> }
type R<T> = Result<T, String>;
fn e(x: rusqlite::Error) -> String { format!("Storage error: {x}") }
pub fn now() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64) }

const SCHEMA: &str = "
PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA foreign_keys=ON; PRAGMA cache_size=-2000;
CREATE TABLE IF NOT EXISTS settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS folders(path TEXT PRIMARY KEY, opened INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS chats(id INTEGER PRIMARY KEY AUTOINCREMENT, folder TEXT NOT NULL, title TEXT NOT NULL, updated INTEGER NOT NULL,
  model TEXT NOT NULL, effort TEXT NOT NULL, cost REAL NOT NULL DEFAULT 0, context INTEGER NOT NULL DEFAULT 0);
CREATE TABLE IF NOT EXISTS items(id INTEGER PRIMARY KEY AUTOINCREMENT, chat INTEGER NOT NULL REFERENCES chats(id) ON DELETE CASCADE, data TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS items_chat ON items(chat, id);
CREATE TABLE IF NOT EXISTS images(id TEXT PRIMARY KEY, mime TEXT NOT NULL, w INTEGER NOT NULL, h INTEGER NOT NULL, bytes BLOB NOT NULL, parts INTEGER NOT NULL DEFAULT 0);
CREATE TABLE IF NOT EXISTS snaps(task INTEGER NOT NULL, chat INTEGER NOT NULL REFERENCES chats(id) ON DELETE CASCADE, path TEXT NOT NULL, before BLOB, after BLOB NOT NULL, PRIMARY KEY(task, path));
CREATE TABLE IF NOT EXISTS allows(folder TEXT NOT NULL, kind TEXT NOT NULL, value TEXT NOT NULL, PRIMARY KEY(folder, kind, value));
";

impl Store {
    pub fn open(path: &Path) -> R<Self> {
        if let Some(d) = path.parent() { let _ = std::fs::create_dir_all(d); }
        Self::init(Connection::open(path).map_err(e)?)
    }
    pub fn memory() -> R<Self> { Self::init(Connection::open_in_memory().map_err(e)?) }
    fn init(db: Connection) -> R<Self> {
        db.execute_batch(SCHEMA).map_err(e)?;
        Ok(Self { db: Mutex::new(db) })
    }
    fn db(&self) -> std::sync::MutexGuard<'_, Connection> { self.db.lock().unwrap_or_else(|p| p.into_inner()) }

    pub fn get<T: serde::de::DeserializeOwned>(&self, key: &str) -> Option<T> {
        let s: String = self.db().query_row("SELECT value FROM settings WHERE key=?1", [key], |r| r.get(0)).optional().ok()??;
        serde_json::from_str(&s).ok()
    }
    pub fn put<T: serde::Serialize>(&self, key: &str, v: &T) -> R<()> {
        let s = serde_json::to_string(v).map_err(|x| x.to_string())?;
        self.db().execute("INSERT INTO settings VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=?2", params![key, s]).map_err(e)?;
        Ok(())
    }
    pub fn settings(&self) -> Settings { self.get("app").unwrap_or_default() }

    pub fn touch_folder(&self, path: &str) -> R<()> {
        self.db().execute("INSERT INTO folders VALUES(?1,?2) ON CONFLICT(path) DO UPDATE SET opened=?2", params![path, now() as i64]).map_err(e)?;
        Ok(())
    }
    pub fn folders(&self) -> R<Vec<String>> {
        let db = self.db();
        let mut q = db.prepare("SELECT path FROM folders ORDER BY opened DESC").map_err(e)?;
        q.query_map([], |r| r.get(0)).map_err(e)?.collect::<Result<_, _>>().map_err(e)
    }
    /// Removes the folder from the list with its chats. Files on disk are untouched.
    pub fn forget_folder(&self, path: &str) -> R<()> {
        let db = self.db();
        db.execute("DELETE FROM chats WHERE folder=?1", [path]).map_err(e)?;
        db.execute("DELETE FROM folders WHERE path=?1", [path]).map_err(e)?;
        Ok(())
    }

    fn chat_row(r: &rusqlite::Row) -> rusqlite::Result<Chat> {
        Ok(Chat { id: r.get(0)?, folder: r.get(1)?, title: r.get(2)?, updated: r.get::<_, i64>(3)? as u64, model: r.get(4)?, effort: r.get(5)?, cost: r.get(6)?, context: r.get::<_, i64>(7)? as u64, running: false, waiting: false })
    }
    pub fn chats(&self) -> R<Vec<Chat>> {
        let db = self.db();
        let mut q = db.prepare("SELECT id,folder,title,updated,model,effort,cost,context FROM chats ORDER BY updated DESC").map_err(e)?;
        q.query_map([], Self::chat_row).map_err(e)?.collect::<Result<_, _>>().map_err(e)
    }
    pub fn chat(&self, id: i64) -> R<Chat> {
        self.db().query_row("SELECT id,folder,title,updated,model,effort,cost,context FROM chats WHERE id=?1", [id], Self::chat_row).map_err(|_| "That chat no longer exists.".into())
    }
    pub fn new_chat(&self, folder: &str, title: &str, model: &str, effort: &str) -> R<i64> {
        let db = self.db();
        db.execute("INSERT INTO chats(folder,title,updated,model,effort) VALUES(?1,?2,?3,?4,?5)", params![folder, title, now() as i64, model, effort]).map_err(e)?;
        Ok(db.last_insert_rowid())
    }
    pub fn rename(&self, id: i64, title: &str) -> R<()> { self.db().execute("UPDATE chats SET title=?2 WHERE id=?1", params![id, title]).map_err(e)?; Ok(()) }
    pub fn set_model(&self, id: i64, model: &str, effort: &str) -> R<()> { self.db().execute("UPDATE chats SET model=?2, effort=?3 WHERE id=?1", params![id, model, effort]).map_err(e)?; Ok(()) }
    pub fn spend(&self, id: i64, cost: f64, context: Option<u64>) -> R<()> {
        self.db().execute("UPDATE chats SET cost=cost+?2, context=COALESCE(?3,context), updated=?4 WHERE id=?1", params![id, cost, context.map(|c| c as i64), now() as i64]).map_err(e)?;
        Ok(())
    }
    pub fn delete_chat(&self, id: i64) -> R<()> {
        let db = self.db();
        db.execute("DELETE FROM chats WHERE id=?1", [id]).map_err(e)?;
        db.execute("DELETE FROM images WHERE NOT EXISTS(SELECT 1 FROM items WHERE instr(items.data, substr(images.id,1,32)))", []).map_err(e)?;
        Ok(())
    }

    pub fn add(&self, chat: i64, item: Item) -> R<Row> {
        let s = serde_json::to_string(&item).map_err(|x| x.to_string())?;
        let db = self.db();
        db.execute("INSERT INTO items(chat,data) VALUES(?1,?2)", params![chat, s]).map_err(e)?;
        Ok(Row { id: db.last_insert_rowid(), item })
    }
    pub fn update(&self, row: &Row) -> R<()> {
        let s = serde_json::to_string(&row.item).map_err(|x| x.to_string())?;
        self.db().execute("UPDATE items SET data=?2 WHERE id=?1", params![row.id, s]).map_err(e)?;
        Ok(())
    }
    pub fn items(&self, chat: i64) -> R<Vec<Row>> {
        let db = self.db();
        let mut q = db.prepare("SELECT id,data FROM items WHERE chat=?1 ORDER BY id").map_err(e)?;
        let rows = q.query_map([chat], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))).map_err(e)?;
        Ok(rows.flatten().filter_map(|(id, s)| Some(Row { id, item: serde_json::from_str(&s).ok()? })).collect())
    }
    pub fn item(&self, id: i64) -> R<Row> {
        let s: String = self.db().query_row("SELECT data FROM items WHERE id=?1", [id], |r| r.get(0)).map_err(e)?;
        Ok(Row { id, item: serde_json::from_str(&s).map_err(|x| x.to_string())? })
    }
    /// Delete this item and everything after it.
    pub fn truncate(&self, chat: i64, from: i64) -> R<()> { self.db().execute("DELETE FROM items WHERE chat=?1 AND id>=?2", params![chat, from]).map_err(e)?; Ok(()) }
    pub fn branch(&self, chat: i64, upto: i64) -> R<i64> {
        let c = self.chat(chat)?;
        let id = self.new_chat(&c.folder, &format!("{} (branch)", c.title), &c.model, &c.effort)?;
        let mut ids = std::collections::HashMap::new();
        for r in self.items(chat)?.into_iter().filter(|r| r.id <= upto) {
            let old = r.id;
            let item = match r.item { Item::Summary { text, keep } => Item::Summary { text, keep: ids.get(&keep).copied().unwrap_or(0) }, i => i };
            ids.insert(old, self.add(id, item)?.id);
        }
        Ok(id)
    }
    pub fn search(&self, text: &str) -> R<Vec<i64>> {
        let like = format!("%{}%", text.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"));
        let db = self.db();
        let mut q = db.prepare("SELECT id FROM chats WHERE title LIKE ?1 ESCAPE '\\' OR EXISTS(SELECT 1 FROM items WHERE chat=chats.id AND json_extract(data,'$.kind') IN ('user','assistant') AND json_extract(data,'$.text') LIKE ?1 ESCAPE '\\') ORDER BY updated DESC LIMIT 200").map_err(e)?;
        q.query_map([like], |r| r.get(0)).map_err(e)?.collect::<Result<_, _>>().map_err(e)
    }

    pub fn add_image(&self, i: &crate::images::Image) -> R<String> {
        use std::hash::{BuildHasher, Hasher};
        let r = || std::hash::RandomState::new().build_hasher().finish();
        let id = format!("{:016x}{:016x}", r(), r());
        let mut db = self.db();
        let t = db.transaction().map_err(e)?;
        t.execute("INSERT INTO images VALUES(?1,?2,?3,?4,?5,?6)", params![id, i.mime, i.w, i.h, i.bytes, i.parts.len() as i64]).map_err(e)?;
        for (n, p) in i.parts.iter().enumerate() { t.execute("INSERT INTO images VALUES(?1,?2,0,0,?3,0)", params![format!("{id}.{n}"), p.mime, p.bytes]).map_err(e)?; }
        t.commit().map_err(e)?;
        Ok(id)
    }
    pub fn image(&self, id: &str) -> Option<(String, Vec<u8>)> {
        self.db().query_row("SELECT mime,bytes FROM images WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?))).ok()
    }

    /// What to send to the model: the image itself, or an overview followed by tiles.
    pub fn image_parts(&self, id: &str) -> Vec<(String, Vec<u8>)> {
        let n: i64 = self.db().query_row("SELECT parts FROM images WHERE id=?1", [id], |r| r.get(0)).unwrap_or(0);
        if n == 0 { self.image(id).into_iter().collect() } else { (0..n).filter_map(|i| self.image(&format!("{id}.{i}"))).collect() }
    }

    /// Keep the first `before` for a task and always the latest `after`.
    pub fn snap(&self, task: i64, chat: i64, s: &Snap) -> R<()> {
        self.db().execute("INSERT INTO snaps VALUES(?1,?2,?3,?4,?5) ON CONFLICT(task,path) DO UPDATE SET after=?5", params![task, chat, s.path, s.before, s.after]).map_err(e)?;
        Ok(())
    }
    pub fn snaps(&self, task: i64) -> R<Vec<Snap>> {
        let db = self.db();
        let mut q = db.prepare("SELECT path,before,after FROM snaps WHERE task=?1").map_err(e)?;
        q.query_map([task], |r| Ok(Snap { path: r.get(0)?, before: r.get(1)?, after: r.get(2)? })).map_err(e)?.collect::<Result<_, _>>().map_err(e)
    }
    pub fn drop_snaps(&self, task: i64) -> R<()> { self.db().execute("DELETE FROM snaps WHERE task=?1", [task]).map_err(e)?; Ok(()) }

    pub fn allowed(&self, folder: &str, kind: &str, value: &str) -> bool {
        self.db().query_row("SELECT 1 FROM allows WHERE folder=?1 AND kind=?2 AND value=?3", [folder, kind, value], |_| Ok(())).is_ok()
    }
    pub fn allow(&self, folder: &str, kind: &str, value: &str) -> R<()> { self.db().execute("INSERT OR IGNORE INTO allows VALUES(?1,?2,?3)", [folder, kind, value]).map_err(e)?; Ok(()) }
    pub fn disallow(&self, folder: &str, kind: &str, value: &str) -> R<()> { self.db().execute("DELETE FROM allows WHERE folder=?1 AND kind=?2 AND value=?3", [folder, kind, value]).map_err(e)?; Ok(()) }
    pub fn allows(&self) -> R<Vec<(String, String, String)>> {
        let db = self.db();
        let mut q = db.prepare("SELECT folder,kind,value FROM allows ORDER BY folder,kind,value").map_err(e)?;
        q.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map_err(e)?.collect::<Result<_, _>>().map_err(e)
    }

    /// A consistent copy of the whole database. It never contains secrets: those live in Credential Manager.
    pub fn export(&self, to: &Path) -> R<()> {
        if to.exists() { std::fs::remove_file(to).map_err(|x| x.to_string())?; }
        self.db().execute("VACUUM INTO ?1", [to.to_string_lossy()]).map_err(e)?;
        Ok(())
    }
    /// Replace all data with a backup.
    pub fn import(&self, from: &Path) -> R<()> {
        let src = Connection::open_with_flags(from, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(e)?;
        src.query_row("SELECT COUNT(*) FROM chats, settings, images", [], |_| Ok(())).map_err(|_| "That is not a Harness backup.".to_string())?;
        drop(src);
        let mut db = self.db();
        db.execute("ATTACH ?1 AS b", [from.to_string_lossy()]).map_err(e)?;
        let r = (|| {
            let t = db.transaction()?;
            for n in ["snaps", "items", "chats", "images", "settings", "folders", "allows"] { t.execute(&format!("DELETE FROM main.{n}"), [])?; }
            for n in ["settings", "folders", "chats", "items", "images", "snaps", "allows"] { t.execute(&format!("INSERT INTO main.{n} SELECT * FROM b.{n}"), [])?; }
            t.commit()
        })();
        let _ = db.execute("DETACH b", []);
        r.map_err(e)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn user(t: &str) -> Item { Item::User { msg: NewMessage { text: t.into(), ..Default::default() }, seen: vec![], at: 0, undone: false, steer: false } }
    #[test]
    fn chats_branch_search_and_backup() {
        let d = tempfile::tempdir().unwrap();
        let s = Store::open(&d.path().join("a.db")).unwrap();
        let c = s.new_chat("C:/x", "First", "m", "high").unwrap();
        let a = s.add(c, user("hello 100% world")).unwrap();
        s.add(c, user("second")).unwrap();
        let b = s.branch(c, a.id).unwrap();
        assert_eq!(s.items(b).unwrap().len(), 1);
        assert_eq!(s.search("100%").unwrap().len(), 2);
        assert_eq!(s.search("second").unwrap(), vec![c]);
        s.export(&d.path().join("b.db")).unwrap();
        s.delete_chat(c).unwrap();
        assert!(s.items(c).unwrap().is_empty());
        s.import(&d.path().join("b.db")).unwrap();
        assert_eq!(s.items(c).unwrap().len(), 2);
        std::fs::write(d.path().join("bad.db"), "nope").unwrap();
        assert!(s.import(&d.path().join("bad.db")).is_err());
        assert_eq!(s.chats().unwrap().len(), 2);
    }
}
