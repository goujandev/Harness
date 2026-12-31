//! Read-only git views plus commit. Nothing here pushes, resets or discards.
use crate::files::{Diff, DiffLine};
use serde::Serialize;
use std::path::Path;
use tokio::process::Command;

#[derive(Serialize, Default, Debug)]
pub struct Status { pub repo: bool, pub branch: String, pub files: Vec<Changed> }
#[derive(Serialize, Debug, PartialEq)]
pub struct Changed { pub path: String, pub code: String }

// Smart Auto reads ordinary project-root repositories in process. No executable
// lookup, Git aliases, external diff drivers or repository-provided commands.
fn project_repo(sb: &crate::paths::Sandbox) -> Option<git2::Repository> {
    let dir = sb.resolve(".git").ok()?;
    if dir != sb.root().join(".git") || !dir.is_dir() { return None; }
    let repo = git2::Repository::open(sb.root()).ok()?;
    if std::fs::canonicalize(repo.workdir()?).ok()? != std::fs::canonicalize(sb.root()).ok()? { return None; }
    Some(repo)
}

fn local_status(repo: &git2::Repository) -> Result<Status, git2::Error> {
    let head = repo.find_reference("HEAD")?;
    let branch = head.symbolic_target()?.unwrap_or("HEAD").trim_start_matches("refs/heads/").to_string();
    let mut opts = git2::StatusOptions::new();
    opts.include_untracked(true).recurse_untracked_dirs(true).exclude_submodules(true).update_index(false);
    let mut files = Vec::new();
    for entry in repo.statuses(Some(&mut opts))?.iter().take(2000) {
        let s = entry.status();
        let code = if s.is_wt_new() { "??".into() } else if s.is_conflicted() { "UU".into() } else {
            let index = if s.is_index_new() { "A" } else if s.is_index_deleted() { "D" } else if s.is_index_modified() { "M" } else if s.is_index_typechange() { "T" } else { "" };
            let work = if s.is_wt_deleted() { "D" } else if s.is_wt_modified() { "M" } else if s.is_wt_typechange() { "T" } else { "" };
            format!("{index}{work}")
        };
        files.push(Changed { code, path: entry.path()?.into() });
    }
    Ok(Status { repo: true, branch, files })
}

pub fn smart_status(sb: &crate::paths::Sandbox) -> Status {
    project_repo(sb).and_then(|r| local_status(&r).ok()).unwrap_or_default()
}

pub(crate) fn inspect(sb: &crate::paths::Sandbox, args: &[&str]) -> Option<Result<String, String>> {
    let repo = project_repo(sb)?;
    let result = match args {
        ["status"] | ["status", "-s" | "--short" | "--porcelain" | "--porcelain=v1" | "-sb"] => {
            local_status(&repo).map(|s| {
                let mut out = format!("Branch {} (project only, submodules excluded)\n", s.branch);
                for f in s.files { out += &format!("{} {}\n", f.code, f.path); }
                out
            })
        }
        ["branch", "--show-current"] | ["rev-parse", "--abbrev-ref", "HEAD"] => {
            repo.find_reference("HEAD").and_then(|h| Ok(h.symbolic_target()?.unwrap_or("HEAD").trim_start_matches("refs/heads/").into()))
        }
        ["rev-parse", "--show-toplevel"] => Ok(sb.root().display().to_string()),
        ["rev-parse", "HEAD"] => repo.head().and_then(|h| h.peel_to_commit()).map(|c| c.id().to_string()),
        ["diff"] | ["diff", "--cached" | "--staged"] => {
            let mut opts = git2::DiffOptions::new();
            opts.ignore_submodules(true);
            let diff = if args.len() == 1 { repo.diff_index_to_workdir(None, Some(&mut opts)) } else {
                let tree = repo.head().and_then(|h| h.peel_to_tree()).ok()?;
                repo.diff_tree_to_index(Some(&tree), None, Some(&mut opts))
            };
            diff.and_then(|diff| {
                let mut out = String::new();
                diff.print(git2::DiffFormat::Patch, |_, _, line| {
                    if out.len() <= 32000 {
                        if matches!(line.origin(), ' ' | '+' | '-') { out.push(line.origin()); }
                        out.push_str(&String::from_utf8_lossy(line.content()));
                    }
                    true
                })?;
                Ok(out)
            })
        }
        _ => return None,
    };
    Some(result.map(|s| crate::web::cut(&s, 32000)).map_err(|e| e.to_string()))
}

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
        let sb = crate::paths::Sandbox::new(r).unwrap();
        let smart = |cmd| crate::smart::read(&sb,cmd).unwrap().unwrap();
        assert!(smart("git status --short").contains("a b.txt"));
        assert!(smart("git diff").contains("+two"));
        assert_eq!(smart("git branch --show-current"), "main");
        for cmd in ["git diff --output=x", "git status; git clean -fd", "git -c foo=x status", "git push"] {
            assert!(crate::smart::read(&sb,cmd).is_none());
        }
        assert_eq!((x.added, x.removed), (1, 1));
        assert!(status(r).await.files.contains(&Changed { path: "other.txt".into(), code: "??".into() }));
    }
    #[test]
    fn warns_on_risky_git() {
        assert!(risky("git -C x push origin main").is_some() && risky("npm test; git reset --hard").is_some());
        assert!(risky("git status").is_none() && risky("npm run push").is_none());
    }
}
