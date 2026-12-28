//! Shared data types: settings, conversation items and events sent to the UI.
use crate::api::{Call, Usage};
use crate::files::Diff;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Provider { pub id: String, pub name: String, pub base: String }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Model {
    pub id: String, pub provider: String, pub label: String, pub context: u64,
    /// Dollars per million tokens.
    pub price_in: f64, pub price_out: f64, pub price_cached: f64,
    pub images: bool, pub efforts: Vec<String>,
}
impl Default for Model {
    fn default() -> Self {
        Self { id: String::new(), provider: "near".into(), label: String::new(), context: 128_000, price_in: 0.0, price_out: 0.0, price_cached: 0.0, images: false, efforts: vec![] }
    }
}
impl Model {
    pub fn cost(&self, u: &Usage) -> f64 {
        let fresh = u.prompt.saturating_sub(u.cached) as f64;
        (fresh * self.price_in + u.cached as f64 * self.price_cached + u.completion as f64 * self.price_out) / 1e6
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub providers: Vec<Provider>, pub models: Vec<Model>, pub model: String, pub effort: String,
    pub vision_model: Option<String>, pub search_provider: String, pub instructions: String,
    pub task_limit: Option<f64>, pub compact_at: u64, pub command_timeout: u64,
    /// Strap colour per folder.
    pub colors: std::collections::BTreeMap<String, u8>,
}
impl Default for Settings {
    fn default() -> Self {
        let near = |date: &str| Model {
            id: format!("deepseek-ai/DeepSeek-V4.1-Flash-{date}-abliterated"), provider: "near".into(), label: format!("DeepSeek V4.1 Flash {date}"),
            context: 1_048_576, price_in: 0.3, price_out: 1.2, price_cached: 0.006, images: true,
            // The only levels the API accepts; checked by tests/api_live.rs.
            efforts: ["none", "low", "high", "xhigh", "max"].map(String::from).to_vec(),
        };
        let models = vec![near("1214"), near("1017")];
        Self {
            providers: vec![Provider { id: "near".into(), name: "NEAR AI Cloud".into(), base: "https://cloud-api.near.ai/v1".into() }],
            model: models[0].id.clone(), models, effort: "high".into(), vision_model: None, search_provider: "brave".into(),
            instructions: String::new(), task_limit: None, compact_at: 200_000, command_timeout: 120, colors: Default::default(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Attachment { pub name: String, pub text: String }

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct NewMessage { pub text: String, pub images: Vec<String>, pub files: Vec<Attachment>, pub plan: bool }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Item {
    User {
        #[serde(flatten)] msg: NewMessage,
        /// Text descriptions used when the chat model cannot see images.
        #[serde(default)] seen: Vec<String>,
        #[serde(default)] at: u64,
        #[serde(default)] undone: bool,
        /// Sent while a task was already running, so it belongs to that task.
        #[serde(default)] steer: bool,
    },
    Assistant { text: String, reasoning: String, think_ms: u64, calls: Vec<Call>, #[serde(default)] cost: f64, #[serde(default)] stopped: bool, #[serde(default)] plan: bool },
    Tool {
        call: String, name: String, args: Value, ok: bool, text: String, label: String,
        #[serde(default)] images: Vec<String>, #[serde(default)] diff: Option<Diff>, #[serde(default)] ms: u64, #[serde(default)] cost: f64,
    },
    /// Replaces everything before item `keep` when talking to the model.
    Summary { text: String, keep: i64 },
    Notice { level: String, text: String, #[serde(default)] tell_model: bool },
}

#[derive(Debug, Clone, Serialize)]
pub struct Row { pub id: i64, #[serde(flatten)] pub item: Item }
impl Row {
    /// What the UI lists. Heavy fields are fetched only when a row is expanded.
    pub fn view(&self) -> Value {
        let mut v = serde_json::to_value(self).unwrap_or_default();
        match &self.item {
            Item::Assistant { reasoning, .. } => { v["reasoning"] = Value::Null; v["thought"] = (!reasoning.is_empty()).into(); }
            Item::Tool { ok, text, .. } => {
                v["args"] = Value::Null;
                v["text"] = if *ok { Value::Null } else { text.chars().take(200).collect::<String>().into() };
                if v["diff"].is_object() { v["diff"]["lines"] = Value::Array(vec![]); }
            }
            Item::User { .. } => for f in v["files"].as_array_mut().into_iter().flatten() {
                f["size"] = f["text"].as_str().map_or(0, str::len).into();
                f["text"] = Value::Null;
            },
            _ => {}
        }
        v
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Chat {
    pub id: i64, pub folder: String, pub title: String, pub updated: u64, pub model: String, pub effort: String,
    pub cost: f64, pub context: u64, #[serde(default)] pub running: bool, #[serde(default)] pub waiting: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Ask {
    pub id: u64, pub call: String, pub kind: &'static str, pub title: String, pub detail: String,
    pub diff: Option<Diff>, pub warn: Option<String>, pub always: Option<String>,
}
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "choice", rename_all = "snake_case")]
pub enum Decision { Allow, Always, Deny { #[serde(default)] reason: String } }

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Step { pub text: String, pub status: String }

#[derive(Debug, Clone, Serialize)]
pub struct Sub { pub call: String, pub task: String, pub line: String, pub state: &'static str, pub cost: f64 }

/// Everything needed to draw a task that is already in progress.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Live {
    pub seq: u64, pub phase: &'static str, pub line: String, pub text: String, pub since: u64, pub think_ms: u64,
    pub steps: Vec<Step>, pub subs: Vec<Sub>, pub asks: Vec<Ask>, pub queued: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    Chat { chat: Chat },
    Item { chat: i64, item: Value },
    /// `add` is new answer text since `seq - 1`. `reset` discards unfinished text.
    Live { chat: i64, seq: u64, phase: &'static str, line: String, add: String, reset: bool, think_ms: u64 },
    /// Checklist, subagents, approvals or queued messages changed.
    State { chat: i64, live: Live },
    Done { chat: i64, title: String, outcome: &'static str },
    Asked { chat: i64, title: String, what: String },
    Procs,
    Mcp,
}
