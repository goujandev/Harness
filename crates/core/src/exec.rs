//! Runs PowerShell commands inside Job Objects, so stopping one kills its whole process tree.
use serde::Serialize;
use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex, atomic::{AtomicU32, Ordering}};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::{Child, Command};
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
};
use windows::Win32::System::JobObjects::*;
use windows::Win32::System::Threading::{OpenThread, ResumeThread, THREAD_SUSPEND_RESUME};

const NO_WINDOW: u32 = 0x0800_0000;
const SUSPENDED: u32 = 0x0000_0004;
const HEAD: usize = 8_000;
const TAIL: usize = 24_000;

/// Closing the last handle kills everything in the job, even if the app crashes.
pub struct Job(HANDLE);
unsafe impl Send for Job {}
unsafe impl Sync for Job {}

impl Job {
    fn new() -> std::io::Result<Self> {
        unsafe {
            let job = Job(CreateJobObjectW(None, None)?);
            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(job.0, JobObjectExtendedLimitInformation, &info as *const _ as *const _, size_of_val(&info) as u32)?;
            Ok(job)
        }
    }
    pub fn kill(&self) { unsafe { let _ = TerminateJobObject(self.0, 1); } }
    pub fn active(&self) -> u32 {
        let mut info = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
        unsafe {
            let _ = QueryInformationJobObject(Some(self.0), JobObjectBasicAccountingInformation, &mut info as *mut _ as *mut _, size_of_val(&info) as u32, None);
        }
        info.ActiveProcesses
    }
}
impl Drop for Job { fn drop(&mut self) { unsafe { let _ = CloseHandle(self.0); } } }

/// Start suspended, join the job, then resume, so no child can slip out before it is tracked.
pub fn spawn_in_job(cmd: &mut Command) -> std::io::Result<(Child, Job)> {
    let job = Job::new()?;
    let mut child = cmd.creation_flags(NO_WINDOW | SUSPENDED).kill_on_drop(true).spawn()?;
    let joined = unsafe {
        match child.raw_handle() {
            Some(h) => AssignProcessToJobObject(job.0, HANDLE(h as _)).map_err(std::io::Error::from),
            None => Err(std::io::Error::other("process ended early")),
        }
    };
    if let Err(e) = joined.and_then(|_| resume(child.id().unwrap_or(0))) {
        let _ = child.start_kill();
        return Err(e);
    }
    Ok((child, job))
}

fn resume(pid: u32) -> std::io::Result<()> {
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0)?;
        let mut t = THREADENTRY32 { dwSize: size_of::<THREADENTRY32>() as u32, ..Default::default() };
        let (mut found, mut ok) = (false, Thread32First(snap, &mut t).is_ok());
        while ok {
            if t.th32OwnerProcessID == pid && let Ok(h) = OpenThread(THREAD_SUSPEND_RESUME, false, t.th32ThreadID) {
                found |= ResumeThread(h) != u32::MAX;
                let _ = CloseHandle(h);
            }
            ok = Thread32Next(snap, &mut t).is_ok();
        }
        let _ = CloseHandle(snap);
        if found { Ok(()) } else { Err(std::io::Error::other("could not start process")) }
    }
}

/// Keeps the start and end of output, dropping the middle.
#[derive(Default)]
struct Output { head: Vec<u8>, tail: VecDeque<u8>, total: usize }
impl Output {
    fn push(&mut self, b: &[u8]) {
        self.total += b.len();
        let n = b.len().min(HEAD - self.head.len());
        self.head.extend_from_slice(&b[..n]);
        self.tail.extend(&b[n..]);
        let extra = self.tail.len().saturating_sub(TAIL);
        self.tail.drain(..extra);
    }
    fn text(&self) -> String {
        let tail: Vec<u8> = self.tail.iter().copied().collect();
        let gap = self.total - self.head.len() - tail.len();
        let (h, t) = (String::from_utf8_lossy(&self.head), String::from_utf8_lossy(&tail));
        let s = if gap > 0 { format!("{h}\n… {gap} bytes omitted …\n{t}") } else {
            let mut all = self.head.clone(); all.extend(tail); String::from_utf8_lossy(&all).into_owned()
        };
        strip_ansi(&s)
    }
}

fn strip_ansi(s: &str) -> String {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    RE.get_or_init(|| regex::Regex::new(r"\x1b(\[[0-?]*[ -/]*[@-~]|\][^\x07\x1b]*(\x07|\x1b\\))").unwrap()).replace_all(s, "").replace("\r\n", "\n")
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(tag = "state", content = "code", rename_all = "lowercase")]
pub enum State { Running, Exited(i32), Stopped, TimedOut }

pub struct Proc {
    pub id: u32, pub command: String, pub root: PathBuf, pub chat: i64, pub started: u64,
    job: Job, out: Mutex<Output>, state: watch::Sender<State>,
}

impl Proc {
    pub fn text(&self) -> String { self.out.lock().unwrap().text() }
    pub fn state(&self) -> State { *self.state.borrow() }
    fn end(&self, s: State) { self.state.send_if_modified(|c| { let first = *c == State::Running; if first { *c = s; } first }); }
    pub fn stop(&self) { self.end(State::Stopped); self.job.kill(); }
    pub async fn finished(&self) -> State {
        let mut rx = self.state.subscribe();
        rx.wait_for(|s| *s != State::Running).await.map(|s| *s).unwrap_or(State::Stopped)
    }
}

#[derive(Serialize, Clone)]
pub struct ProcInfo { pub id: u32, pub command: String, pub root: PathBuf, pub chat: i64, pub started: u64, #[serde(flatten)] pub state: State }

type Changed = Arc<dyn Fn() + Send + Sync>;
/// Background processes. Dropping or `stop_all` ends every one of them.
pub struct Procs { list: Mutex<BTreeMap<u32, Arc<Proc>>>, next: AtomicU32, changed: Changed }

impl Procs {
    pub fn new(changed: Changed) -> Self { Self { list: Default::default(), next: AtomicU32::new(1), changed } }
    pub fn get(&self, id: u32) -> Option<Arc<Proc>> { self.list.lock().unwrap().get(&id).cloned() }
    pub fn info(&self) -> Vec<ProcInfo> {
        self.list.lock().unwrap().values().map(|p| ProcInfo { id: p.id, command: p.command.clone(), root: p.root.clone(), chat: p.chat, started: p.started, state: p.state() }).collect()
    }
    pub fn stop_all(&self) { for p in self.list.lock().unwrap().values() { p.stop(); } }
    /// Forget finished processes.
    pub fn clear_finished(&self) { self.list.lock().unwrap().retain(|_, p| p.state() == State::Running); (self.changed)(); }

    pub fn start(&self, command: &str, root: &Path, chat: i64) -> Result<Arc<Proc>, String> {
        let p = spawn(command, root, chat, self.next.fetch_add(1, Ordering::Relaxed), true)?;
        self.list.lock().unwrap().insert(p.id, p.clone());
        (self.changed)();
        let (q, changed) = (p.clone(), self.changed.clone());
        tokio::spawn(async move { q.finished().await; changed(); });
        Ok(p)
    }
}

fn spawn(command: &str, root: &Path, chat: i64, id: u32, background: bool) -> Result<Arc<Proc>, String> {
    let script = format!(
        "[Console]::OutputEncoding=[Text.Encoding]::UTF8;$OutputEncoding=[Text.Encoding]::UTF8;$ProgressPreference='SilentlyContinue'\n{command}\n$__ok=$?;if($LASTEXITCODE){{exit $LASTEXITCODE}};if(-not $__ok){{exit 1}};exit 0");
    let mut cmd = Command::new("powershell.exe");
    cmd.args(["-NoLogo", "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command"]).arg(script)
        .current_dir(root).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let (mut child, job) = spawn_in_job(&mut cmd).map_err(|e| format!("Could not start the command: {e}"))?;
    let p = Arc::new(Proc {
        id, command: command.into(), root: root.into(), chat, job, out: Default::default(), state: watch::channel(State::Running).0,
        started: SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()),
    });
    let a = tokio::spawn(pump(child.stdout.take(), p.clone()));
    let b = tokio::spawn(pump(child.stderr.take(), p.clone()));
    let q = p.clone();
    tokio::spawn(async move {
        let code = child.wait().await.ok().and_then(|s| s.code()).unwrap_or(-1);
        if background {
            // The shell may exit while the game or server it launched keeps running.
            while q.job.active() > 0 { tokio::time::sleep(Duration::from_millis(500)).await; }
        }
        let _ = tokio::time::timeout(Duration::from_millis(400), async { let _ = a.await; let _ = b.await; }).await;
        q.end(State::Exited(code));
        q.job.kill();
    });
    Ok(p)
}

async fn pump(r: Option<impl AsyncRead + Unpin>, p: Arc<Proc>) {
    let Some(mut r) = r else { return };
    let mut buf = [0u8; 8192];
    while let Ok(n) = r.read(&mut buf).await {
        if n == 0 { break; }
        p.out.lock().unwrap().push(&buf[..n]);
    }
}

pub struct Finished { pub state: State, pub output: String, pub took: Duration }

/// Run in the foreground until it ends, times out or is cancelled. Nothing it started survives.
pub async fn run(command: &str, root: &Path, timeout: Duration, cancel: &CancellationToken) -> Result<Finished, String> {
    let t = Instant::now();
    let p = spawn(command, root, 0, 0, false)?;
    tokio::select! {
        _ = p.finished() => {}
        _ = cancel.cancelled() => p.stop(),
        _ = tokio::time::sleep(timeout) => { p.end(State::TimedOut); p.job.kill(); }
    }
    Ok(Finished { state: p.state(), output: p.text(), took: t.elapsed() })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn alive(pid: u32) -> bool {
        let o = std::process::Command::new("tasklist").args(["/FI", &format!("PID eq {pid}"), "/NH", "/FO", "CSV"]).output().unwrap();
        String::from_utf8_lossy(&o.stdout).contains(&format!("\"{pid}\""))
    }
    /// Starts a grandchild and records its pid.
    const TREE: &str = "$p = Start-Process ping -ArgumentList '-n','120','127.0.0.1' -PassThru -WindowStyle Hidden; Set-Content pid.txt $p.Id; Start-Sleep 120";
    async fn grandchild(dir: &Path) -> u32 {
        for _ in 0..150 {
            if let Some(p) = std::fs::read_to_string(dir.join("pid.txt")).ok().and_then(|s| s.trim().parse().ok()) { return p; }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("grandchild never started");
    }
    async fn assert_dead(pid: u32) {
        for _ in 0..20 { if !alive(pid) { return; } tokio::time::sleep(Duration::from_millis(100)).await; }
        panic!("grandchild {pid} survived");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn cancel_kills_whole_tree() {
        let d = tempfile::tempdir().unwrap();
        let (c, dir) = (CancellationToken::new(), d.path().to_path_buf());
        let c2 = c.clone();
        let t = tokio::spawn(async move { run(TREE, &dir, Duration::from_secs(60), &c2).await.unwrap() });
        let pid = grandchild(d.path()).await;
        assert!(alive(pid));
        let at = Instant::now();
        c.cancel();
        assert_eq!(t.await.unwrap().state, State::Stopped);
        assert!(at.elapsed() < Duration::from_secs(1));
        assert_dead(pid).await;
    }
    #[tokio::test(flavor = "multi_thread")]
    async fn background_stop_all_kills_tree() {
        let d = tempfile::tempdir().unwrap();
        let ps = Procs::new(Arc::new(|| {}));
        let p = ps.start(TREE, d.path(), 1).unwrap();
        let pid = grandchild(d.path()).await;
        ps.stop_all();
        assert_eq!(p.state(), State::Stopped);
        assert_dead(pid).await;
    }
    #[tokio::test(flavor = "multi_thread")]
    async fn times_out() {
        let r = run("Start-Sleep 30", &std::env::temp_dir(), Duration::from_millis(900), &CancellationToken::new()).await.unwrap();
        assert_eq!(r.state, State::TimedOut);
    }
    #[tokio::test(flavor = "multi_thread")]
    async fn exit_codes_folder_unicode_and_quotes() {
        let d = tempfile::tempdir().unwrap();
        let go = |s: &'static str| { let p = d.path().to_path_buf(); async move { run(s, &p, Duration::from_secs(30), &CancellationToken::new()).await.unwrap() } };
        let (a, b, c, e) = tokio::join!(go("Write-Output \"a 'b' é\"; (Get-Location).Path"), go("cmd /c exit 7"), go("Get-Item nope.txt"), go("cmd /c 'echo oops 1>&2'"));
        assert_eq!(a.state, State::Exited(0));
        assert!(a.output.starts_with("a 'b' é\n") && a.output.contains(d.path().file_name().unwrap().to_str().unwrap()), "{}", a.output);
        assert_eq!(b.state, State::Exited(7));
        assert_eq!(c.state, State::Exited(1));
        assert!(e.output.contains("oops"));
    }
    #[tokio::test(flavor = "multi_thread")]
    async fn huge_output_is_truncated() {
        let r = run("'x' * 300000; 'the end'", &std::env::temp_dir(), Duration::from_secs(30), &CancellationToken::new()).await.unwrap();
        assert!(r.output.len() < HEAD + TAIL + 100 && r.output.contains("omitted") && r.output.contains("the end"));
    }
}
