//! Smart Auto is a small interpreter for project reads. No accepted input is ever
//! passed to a shell. None means ask before running the original command.
use crate::{files::{self, Change}, paths::Sandbox};
use std::fs::{self, OpenOptions};
use std::io::{Read, Seek, Write};
use std::os::windows::{fs::{MetadataExt, OpenOptionsExt}, io::AsRawHandle};
use windows::Win32::{Foundation::HANDLE, Storage::FileSystem::{BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle, FILE_ATTRIBUTE_REPARSE_POINT, FILE_ATTRIBUTE_HIDDEN}};

pub(crate) fn source_file(ch: &Change) -> bool {
    let path = ch.rel.to_ascii_lowercase();
    // Configuration, launchers and package manifests can affect other programs.
    if path.split('/').any(|p| p.starts_with('.') || matches!(p, "node_modules" | "vendor" | "startup" | "hooks"))
        || !matches!(path.rsplit('.').next(), Some("txt" | "md" | "rs" | "ts" | "tsx" | "js" | "jsx" | "svelte" | "vue" | "css" | "html" | "py" | "lua" | "luau" | "c" | "cpp" | "h" | "cs" | "go" | "java" | "rb" | "swift" | "kt"))
        || matches!(path.rsplit('/').next(), Some("build.rs" | "setup.py" | "sitecustomize.py" | "usercustomize.py"))
        || ch.after.contains(&0) { return false; }
    ch.before.as_ref().is_none_or(|old| !old.contains(&0) && std::str::from_utf8(old).is_ok())
}

pub fn additive(ch: &Change) -> bool {
    if !source_file(ch) { return false; }
    let Some(old) = &ch.before else { return true };
    if ch.after.len() <= old.len() { return false; }
    // Prove the result is a single insertion. Do not rely on a truncated line diff.
    let prefix = old.iter().zip(&ch.after).take_while(|(a,b)| a == b).count();
    ch.after.ends_with(&old[prefix..])
}

pub fn apply_addition(sb: &Sandbox, ch: &Change) -> Result<(), String> {
    let stale = || format!("{} changed or is linked. Read it again.", ch.rel);
    if !additive(ch) { return Err(stale()); }
    apply_checked(sb, ch)
}

/// AI-approved replacements get the same exclusive handle and hard-link checks.
pub(crate) fn apply_checked(sb: &Sandbox, ch: &Change) -> Result<(), String> {
    let stale = || format!("{} changed or is linked. Read it again.", ch.rel);
    if !source_file(ch) || sb.resolve_write(&ch.rel)? != ch.path { return Err(stale()); }
    if let Some(dir) = ch.path.parent() { fs::create_dir_all(dir).map_err(|e| e.to_string())?; }
    if sb.resolve_write(&ch.rel)? != ch.path { return Err(stale()); }
    // Require a new file or compare through the same exclusive
    // handle that will be written, including checking for hard links.
    let mut f = OpenOptions::new().read(true).write(true).share_mode(0)
        .create_new(ch.before.is_none()).open(&ch.path).map_err(|e| e.to_string())?;
    if let Some(old) = &ch.before {
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        // SAFETY: f owns the live handle and info is writable for this call.
        unsafe { GetFileInformationByHandle(HANDLE(f.as_raw_handle()), &mut info) }.map_err(|e| e.to_string())?;
        if info.nNumberOfLinks != 1 { return Err(stale()); }
        let mut actual = Vec::new();
        f.read_to_end(&mut actual).map_err(|e| e.to_string())?;
        if &actual != old { return Err(stale()); }
        f.rewind().map_err(|e| e.to_string())?;
    }
    f.write_all(&ch.after).map_err(|e| e.to_string())?;
    if ch.before.as_ref().is_some_and(|old| old.len() > ch.after.len()) {
        f.set_len(ch.after.len() as u64).map_err(|e| e.to_string())?;
    }
    Ok(())
}

type Output = Result<String, String>;

// Keep parsing separate from authorization. A folder grant can only lead to
// one of these native reads. It cannot authorize the original shell input.
pub enum Inspection {
    Done(Output),
    Read(String, ReadOp),
}

pub enum ReadOp {
    File(Option<usize>),
    Exists,
    List(ListOptions),
}

pub struct ListOptions {
    filter: Option<globset::GlobMatcher>, depth: usize, dirs: bool, files: bool,
    force: bool, fields: String, limit: usize,
}

impl ReadOp {
    pub fn run(self, sb: &Sandbox, path: &str) -> Output {
        match self {
            Self::Exists => Ok(if sb.resolve(path)?.exists() { "True" } else { "False" }.into()),
            Self::File(limit) => files::read_file(sb, path, 1, limit),
            Self::List(opts) => listing(sb, path, opts),
        }
    }
}

fn words(input: &str) -> Option<Vec<&str>> {
    let mut rest = input.trim();
    let mut tokens = Vec::new();
    while !rest.is_empty() {
        let token;
        if rest.starts_with(['\'','"']) {
            let quote = rest.chars().next()?;
            (token, rest) = rest[1..].split_once(quote)?;
            if !rest.is_empty() && !rest.starts_with(char::is_whitespace) { return None; }
        } else {
            (token, rest) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
            if token.contains(['\'','"']) { return None; }
        }
        tokens.push(token);
        rest = rest.trim_start();
    }
    Some(tokens)
}

pub fn inspect(sb: &Sandbox, input: &str) -> Option<Inspection> {
    if input.len() > 4096 || input.contains(['\n','\r','&',';','>','<','$','{','}','(',')','\x60','#','@','\0']) { return None; }
    let mut pipe = input.split('|');
    let tokens = words(pipe.next()?)?;
    let (verb, args) = tokens.split_first()?;
    let command = verb.to_ascii_lowercase();
    if matches!(command.as_str(), "get-childitem" | "dir" | "ls" | "gci") {
        return parse_listing(args, pipe);
    }
    if pipe.next().is_some() { return None; }
    match command.as_str() {
        "pwd" | "get-location" if args.is_empty() => Some(Inspection::Done(Ok(sb.root().display().to_string()))),
        "get-content" | "cat" | "type" | "gc" | "test-path" => {
            let mut path = None;
            let mut limit = None;
            let mut it = args.iter();
            while let Some(&arg) = it.next() {
                match arg.to_ascii_lowercase().as_str() {
                    "-path" | "-literalpath" if path.is_none() => path = Some(*it.next()?),
                    "-raw" if command != "test-path" => (),
                    "-first" | "-totalcount" | "-head" if command != "test-path" => limit = Some(it.next()?.parse().ok()?),
                    _ if !arg.starts_with('-') && path.is_none() => path = Some(arg),
                    _ => return None,
                }
            }
            request(path?, if command == "test-path" { ReadOp::Exists } else { ReadOp::File(limit) })
        }
        "git" => crate::git::inspect(sb, args).map(Inspection::Done),
        _ => None,
    }
}

fn request(path: &str, op: ReadOp) -> Option<Inspection> {
    if path.is_empty() || path.starts_with(['\\','/','~']) || path.contains(['*','?','[',']',',','%']) { return None; }
    Some(Inspection::Read(path.into(), op))
}

#[cfg(test)]
pub fn read(sb: &Sandbox, input: &str) -> Option<Output> {
    match inspect(sb, input)? {
        Inspection::Done(out) => Some(out),
        Inspection::Read(path, op) => { sb.resolve(&path).ok()?; Some(op.run(sb, &path)) }
    }
}

fn parse_listing<'a>(args: &[&str], pipe: impl Iterator<Item=&'a str>) -> Option<Inspection> {
    let (mut path, mut filter, mut depth) = (None, None, 0usize);
    let (mut dirs, mut files, mut force, mut name_only) = (false, false, false, false);
    let mut it = args.iter();
    while let Some(&arg) = it.next() {
        match arg.to_ascii_lowercase().as_str() {
            "-path" | "-literalpath" if path.is_none() => path = Some(*it.next()?),
            "-directory" => dirs = true,
            "-file" => files = true,
            "-force" => force = true,
            "-name" => name_only = true,
            "-recurse" if depth == 0 => depth = usize::MAX,
            "-recurse" => (),
            "-depth" => depth = it.next()?.parse().ok()?,
            "-filter" => filter = Some(globset::GlobBuilder::new(it.next()?).case_insensitive(true).build().ok()?.compile_matcher()),
            "-erroraction" if it.next()?.eq_ignore_ascii_case("SilentlyContinue") => (),
            _ if !arg.starts_with('-') && path.is_none() => path = Some(arg),
            _ => return None,
        }
    }
    let mut fields = if name_only { "name" } else { "mode,length,fullname" }.to_owned();
    let mut limit = 500usize;
    for stage in pipe {
        let stage = stage.trim().to_ascii_lowercase();
        let mut opts = stage.split_whitespace();
        match opts.next()? {
            "format-table" | "ft" if matches!(opts.clone().collect::<Vec<_>>().as_slice(), [] | ["-autosize"]) => (),
            "select-object" | "select" => {
                let mut columns = String::new();
                while let Some(s) = opts.next() {
                    match s {
                        "-first" => limit = limit.min(opts.next()?.parse().ok()?),
                        "-property" | "-expandproperty" => (),
                        _ => columns.push_str(s),
                    }
                }
                if !columns.is_empty() { fields = columns; }
            }
            _ => return None,
        }
    }
    if fields.split(',').any(|f| !matches!(f, "mode" | "length" | "name" | "fullname" | "extension" | "psiscontainer" | "lastwritetime")) { return None; }
    request(path.unwrap_or("."), ReadOp::List(ListOptions { filter, depth, dirs, files, force, fields, limit }))
}

fn listing(sb: &Sandbox, path: &str, opts: ListOptions) -> Output {
    let ListOptions { filter, depth, dirs, files, force, fields, limit } = opts;
    let fields = fields.split(',').collect::<Vec<_>>();
    let dir = sb.resolve(path)?;
    if !dir.is_dir() { return Err("Not a directory.".into()); }
    let mut queue = vec![(dir, depth)];
    let mut rows = vec![fields.join("\t")];
    let mut scanned = 0;
    while let Some((dir, depth)) = queue.pop() {
        let entries = fs::read_dir(dir).map_err(|_| "Cannot list directory.")?;
        for e in entries.flatten() {
            scanned += 1;
            if rows.len() > limit || scanned > 20000 { rows.push("… listing limited".into()); return Ok(crate::web::cut(&rows.join("\n"), 32000)); }
            let Ok(m) = e.metadata() else { continue };
            let attr = m.file_attributes();
            if attr & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 || !force && attr & FILE_ATTRIBUTE_HIDDEN.0 != 0 { continue; }
            let p = e.path();
            if m.is_dir() && depth > 0 && !e.file_name().eq_ignore_ascii_case(".git") { queue.push((p.clone(),depth-1)); }
            if dirs && !m.is_dir() || files && !m.is_file() || filter.as_ref().is_some_and(|g| !g.is_match(e.file_name())) { continue; }
            rows.push(fields.iter().map(|field| match *field {
                "mode" => if m.is_dir() { "dir" } else { "file" }.into(),
                "length" => if m.is_file() { m.len().to_string() } else { String::new() },
                "name" => e.file_name().to_string_lossy().into_owned(),
                "fullname" => p.display().to_string(),
                "extension" => p.extension().map(|s|format!(".{}",s.to_string_lossy())).unwrap_or_default(),
                "lastwritetime" => m.modified().map(|t|format!("{t:?}")).unwrap_or_default(),
                _ => m.is_dir().to_string(),
            }).collect::<Vec<_>>().join("\t"));
        }
    }
    Ok(crate::web::cut(&rows.join("\n"), 32000))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_or_compound_input_never_runs_automatically() {
        let d = tempfile::tempdir().unwrap();
        let sb = Sandbox::new(d.path()).unwrap();
        for cmd in [
            "del x", "rm x", "Remove-Item x", "pip install x", "winget install x",
            "npm ci", "npx foo", "cargo build", "npm test", "git clean -fd",
            "Get-ChildItem | Remove-Item", "Get-Content 'x' > out", "pwd\nrm x",
            "ls | Select-Object Name | iex", "Get-Content $(foo)", "pwd && echo hi",
            "Get-ChildItem ..", "cat C:\\Windows\\win.ini", "cat \\\\server\\file",
            "Get-Content x -Encoding utf8", "Get-ChildItem -File; npm i",
        ] { assert!(read(&sb,cmd).is_none(), "{cmd}"); }
    }

    #[test]
    fn project_reads_handle_spaces_and_filters() {
        let d = tempfile::tempdir().unwrap();
        let sb = Sandbox::new(d.path()).unwrap();
        fs::create_dir(d.path().join("two words")).unwrap();
        fs::write(d.path().join("two words/a.txt"),"hello").unwrap();
        let inspect = |cmd| read(&sb, cmd).unwrap().unwrap();
        assert!(inspect("Get-Content -LiteralPath 'two words/a.txt' -Raw").contains("hello"));
        assert!(inspect("Get-ChildItem -Recurse -Depth 1 -Filter *.txt | Select-Object -First 1 FullName | Format-Table -AutoSize").contains("a.txt"));
        assert!(inspect("dir -Directory | Select-Object -ExpandProperty Name").contains("two words"));
        assert_eq!(inspect("Get-Location"),sb.root().display().to_string());
    }

    #[test]
    fn additions_cannot_overwrite_changed_files_or_hard_links() {
        let d = tempfile::tempdir().unwrap();
        let sb = Sandbox::new(d.path()).unwrap();
        let path = d.path().join("file.txt");
        let new = files::plan_write(&sb,"file.txt","added").unwrap();
        fs::write(&path,"old").unwrap();
        assert!(apply_addition(&sb,&new).is_err());
        let edit = files::plan_write(&sb,"file.txt","old plus").unwrap();
        fs::hard_link(&path,d.path().join("alias")).unwrap();
        assert!(apply_addition(&sb,&edit).is_err());
        assert_eq!(fs::read(path).unwrap(),b"old");
    }
}
