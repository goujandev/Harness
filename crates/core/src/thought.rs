//! Turns streamed reasoning into one short line: the latest finished sentence or heading.
use std::time::{Duration, Instant};

const MAX: usize = 110;
const PACE: Duration = Duration::from_millis(1000);

#[derive(Default)]
pub struct ThoughtLine { partial: String, fenced: bool, latest: Option<String>, shown: Option<Instant> }

impl ThoughtLine {
    pub fn push(&mut self, text: &str) {
        for ch in text.chars() {
            if ch == '\n' {
                let line = std::mem::take(&mut self.partial);
                if line.trim_start().starts_with("```") { self.fenced = !self.fenced; } else { self.consider(&line); }
            } else {
                if ch.is_whitespace() && ends_sentence(&self.partial) {
                    let s = std::mem::take(&mut self.partial);
                    self.consider(&s);
                }
                self.partial.push(ch);
                // Runaway text without punctuation must not grow without limit.
                if self.partial.len() > 4000 { self.partial.clear(); }
            }
        }
    }
    fn consider(&mut self, raw: &str) {
        if self.fenced { return; }
        let t = clean(raw);
        // Headings may be short. Other scraps, such as "Step 2" or "Hmm, wait", say nothing useful.
        let head = raw.trim_start().starts_with(['#', '*']);
        let (letters, words) = (t.chars().filter(|c| c.is_alphabetic()).count(), t.split(' ').filter(|w| w.chars().any(char::is_alphabetic)).count());
        if letters >= 6 && (head || (letters >= 14 && words >= 4)) { self.latest = Some(t); }
    }
    /// The newest unseen thought, at most once per second. Older ones are skipped.
    pub fn take(&mut self, now: Instant) -> Option<String> {
        if self.shown.is_some_and(|s| now.duration_since(s) < PACE) { return None; }
        let t = self.latest.take()?;
        self.shown = Some(now);
        Some(t)
    }
}

fn ends_sentence(s: &str) -> bool {
    let t = s.trim_end_matches(['"', ')', '*', '_', '`', '\'']);
    if !t.ends_with(['.', '!', '?']) { return false; }
    let word = t.rsplit(char::is_whitespace).next().unwrap_or("");
    let stem = word.trim_end_matches('.');
    !matches!(word.to_ascii_lowercase().trim_start_matches('('), "e.g." | "i.e." | "etc." | "vs." | "cf.")
        && !(word.ends_with('.') && stem.chars().all(|c| c.is_ascii_digit()))
}

pub fn clean(raw: &str) -> String {
    let mut t = raw.trim().trim_start_matches(['#', '>', '-', '*', '+', ' ']).to_string();
    let digits = t.chars().take_while(char::is_ascii_digit).count();
    if digits > 0 && t[digits..].starts_with(['.', ')']) { t = t[digits + 1..].trim_start().into(); }
    // [label](url) -> label
    while let Some(m) = t.find("](") {
        let (Some(a), Some(b)) = (t[..m].rfind('['), t[m..].find(')')) else { break };
        t = format!("{}{}{}", &t[..a], &t[a + 1..m], &t[m + b + 1..]);
    }
    let t: String = t.replace("**", "").replace("__", "").replace('`', "");
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    let t = t.trim_matches('*').trim_end_matches([':', '.']).trim();
    if t.chars().count() <= MAX { return t.into(); }
    let cut: String = t.chars().take(MAX - 1).collect();
    format!("{}…", cut.rsplit_once(' ').map_or(cut.as_str(), |(a, _)| a).trim_end_matches([',', ';', ':']))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keeps_only_latest_and_paces() {
        let mut l = ThoughtLine::default();
        let t0 = Instant::now();
        l.push("First I read the file. Then I check the lo");
        assert_eq!(l.take(t0).as_deref(), Some("First I read the file"));
        l.push("op. Now the parser needs work. And");
        assert_eq!(l.take(t0 + Duration::from_millis(400)), None);
        assert_eq!(l.take(t0 + Duration::from_millis(1100)).as_deref(), Some("Now the parser needs work"));
        assert_eq!(l.take(t0 + Duration::from_secs(9)), None);
    }
    #[test]
    fn skips_scraps_but_keeps_headings() {
        let mut l = ThoughtLine::default();
        l.push("The parser drops the last token. Hmm, wait. Sentence 1:\n");
        assert_eq!(l.take(Instant::now()).as_deref(), Some("The parser drops the last token"));
        let mut l = ThoughtLine::default();
        l.push("**Fixing tests**\n");
        assert_eq!(l.take(Instant::now()).as_deref(), Some("Fixing tests"));
    }
    #[test]
    fn strips_markdown_and_skips_code() {
        let mut l = ThoughtLine::default();
        l.push("## **Checking the `main` loop**\n```rust\nlet hidden = value;\n```\n");
        assert_eq!(l.take(Instant::now()).as_deref(), Some("Checking the main loop"));
        assert_eq!(clean("- 2) see [the docs](https://x.y/z) for e.g. this"), "see the docs for e.g. this");
    }
    #[test]
    fn huge_reasoning_is_always_one_short_line() {
        let mut l = ThoughtLine::default();
        for i in 0..20_000 { l.push(&format!("Step {i} considers a very long chain of possibilities, each one branching into more detail than the last, and so on without end.\n\n")); }
        let t = l.take(Instant::now()).unwrap();
        assert!(t.chars().count() <= MAX && !t.contains('\n'));
    }
}
