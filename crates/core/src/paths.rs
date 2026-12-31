//! Keeps file tools inside the chosen folder, resolving links before checking.
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Sandbox { root: PathBuf }

/// Remove the \\?\ prefix so paths are readable and usable by other programs.
pub fn plain(p: &Path) -> PathBuf {
    let s = p.to_string_lossy();
    match s.strip_prefix(r"\\?\") {
        Some(r) if !r.starts_with("UNC\\") => PathBuf::from(r),
        Some(r) => PathBuf::from(format!(r"\\{}", &r[4..])),
        None => p.to_path_buf(),
    }
}

fn bad_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
    let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
        || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && stem.as_bytes()[3].is_ascii_digit());
    device || name.contains(':') || name.ends_with('.') || name.ends_with(' ')
}

impl Sandbox {
    pub fn new(root: &Path) -> Result<Self, String> {
        let real = std::fs::canonicalize(root).map_err(|_| format!("Folder not found: {}", root.display()))?;
        if !real.is_dir() { return Err("That is not a folder.".into()); }
        Ok(Self { root: real })
    }
    pub fn root(&self) -> PathBuf { plain(&self.root) }

    /// Resolve a path that may not exist yet. Fails if its real location is outside the folder.
    pub fn resolve(&self, path: &str) -> Result<PathBuf, String> {
        self.resolve_candidate(path, false)
    }

    /// Only for constructing a read prompt. Never use this as authorization.
    pub(crate) fn read_candidate(&self, path: &str) -> Option<PathBuf> {
        let path = path.trim();
        if path.is_empty() || path.starts_with(['\\', '/']) || path.contains(['*', '?', '\0']) { return None; }
        if let Some(Component::Prefix(p)) = Path::new(path).components().next()
            && (!matches!(p.kind(), std::path::Prefix::Disk(_)) || !Path::new(path).is_absolute()) { return None; }
        let real = self.resolve_candidate(path, true).ok()?;
        if !matches!(real.components().next(), Some(Component::Prefix(p)) if matches!(p.kind(), std::path::Prefix::Disk(_))) { return None; }
        Some(real)
    }

    fn resolve_candidate(&self, path: &str, for_prompt: bool) -> Result<PathBuf, String> {
        let outside = || format!("Blocked: {path} is outside the project folder.");
        let given = Path::new(path.trim());
        let mut full = plain(&self.root);
        for c in given.components() {
            match c {
                Component::Prefix(_) => full = PathBuf::from(c.as_os_str()),
                Component::RootDir => full.push(c.as_os_str()),
                Component::CurDir => {}
                Component::ParentDir => { if !full.pop() { return Err(outside()); } }
                Component::Normal(n) => {
                    if bad_name(&n.to_string_lossy()) { return Err(format!("Not a valid file name: {path}")); }
                    full.push(n);
                }
            }
        }
        if !full.is_absolute() { return Err(outside()); }
        // Find the deepest part that exists (links count as existing), then resolve it for real.
        let (mut existing, mut rest) = (full.clone(), Vec::new());
        while std::fs::symlink_metadata(&existing).is_err() {
            rest.push(existing.file_name().ok_or_else(outside)?.to_owned());
            if !existing.pop() { return Err(outside()); }
        }
        let mut real = std::fs::canonicalize(&existing).map_err(|_| outside())?;
        if !for_prompt && !real.starts_with(&self.root) { return Err(outside()); }
        real.extend(rest.iter().rev());
        Ok(plain(&real))
    }

    /// Like `resolve`, but also refuses git internals, where a write could run code later.
    pub fn resolve_write(&self, path: &str) -> Result<PathBuf, String> {
        let p = self.resolve(path)?;
        if p == self.root() { return Err("That is the project folder itself.".into()); }
        if self.rel(&p).split('/').any(|c| c.eq_ignore_ascii_case(".git")) {
            return Err("Blocked: file tools cannot change the .git folder.".into());
        }
        Ok(p)
    }

    pub fn rel(&self, p: &Path) -> String {
        let r = p.strip_prefix(self.root()).unwrap_or(p).to_string_lossy().replace('\\', "/");
        if r.is_empty() { ".".into() } else { r }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn setup() -> (tempfile::TempDir, Sandbox) {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("proj/src")).unwrap();
        std::fs::create_dir_all(d.path().join("proj-secret")).unwrap();
        std::fs::write(d.path().join("proj/src/a.txt"), "a").unwrap();
        std::fs::write(d.path().join("proj-secret/s.txt"), "s").unwrap();
        let s = Sandbox::new(&d.path().join("proj")).unwrap();
        (d, s)
    }
    #[test]
    fn allows_inside() {
        let (_d, s) = setup();
        for p in ["src/a.txt", "src\\a.txt", "./src/../src/a.txt", "new/deep/file.rs", "SRC/A.TXT"] {
            s.resolve(p).unwrap_or_else(|e| panic!("{p}: {e}"));
        }
        let abs = s.root().join("src/a.txt");
        assert_eq!(s.rel(&s.resolve(abs.to_str().unwrap()).unwrap()), "src/a.txt");
    }
    #[test]
    fn blocks_escapes() {
        let (d, s) = setup();
        let sibling = d.path().join("proj-secret/s.txt");
        for p in ["..", "../proj-secret/s.txt", "src/../../proj-secret/s.txt", "new/../../x", "C:/Windows/win.ini", "/Windows/win.ini",
            "C:Windows", r"\\server\share\x", r"\\?\C:\Windows\win.ini", r"\\.\PhysicalDrive0", "src/a.txt:stream", "NUL", "src/con.txt",
            sibling.to_str().unwrap()] {
            assert!(s.resolve(p).is_err(), "{p} was allowed");
        }
    }
    #[test]
    fn blocks_junctions() {
        let (d, s) = setup();
        let link = d.path().join("proj").join("link");
        let ok = std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(&link).arg(d.path().join("proj-secret")).output().unwrap();
        assert!(ok.status.success());
        for p in ["link", "link/s.txt", "link/new.txt", "link/a/b.txt"] { assert!(s.resolve(p).is_err(), "{p} was allowed"); }
        std::fs::remove_dir_all(d.path().join("proj-secret")).unwrap();
        assert!(s.resolve("link/new.txt").is_err(), "dangling junction was allowed");
    }
    #[test]
    fn git_folder_is_read_only() {
        let (_d, s) = setup();
        assert!(s.resolve(".git/config").is_ok());
        for p in [".git/hooks/pre-commit", ".GIT/config", "sub/.git/config", "."] { assert!(s.resolve_write(p).is_err(), "{p}"); }
        assert!(s.resolve_write(".gitignore").is_ok());
    }
}
