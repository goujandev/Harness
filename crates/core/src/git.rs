//! Read-only git views plus commit. Nothing here pushes, resets or discards.
use crate::files::{Diff, DiffLine};
use serde::Serialize;
use std::path::Path;
use tokio::process::Command;

#[derive(Serialize, Default, Debug)]
pub struct Status { pub repo: bool, pub branch: String, pub files: Vec<Changed> }
#[derive(Serialize, Debug, PartialEq)]
pub struct Changed { pub path: String, pub code: String }

async fn git(root: &Path, args: &[&str]) -> Result<String, String> {
    // Settings that could make a read-only command run a program are turned off.
    let o = Command::new("git").args(["-c", "core.fsmonitor=false", "-c", "core.quotepath=false"]).args(args).current_dir(root)
        .env("GIT_OPTIONAL_LOCKS", "0").env("GIT_TERMINAL_PROMPT", "0").creation_flags(0x0800_0000).kill_on_drop(true).stdin(std::process::Stdio::null())
        .output().await.map_err(|_| "Git is not installed.".to_string())?;
    if o.status.success() { Ok(String::from_utf8_lossy(&o.stdout).into_owned()) } else { Err(String::from_utf8_lossy(&o.stderr).trim().to_string()) }
}

pub async fn status(root: &Path) -> Status {
    let Ok(out) = git(root, &["status", "--porcelain=v1", "-b", "-z", "--untracked-files=all", "--", "."]).await else { return Status::default() };
    let mut s = Status { repo: true, ..Default::default() };
    let mut parts = out.split('\0');
    while let Some(p) = parts.next() {
        if let Some(b) = p.strip_prefix("## ") {
            s.branch = b.strip_prefix("No commits yet on ").unwrap_or(b).split("...").next().unwrap_or("").into();
        } else if p.len() > 3 {
            if p.starts_with(['R', 'C']) { parts.next(); }
            if s.files.len() < 2000 { s.files.push(Changed { code: p[..2].trim().into(), path: p[3..].into() }); }
        }
    }
    s
}

async fn top(root: &Path) -> Result<std::path::PathBuf, String> { Ok(git(root, &["rev-parse", "--show-toplevel"]).await?.trim().into()) }

pub async fn diff(root: &Path, path: &str) -> Result<Diff, String> {
    let top = top(root).await?;
    let head = git(&top, &["show", "--no-textconv", &format!("HEAD:{path}")]).await.ok();
    let now = crate::paths::Sandbox::new(&top)?.resolve(path).ok().and_then(|p| std::fs::read(p).ok()).unwrap_or_default();
    if crate::files::is_binary(&now) { return Ok(Diff { path: path.into(), lines: vec![DiffLine { t: '@', a: None, b: None, s: "Binary file".into() }], ..Default::default() }); }
    Ok(crate::files::diff(path, head.as_deref().map(str::as_bytes), &now))
}

pub async fn patch(root: &Path) -> Result<String, String> {
    let mut p = git(root, &["diff", "--no-ext-diff", "--no-textconv", "HEAD", "--", "."]).await.unwrap_or_default();
    for f in status(root).await.files.iter().filter(|f| f.code == "??") { p += &format!("\nnew file: {}", f.path); }
    Ok(crate::web::cut(&p, 30_000))
}

pub async fn commit(root: &Path, paths: &[String], message: &str) -> Result<String, String> {
    if message.trim().is_empty() || paths.is_empty() { return Err("Choose files and write a message first.".into()); }
    let top = top(root).await?;
    let list: Vec<&str> = paths.iter().map(String::as_str).collect();
    git(&top, &[&["--literal-pathspecs", "add", "-A", "--"], &list[..]].concat()).await?;
    git(&top, &[&["--literal-pathspecs", "commit", "-m", message, "--"], &list[..]].concat()).await?;
    Ok(git(&top, &["rev-parse", "--short", "HEAD"]).await?.trim().into())
}

/// Commands that can lose or publish work get an extra warning when approval is asked.
pub fn risky(command: &str) -> Option<String> {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| regex::Regex::new(r"(?i)\bgit\b[^;|&\n]*\b(push|reset|restore|checkout|switch|clean|rebase|stash|branch\s+-d|filter-branch)\b").unwrap());
    let what = re.captures(command)?.get(1)?.as_str().to_lowercase();
    Some(if what == "push" { "This publishes commits to a remote.".into() } else { format!("git {what} can discard work.") })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn status_diff_commit() {
        let d = tempfile::tempdir().unwrap();
        let r = d.path();
        assert!(!status(r).await.repo);
        git(r, &["init", "-b", "main"]).await.unwrap();
        for (k, v) in [("user.name", "t"), ("user.email", "t@example.com"), ("core.autocrlf", "false"), ("commit.gpgsign", "false")] { git(r, &["config", k, v]).await.unwrap(); }
        std::fs::write(r.join("a b.txt"), "one\n").unwrap();
        std::fs::write(r.join("other.txt"), "x\n").unwrap();
        let s = status(r).await;
        assert_eq!((s.branch.as_str(), s.files.len()), ("main", 2));
        commit(r, &["a b.txt".into()], "first").await.unwrap();
        std::fs::write(r.join("a b.txt"), "two\n").unwrap();
        let x = diff(r, "a b.txt").await.unwrap();
        assert_eq!((x.added, x.removed), (1, 1));
        assert!(status(r).await.files.contains(&Changed { path: "other.txt".into(), code: "??".into() }));
    }
    #[test]
    fn warns_on_risky_git() {
        assert!(risky("git -C x push origin main").is_some() && risky("npm test; git reset --hard").is_some());
        assert!(risky("git status").is_none() && risky("npm run push").is_none());
    }
}
