//! Normalize API and signed-in CLI model catalogs without altering saved routes.
use crate::model::{Model, Provider, ProviderKind, Settings};
use serde_json::Value;
use std::collections::HashSet;

fn field<'a>(v: &'a Value, names: &[&str]) -> Option<&'a str> {
    names.iter().find_map(|k| v[*k].as_str().filter(|s| !s.trim().is_empty()))
}

fn strings(values: &Value) -> Vec<String> {
    values.as_array().into_iter().flatten().filter_map(|v| {
        v.as_str().or_else(|| field(v, &["reasoningEffort", "value"]))
    }).filter(|s| !s.is_empty()).map(str::to_owned).collect()
}

fn price(v: &Value) -> Option<f64> {
    v.as_f64().or_else(|| v.as_str()?.parse().ok()).filter(|x| x.is_finite() && *x >= 0.)
}

fn api_metadata(m: &mut Model, provider: &Provider, v: &Value) {
    let base = provider.base.trim_end_matches('/');
    let near = base == "https://cloud-api.near.ai/v1";
    let moonshot = matches!(base, "https://api.moonshot.cn/v1" | "https://api.moonshot.ai/v1" | "https://api.kimi.com/v1");
    // NEAR and OpenRouter express prompt, completion and input_cache_read in USD per token.
    // Avoid guessing the units of arbitrary providers' pricing.input / pricing.output.
    let p = &v["pricing"];
    let per_token = near || base == "https://openrouter.ai/api/v1" || p["unit"] == "usd_per_token";
    if per_token && let (Some(input), Some(output)) = (price(&p["prompt"]), price(&p["completion"]))
        && price(&p["request"]).unwrap_or(0.) == 0. && price(&p["image"]).unwrap_or(0.) == 0. {
        m.price_in = input * 1e6;
        m.price_out = output * 1e6;
        m.price_cached = price(&p["input_cache_read"]).unwrap_or(input) * 1e6;
        m.priced = Some(true);
    }
    let id = m.remote_id.to_ascii_lowercase();
    // These are direct-service mappings. A compatible gateway may support a
    // different subset even when the advertised model ID is identical.
    let openai = base == "https://api.openai.com/v1" && matches!(id.as_str(), "gpt-5.2" | "gpt-5.4" | "gpt-5.5");
    if openai {
        if m.context == 0 { m.context = if id == "gpt-5.2" { 400_000 } else { 1_050_000 }; }
        m.images = true;
    }
    if m.efforts.is_empty() {
        let known: &[&str] = match id.as_str() {
            _ if near && id.starts_with("deepseek-ai/deepseek-v4.1-flash-") => &["none", "low", "high", "xhigh", "max"],
            "deepseek-flash" | "deepseek-v4-pro" if matches!(base, "https://api.deepseek.com" | "https://api.deepseek.com/v1")
                => &["none", "low", "high", "max"],
            "kimi-k3" | "kimi-k3.1-pro" | "kimi-k3.1-pro-highspeed" if moonshot => &["low","high","max"],
            "kimi-k3.2-flash" if moonshot => &["low","medium","high","xhigh","max"],
            _ if openai => &["none", "low", "medium", "high", "xhigh"],
            "gpt-6.3-astra" if base == "https://api.openai.com/v1" => &["low","medium","high","xhigh"],
            _ => &[],
        };
        m.efforts = known.iter().copied().map(String::from).collect();
    }
    if m.efforts.is_empty() && ((moonshot && id == "kimi-k2.6") || v["supports_thinking"] == true || v["reasoning"] == "thinking") {
        m.reasoning = "thinking".into();
        m.efforts = vec!["off".into(), "on".into()];
    }
}

pub fn models(settings: &Settings, provider: &Provider, entries: &[Value]) -> Vec<Model> {
    let mut ids: HashSet<String> = settings.models.iter().map(|m| m.id.clone()).collect();
    let mut seen = HashSet::new();
    let mut output = vec![];
    for v in entries {
        let remote = match provider.kind {
            ProviderKind::Api => {
                let out = strings(&v["output_modalities"]);
                if !out.is_empty() && !out.iter().any(|s| s == "text") { continue; }
                v.as_str().or_else(|| field(v, &["id", "model"]))
            }
            ProviderKind::Codex => field(v, &["model", "id"]),
            ProviderKind::Claude => {
                if matches!(v["value"].as_str(), Some("default" | "opusplan")) { continue; }
                field(v, &["resolvedModel", "value"])
            }
        };
        let Some(remote) = remote else { continue };
        if v["hidden"] == true || remote.trim().is_empty() || remote.chars().any(char::is_control)
            || !seen.insert(remote) { continue; }
        // Keep saved names, user overrides, opt-in and pricing on refresh.
        if let Some(saved) = settings.models.iter().find(|m| m.provider == provider.id && m.remote() == remote) {
            output.push(saved.clone());
            continue;
        }
        let mut id = format!("{}:{remote}", provider.id);
        let mut suffix = 2;
        while !ids.insert(id.clone()) { id = format!("{}:{remote}:{suffix}", provider.id); suffix += 1; }
        let context = [&v["context_length"], &v["context_window"], &v["contextWindow"], &v["top_provider"]["context_length"]]
            .into_iter().find_map(Value::as_u64).unwrap_or_default();
        let modalities = [&v["inputModalities"], &v["input_modalities"], &v["architecture"]["inputModalities"],
            &v["architecture"]["input_modalities"]].into_iter().find(|a| a.is_array()).map(strings).unwrap_or_default();
        let efforts = [&v["supportedReasoningEfforts"], &v["supportedEffortLevels"], &v["reasoning_efforts"], &v["supported_reasoning_efforts"]]
            .into_iter().find(|a| a.is_array()).map(strings).unwrap_or_default();
        let mut m = Model {
            id, remote_id: remote.into(), enabled: false, provider: provider.id.clone(),
            label: field(v, &["displayName", "display_name", "name"]).unwrap_or(remote).into(),
            owner: field(v, &["owned_by", "owner"]).unwrap_or_default().into(),
            images: provider.kind == ProviderKind::Claude || modalities.iter().any(|s| s == "image") || v["vision"] == true,
            context, efforts, priced: Some(false), ..Default::default()
        };
        if provider.kind == ProviderKind::Api { api_metadata(&mut m, provider, v); }
        if m.efforts.is_empty() { m.reasoning = "none".into(); }
        output.push(m);
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn known_api_efforts_do_not_leak_across_gateways() {
        let s = Settings::default();
        let mut p = s.providers[0].clone();
        p.base = "https://api.moonshot.cn/v1".into();
        let list = [json!({"id":"kimi-k2.6"}), json!({"id":"kimi-k3.2-flash"}), json!({"id":"gpt-5.4"})];
        let kimi = models(&s, &p, &list);
        assert_eq!(kimi[0].reasoning, "thinking");
        assert_eq!(kimi[1].efforts, ["low","medium","high","xhigh","max"]);
        assert_eq!(kimi[2].reasoning, "none");
        p.base = "https://api.openai.com/v1".into();
        let openai = models(&s, &p, &list);
        assert_eq!(openai[0].reasoning, "none");
        assert_eq!(openai[2].efforts, ["none","low","medium","high","xhigh"]);
        assert_eq!(openai[2].context, 1_050_000);
    }

    #[test]
    fn catalogs_keep_existing_names_and_unambiguous_routes() {
        let mut s = Settings::default();
        s.models[0].label = "Custom name".into();
        let existing = s.models[0].remote();
        let rows = [json!({"id": existing, "name": "Don't overwrite"}), json!({"id": existing})];
        assert_eq!(models(&s, &s.providers[0], &rows), vec![s.models[0].clone()]);
        let mut other = s.providers[0].clone();
        other.id = "test".into();
        let m = &models(&s, &other, &rows)[0];
        assert_eq!(m.remote(), existing);
        assert_ne!(m.id, s.models[0].id);
        assert!(!m.enabled);
        assert_eq!(m.context, 0);
        assert!(!m.priced());
    }

    #[test]
    fn parses_near_pricing_and_modalities_with_no_non_chat_models() {
        let s = Settings::default();
        let entries = [
            json!({"id":"ignored","output_modalities":["image"]}),
            json!({"id":"deepseek-ai/DeepSeek-V4.1-Flash-1017", "context_length":1048576,
                "pricing":{"input":0.3,"prompt":"0.0000003","completion":"0.0000012","input_cache_read":"0.000000006"},
                "architecture":{"inputModalities":["image","text"]}}),
        ];
        let parsed = models(&s, &s.providers[0], &entries);
        assert_eq!(parsed.len(), 1);
        let m = &parsed[0];
        assert!(m.images && m.priced());
        assert_eq!(m.efforts.len(), 5);
        assert_eq!(m.context, 1048576);
        assert_eq!((m.price_in, m.price_out, m.price_cached), (0.3,1.2,0.006));
    }

    #[test]
    fn cli_exact_ids_and_adaptive_effort() {
        let s = Settings::default();
        let codex = models(&s, &Provider::codex(), &[json!({"id":"alias","model":"actual","displayName":"Test",
            "supportedReasoningEfforts":[{"reasoningEffort":"medium"}],"inputModalities":["image"]}),
            json!({"id":"hidden","hidden":true})]);
        assert_eq!(codex.len(), 1);
        assert_eq!(codex[0].remote(), "actual");
        assert!(codex[0].images);
        assert_eq!(codex[0].efforts, ["medium"]);
        let claude = models(&s, &Provider::claude(), &[json!({"value":"default","resolvedModel":"resolved"}),
            json!({"value":"sonnet","resolvedModel":"resolved","supportedEffortLevels":["low","high"]})]);
        assert_eq!(claude.len(), 1);
        assert_eq!(claude[0].remote(), "resolved");
        assert_eq!(claude[0].efforts, ["low","high"]);
        assert!(claude[0].images);
    }
}
