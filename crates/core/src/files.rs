//! File tools. Every path goes through the sandbox.
use crate::paths::Sandbox;
use ignore::WalkBuilder;
use serde::{Deserialize, Serialize};
use similar::{ChangeTag, TextDiff};
use std::path::{Path, PathBuf};
use std::os::windows::fs::MetadataExt;
use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;

const READ_LINES: usize = 1500;
const READ_CHARS: usize = 60_000;

fn walk(dir: &Path) -> WalkBuilder {
    let mut w = WalkBuilder::new(dir);
    // Windows junctions can reach outside a granted folder even without
    // following symlinks. Skip reparse points before descending or reading.
    w.hidden(false).follow_links(false).require_git(false).filter_entry(|e| {
        e.file_name() != ".git" && e.metadata().is_ok_and(|m| m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 == 0)
    });
    w
}

fn matcher(glob: Option<&str>) -> Result<Option<globset::GlobMatcher>, String> {
    let Some(g) = glob.filter(|g| !g.is_empty()) else { return Ok(None) };
    let g = if g.contains('/') { g.to_string() } else { format!("**/{g}") };
    globset::GlobBuilder::new(&g).case_insensitive(true).build().map(|g| Some(g.compile_matcher())).map_err(|e| format!("Bad glob: {e}"))
}

pub fn list_files(sb: &Sandbox, path: &str, glob: Option<&str>) -> Result<String, String> {
    let dir = sb.resolve(path)?;
    if !dir.is_dir() { return Err(format!("Not a folder: {path}")); }
    let m = matcher(glob)?;
    let (mut out, mut more) = (Vec::new(), 0);
    for e in walk(&dir).sort_by_file_path(|a, b| a.cmp(b)).build().flatten() {
        if !e.file_type().is_some_and(|t| t.is_file()) { continue; }
        let rel = sb.rel(e.path());
        if m.as_ref().is_some_and(|m| !m.is_match(&rel)) { continue; }
        if out.len() < 800 { out.push(rel) } else { more += 1 }
    }
    if out.is_empty() { return Ok("(no files)".into()); }
    if more > 0 { out.push(format!("… {more} more files. Narrow the path or glob.")); }
    Ok(out.join("\n"))
}

/// Project files for the @ picker.
pub fn all_files(sb: &Sandbox, max: usize) -> Vec<String> {
    walk(&sb.root()).build().flatten().filter(|e| e.file_type().is_some_and(|t| t.is_file())).take(max).map(|e| sb.rel(e.path())).collect()
}

pub fn search_text(sb: &Sandbox, pattern: &str, path: &str, glob: Option<&str>, ignore_case: bool) -> Result<String, String> {
    let re = regex::RegexBuilder::new(pattern).case_insensitive(ignore_case).build().map_err(|e| format!("Bad pattern: {e}"))?;
    let (start, m) = (sb.resolve(path)?, matcher(glob)?);
    if !start.exists() { return Err(format!("Not found: {path}")); }
    let mut out = Vec::new();
    for e in walk(&start).sort_by_file_path(|a, b| a.cmp(b)).build().flatten() {
        if !e.file_type().is_some_and(|t| t.is_file()) || e.metadata().is_ok_and(|m| m.len() > 4_000_000) { continue; }
        let rel = sb.rel(e.path());
        if m.as_ref().is_some_and(|m| !m.is_match(&rel)) { continue; }
        let Ok(bytes) = std::fs::read(e.path()) else { continue };
        if is_binary(&bytes) { continue; }
        for (i, line) in String::from_utf8_lossy(&bytes).lines().enumerate() {
            if re.is_match(line) {
                out.push(format!("{rel}:{}: {}", i + 1, line.trim().chars().take(240).collect::<String>()));
                if out.len() >= 200 { out.push("… stopped at 200 matches. Narrow the search.".into()); return Ok(out.join("\n")); }
            }
        }
    }
    Ok(if out.is_empty() { "(no matches)".into() } else { out.join("\n") })
}

pub fn is_binary(b: &[u8]) -> bool { b[..b.len().min(8000)].contains(&0) }

pub fn read_file(sb: &Sandbox, path: &str, offset: usize, limit: Option<usize>) -> Result<String, String> {
    let p = sb.resolve(path)?;
    if p.is_dir() { return Err(format!("{path} is a folder. Use list_files.")); }
    let bytes = std::fs::read(&p).map_err(|_| format!("File not found: {path}"))?;
    if is_binary(&bytes) { return Err(format!("{path} is a binary file ({} bytes).", bytes.len())); }
    let text = String::from_utf8_lossy(&bytes);
    let text = text.trim_start_matches('\u{feff}');
    let total = text.lines().count();
    if total == 0 { return Ok("(empty file)".into()); }
    let first = offset.max(1);
    let (mut out, mut last) = (String::new(), first - 1);
    for (i, line) in text.lines().enumerate().skip(first - 1).take(limit.unwrap_or(READ_LINES).min(READ_LINES)) {
        let line: String = line.chars().take(2000).collect();
        if out.len() + line.len() > READ_CHARS { break; }
        out += &format!("{}\t{line}\n", i + 1);
        last = i + 1;
    }
    if out.is_empty() { return Err(format!("{path} has only {total} lines.")); }
    if last < total { out += &format!("… {} more lines. Continue with offset {}.", total - last, last + 1); }
    Ok(out)
}

/// A prepared change, shown for approval before anything is written.
#[derive(Debug, Clone)]
pub struct Change { pub path: PathBuf, pub rel: String, pub before: Option<Vec<u8>>, pub after: Vec<u8> }

pub fn plan_write(sb: &Sandbox, path: &str, content: &str) -> Result<Change, String> {
    let p = sb.resolve_write(path)?;
    if p.is_dir() { return Err(format!("{path} is a folder.")); }
    let before = if p.exists() { Some(std::fs::read(&p).map_err(|e| e.to_string())?) } else { None };
    // Keep the file's existing line endings.
    let crlf = before.as_deref().is_some_and(|b| b.windows(2).any(|w| w == b"\r\n"));
    let text = if crlf { content.replace("\r\n", "\n").replace('\n', "\r\n") } else { content.to_string() };
    Ok(Change { rel: sb.rel(&p), path: p, before, after: text.into_bytes() })
}

pub fn plan_edit(sb: &Sandbox, path: &str, find: &str, replace: &str, all: bool) -> Result<Change, String> {
    let p = sb.resolve_write(path)?;
    let bytes = std::fs::read(&p).map_err(|_| format!("File not found: {path}"))?;
    let text = std::str::from_utf8(&bytes).map_err(|_| format!("{path} is not UTF-8 text."))?;
    if find.is_empty() { return Err("find must not be empty. Use write_file to create a file.".into()); }
    let fix = |s: &str| { let s = s.replace("\r\n", "\n"); if text.contains("\r\n") { s.replace('\n', "\r\n") } else { s } };
    let (find, replace) = (fix(find), fix(replace));
    if find == replace { return Err("find and replace are the same.".into()); }
    let after = match text.matches(&find).count() {
        0 => return Err(format!("No match in {path}. Closest text:\n{}", closest(text, &find))),
        n if n > 1 && !all => return Err(format!("find matches {n} places in {path}. Add surrounding lines to make it unique, or set replace_all.")),
        _ => text.replace(&find, &replace),
    };
    Ok(Change { rel: sb.rel(&p), path: p, after: after.into_bytes(), before: Some(bytes) })
}

pub fn apply(sb: &Sandbox, c: &Change) -> Result<(), String> {
    // Re-check: the file or a parent folder may have changed while waiting for approval.
    if sb.resolve_write(&c.rel)? != c.path { return Err(format!("{} moved while waiting. Read it again.", c.rel)); }
    if std::fs::read(&c.path).ok() != c.before { return Err(format!("{} changed on disk while waiting. Read it again.", c.rel)); }
    if let Some(d) = c.path.parent() { std::fs::create_dir_all(d).map_err(|e| e.to_string())?; }
    std::fs::write(&c.path, &c.after).map_err(|e| format!("Could not write {}: {e}", c.rel))
}

fn likeness(a: &str, b: &str) -> f32 {
    let (a, b) = (a.trim(), b.trim());
    if a == b { return 1.0; }
    if a.is_empty() || b.is_empty() { return 0.0; }
    let grams = |s: &str| { let mut v: Vec<[u8; 2]> = s.as_bytes().windows(2).map(|w| [w[0], w[1]]).collect(); v.sort_unstable(); v };
    let (x, y) = (grams(a), grams(b));
    let (mut i, mut j, mut same) = (0, 0, 0);
    while i < x.len() && j < y.len() {
        match x[i].cmp(&y[j]) { std::cmp::Ordering::Less => i += 1, std::cmp::Ordering::Greater => j += 1, _ => { same += 1; i += 1; j += 1 } }
    }
    2.0 * same as f32 / (x.len() + y.len()).max(1) as f32
}

/// The part of the file most like `find`, with line numbers.
fn closest(text: &str, find: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let want: Vec<&str> = find.lines().take(60).collect();
    let Some((ai, anchor)) = want.iter().enumerate().max_by_key(|(_, l)| l.trim().len()) else { return "(none)".into() };
    let mut spots: Vec<(f32, usize)> = lines.iter().enumerate().take(50_000).map(|(i, l)| (likeness(l, anchor), i)).collect();
    spots.sort_by(|a, b| b.0.total_cmp(&a.0));
    let score = |s: usize| want.iter().enumerate().map(|(k, w)| lines.get(s + k).map_or(0.0, |l| likeness(l, w))).sum::<f32>() / want.len() as f32;
    let best = spots.iter().take(25).map(|(_, i)| i.saturating_sub(ai)).map(|s| (score(s), s)).max_by(|a, b| a.0.total_cmp(&b.0));
    match best {
        Some((sc, s)) if sc > 0.3 => {
            let (from, to) = (s.saturating_sub(1), (s + want.len() + 1).min(lines.len()));
            (from..to).map(|i| format!("{}\t{}", i + 1, lines[i])).collect::<Vec<_>>().join("\n")
        }
        _ => "(nothing similar; read the file again)".into(),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiffLine { pub t: char, pub a: Option<u32>, pub b: Option<u32>, pub s: String }
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Diff { pub path: String, pub added: u32, pub removed: u32, pub created: bool, pub lines: Vec<DiffLine> }

pub fn diff(rel: &str, before: Option<&[u8]>, after: &[u8]) -> Diff {
    let old = String::from_utf8_lossy(before.unwrap_or_default()).replace("\r\n", "\n");
    let new = String::from_utf8_lossy(after).replace("\r\n", "\n");
    let mut d = Diff { path: rel.into(), created: before.is_none(), ..Default::default() };
    let td = TextDiff::configure().timeout(std::time::Duration::from_millis(400)).diff_lines(&old, &new);
    for (g, group) in td.grouped_ops(3).iter().enumerate() {
        if g > 0 { d.lines.push(DiffLine { t: '@', a: None, b: None, s: String::new() }); }
        for c in group.iter().flat_map(|op| td.iter_changes(op)) {
            let t = match c.tag() { ChangeTag::Insert => { d.added += 1; '+' } ChangeTag::Delete => { d.removed += 1; '-' } ChangeTag::Equal => ' ' };
            if d.lines.len() < 3000 {
                d.lines.push(DiffLine { t, a: c.old_index().map(|i| i as u32 + 1), b: c.new_index().map(|i| i as u32 + 1), s: c.to_string().trim_end_matches('\n').into() });
            }
        }
    }
    d
}

#[cfg(test)]
mod tests {
    use super::*;
    fn setup(name: &str, body: &str) -> (tempfile::TempDir, Sandbox) {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join(name), body).unwrap();
        let s = Sandbox::new(d.path()).unwrap();
        (d, s)
    }
    #[test]
    fn failed_edit_returns_closest_text() {
        let (_d, s) = setup("a.rs", "fn one() {}\n\nfn total(items: &[u32]) -> u32 {\n    items.iter().sum()\n}\n");
        let e = plan_edit(&s, "a.rs", "fn total(items: &[i32]) -> i32 {\n  items.iter().sum()\n}", "x", false).unwrap_err();
        assert!(e.contains("3\tfn total(items: &[u32]) -> u32 {"), "{e}");
    }
    #[test]
    fn ambiguous_edit_is_refused_unless_all() {
        let (_d, s) = setup("a.txt", "x\nx\n");
        assert!(plan_edit(&s, "a.txt", "x", "y", false).unwrap_err().contains("2 places"));
        assert_eq!(plan_edit(&s, "a.txt", "x", "y", true).unwrap().after, b"y\ny\n");
    }
    #[test]
    fn edits_keep_crlf() {
        let (d, s) = setup("a.txt", "one\r\ntwo\r\nthree\r\n");
        let c = plan_edit(&s, "a.txt", "one\ntwo", "1\n2", false).unwrap();
        apply(&s, &c).unwrap();
        assert_eq!(std::fs::read(d.path().join("a.txt")).unwrap(), b"1\r\n2\r\nthree\r\n");
    }
    #[test]
    fn stale_change_is_not_written() {
        let (d, s) = setup("a.txt", "one");
        let c = plan_edit(&s, "a.txt", "one", "two", false).unwrap();
        std::fs::write(d.path().join("a.txt"), "mine").unwrap();
        assert!(apply(&s, &c).is_err());
        assert_eq!(std::fs::read(d.path().join("a.txt")).unwrap(), b"mine");
    }
    #[test]
    fn tools_refuse_escapes() {
        let (_d, s) = setup("a.txt", "one");
        assert!(read_file(&s, "../x", 1, None).is_err());
        assert!(plan_write(&s, "../x", "").is_err());
        assert!(list_files(&s, "..", None).is_err());
        assert!(search_text(&s, "x", "C:/Windows", None, false).is_err());
    }
    #[test]
    fn search_and_read_and_list() {
        let (d, s) = setup("a.txt", "one\ntwo\nthree\n");
        std::fs::write(d.path().join(".gitignore"), "skip/\n").unwrap();
        std::fs::create_dir(d.path().join("skip")).unwrap();
        std::fs::write(d.path().join("skip/b.txt"), "two").unwrap();
        assert_eq!(search_text(&s, "TWO", ".", None, true).unwrap(), "a.txt:2: two");
        assert_eq!(list_files(&s, ".", Some("*.txt")).unwrap(), "a.txt");
        assert_eq!(read_file(&s, "a.txt", 2, Some(1)).unwrap(), "2\ttwo\n… 1 more lines. Continue with offset 3.");
    }
}
