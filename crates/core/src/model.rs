//! Shared data types: settings, conversation items and events sent to the UI.
use crate::api::{Call, Usage};
use crate::files::Diff;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind { #[default] Api, Codex, Claude }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Provider {
    pub id: String, pub name: String, pub base: String,
    #[serde(default)] pub kind: ProviderKind,
}
impl Provider {
    pub fn codex() -> Self {
        Self { id: "codex".into(), name: "ChatGPT".into(), base: String::new(), kind: ProviderKind::Codex }
    }
    pub fn claude() -> Self {
        Self { id: "claude".into(), name: "Claude Code".into(), base: String::new(), kind: ProviderKind::Claude }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Model {
    pub id: String, pub provider: String, pub label: String, pub context: u64,
    /// Old rows used the backend's model ID as their local key.
    pub remote_id: String, pub enabled: bool, pub owner: String, pub logo: String, pub reasoning: String,
    /// Dollars per million tokens.
    pub price_in: f64, pub price_out: f64, pub price_cached: f64,
    pub priced: Option<bool>,
    pub images: bool, pub efforts: Vec<String>,
}
impl Default for Model {
    fn default() -> Self {
        Self {
            id: String::new(), provider: "near".into(), label: String::new(), context: 128_000,
            remote_id: String::new(), enabled: true, owner: String::new(), logo: String::new(), reasoning: "effort".into(),
            price_in: 0.0, price_out: 0.0, price_cached: 0.0, priced: None, images: false, efforts: vec![],
        }
    }
}
impl Model {
    pub fn remote(&self) -> &str { if self.remote_id.is_empty() { &self.id } else { &self.remote_id } }
    pub fn priced(&self) -> bool { self.priced.unwrap_or(self.price_in > 0. || self.price_cached > 0. || self.price_out > 0.) }
    /// Keep stale chat preferences in sync with effortFor in ui/lib/models.ts.
    pub fn effort_for(&self, requested: &str) -> &str {
        if self.reasoning == "none" || self.efforts.is_empty() { return ""; }
        [requested, "high", "medium", "on"].into_iter().filter(|s| !s.is_empty())
            .find_map(|s| self.efforts.iter().find(|level| level.as_str() == s))
            .unwrap_or(&self.efforts[0])
    }
    pub fn cost(&self, u: &Usage) -> f64 {
        if !self.priced() { return 0.; }
        let fresh = u.prompt.saturating_sub(u.cached) as f64;
        (fresh * self.price_in + u.cached.min(u.prompt) as f64 * self.price_cached + u.completion as f64 * self.price_out) / 1e6
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Limit {
    pub label: String, pub remaining_percent: f64, pub resets_at: Option<u64>,
    /// Reopening a chat must not give an old reading another minute of life.
    #[serde(default)] pub measured_at: Option<u64>,
}

/// One subscription's last measured allowance. Missing events neither clear
/// the reading nor renew its lifetime.
#[derive(Default)]
pub struct LimitSnapshot { at: Option<std::time::Instant>, values: Vec<Limit> }
impl LimitSnapshot {
    pub fn update(&mut self, values: &[Limit]) {
        if values.is_empty() { return; }
        self.at = Some(std::time::Instant::now());
        self.values = values.to_vec();
        let measured = crate::store::now();
        for value in &mut self.values { value.measured_at.get_or_insert(measured); }
    }

    pub fn current(&self) -> Option<Vec<Limit>> {
        if self.at?.elapsed() >= std::time::Duration::from_secs(60) { return None; }
        let now = crate::store::now();
        let active: Vec<_> = self.values.iter().filter(|l| {
            l.resets_at.is_none_or(|t| t > now) && l.measured_at.is_some_and(|t| now.saturating_sub(t) < 60_000)
        }).cloned().collect();
        (!active.is_empty()).then_some(active)
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Discovery { pub models: Vec<Model>, pub status: String, pub limits: Vec<Limit> }

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UsageSummary {
    pub prompt: u64, pub cached: u64, pub completion: u64,
    #[serde(default)] pub providers: Vec<String>,
    pub context_window: u64,
    pub missing_context: bool, pub missing_cache: bool, pub missing_price: bool,
    pub known: bool, pub estimated: bool, pub limits: Vec<Limit>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Full access is a per-chat, in-memory choice, never a saved preference.
    pub ask_by_default: bool,
    pub review_by_default: bool,
    pub reviewer_model: Option<String>, pub reviewer_effort: String,
    pub providers: Vec<Provider>, pub models: Vec<Model>, pub model: String, pub effort: String,
    pub vision_model: Option<String>, pub search_provider: String, pub instructions: String,
    pub task_limit: Option<f64>, pub compact_at: u64, pub command_timeout: u64,
    /// Strap colour per folder.
    pub colors: std::collections::BTreeMap<String, u8>,
    pub appearance: Value,
}
impl Default for Settings {
    fn default() -> Self {
        let near = |date: &str| Model {
            id: format!("deepseek-ai/DeepSeek-V4.1-Flash-{date}-abliterated"), provider: "near".into(), label: format!("DeepSeek V4.1 Flash {date}"),
            context: 1_048_576, price_in: 0.3, price_out: 1.2, price_cached: 0.006, images: true,
            // The only levels the API accepts; checked by tests/api_live.rs.
            efforts: ["none", "low", "high", "xhigh", "max"].map(String::from).to_vec(),
            ..Model::default()
        };
        let models = vec![near("1214"), near("1017")];
        Self {
            ask_by_default: false, review_by_default: false,
            reviewer_model: None, reviewer_effort: "low".into(),
            providers: vec![
                Provider { id: "near".into(), name: "NEAR AI Cloud".into(), base: "https://cloud-api.near.ai/v1".into(), kind: ProviderKind::Api },
                Provider::codex(), Provider::claude(),
            ],
            model: models[0].id.clone(), models, effort: "high".into(), vision_model: None, search_provider: "brave".into(),
            instructions: String::new(), task_limit: None, compact_at: 200_000, command_timeout: 120, colors: Default::default(),
            appearance: Value::Null,
        }
    }
}
impl Settings {
    /// Migrate by kind. A user's custom API may already be named "codex".
    pub fn include_cli(&mut self) {
        for mut p in [Provider::codex(), Provider::claude()] {
            if self.providers.iter().any(|old| old.kind == p.kind) { continue; }
            while self.providers.iter().any(|old| old.id == p.id) { p.id.push_str("-cli"); }
            self.providers.push(p);
        }
    }

    /// Neither a stored credential nor existing chat history may silently change destination.
    pub fn validate_update(&self, old: &Self) -> Result<(), String> {
        let mut providers = HashSet::new();
        for p in &self.providers {
            if p.id.trim().is_empty() || !providers.insert(&p.id) { return Err("Each connection needs a unique ID.".into()); }
            if let Some(prev) = old.providers.iter().find(|prev| prev.id == p.id) {
                if prev.kind != p.kind || prev.base != p.base {
                    return Err("Add a new connection to use a different service or API address.".into());
                }
            } else if p.kind == ProviderKind::Api {
                crate::api::endpoint_url(&p.base, "models")?;
            } else if !p.base.is_empty() {
                return Err("Subscription connections use the official CLI.".into());
            }
        }
        if let Some(id) = &self.reviewer_model {
            let available = |settings: &Self| settings.models.iter().any(|m| &m.id == id && m.enabled);
            if !available(self) || (old.reviewer_model.as_ref() == Some(id) && !available(old)) {
                return Err("Clear the unavailable reviewer before saving. Select an enabled reviewer in Permissions.".into());
            }
        }
        let mut ids = HashSet::new();
        for m in &self.models {
            if m.id.trim().is_empty() || m.remote().trim().is_empty() || !ids.insert(&m.id) { return Err("Each model needs a unique local ID.".into()); }
            if !providers.contains(&m.provider) { return Err("This model needs a connection.".into()); }
            if let Some(prev) = old.models.iter().find(|prev| prev.id == m.id)
                && (prev.provider != m.provider || prev.remote() != m.remote()) {
                return Err("Add a new model to change the connection or exact model ID.".into());
            }
            if [m.price_in, m.price_out, m.price_cached].iter().any(|x| !x.is_finite() || *x < 0.) {
                return Err("Token prices must be zero or more.".into());
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Attachment { pub name: String, pub text: String }

/// The local playback key is opaque. Provider requests contain only the selected
/// samples and speech, never the source path, playback key or video file.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Frame { pub id: String, pub seconds: f64 }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Video {
    pub id: String, pub name: String, pub duration: f64,
    pub frames: Vec<Frame>, pub transcript: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct NewMessage {
    pub text: String, pub images: Vec<String>, pub files: Vec<Attachment>, pub plan: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")] pub videos: Vec<Video>,
}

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
    Assistant { text: String, #[serde(default, skip_serializing_if = "Vec::is_empty")] images: Vec<String>,
        reasoning: String, think_ms: u64, #[serde(default)] elapsed_ms: u64, calls: Vec<Call>, #[serde(default)] cost: f64, #[serde(default)] stopped: bool, #[serde(default)] plan: bool },
    Tool {
        call: String, name: String, args: Value, ok: bool, text: String, label: String,
        #[serde(default)] images: Vec<String>, #[serde(default)] diff: Option<Diff>, #[serde(default)] ms: u64, #[serde(default)] cost: f64,
    },
    /// Replaces everything before item `keep` when talking to the model.
    Summary { text: String, keep: i64 },
    /// Local permission history. Excluded from model conversations.
    Review {
        call: String, action: String, model: String, effort: String,
        decision: String, reason: String, at: u64, ms: u64,
        usage: Option<Usage>, cost: Option<f64>,
    },
    Notice { level: String, text: String, #[serde(default)] tell_model: bool },
}

#[derive(Debug, Clone, Serialize)]
pub struct Row { pub id: i64, #[serde(flatten)] pub item: Item }
impl Row {
    /// Full inspection data for the renderer. Reasoning stays in provider history.
    pub fn public(mut self) -> Self {
        if let Item::Assistant { reasoning, .. } = &mut self.item { reasoning.clear(); }
        self
    }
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

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalMode { Ask, Edits, #[default] Smart, AiReview, Full }

impl ApprovalMode {
    /// Both modes use the same local checks and ignore saved approval rules.
    pub fn smart(self) -> bool { matches!(self, Self::Smart | Self::AiReview) }
}

#[derive(Debug, Clone, Serialize)]
pub struct Ask {
    pub id: u64, pub call: String, pub kind: &'static str, pub title: String, pub detail: String,
    pub diff: Option<Diff>, pub warn: Option<String>, pub always: Option<String>,
    pub read_folder: Option<String>,
}
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "choice", rename_all = "snake_case")]
pub enum Decision { Allow, Always, SessionRead, Deny { #[serde(default)] reason: String } }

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
