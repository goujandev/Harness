//! Subscription connections invoke the user's official, signed-in clients.
//! Project operations must come back as ordinary Alloy tool requests, including
//! reads. An isolated Codex image request can return pixels, never project actions.
mod claude;
mod codex;
mod protocol;

use crate::api::{ApiError, Reply};
use crate::exec::{Job, spawn_in_job};
use crate::model::{Discovery, Limit, Model, Provider, ProviderKind, Settings};
use serde_json::Value;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{ExitStatus, Stdio};
use std::time::Duration;
use tempfile::TempDir;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::process::Command;
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;

const METADATA: Duration = Duration::from_secs(30);
const TURN: Duration = Duration::from_secs(900);
const MAX_OUTPUT: u64 = 32 * 1024 * 1024;
const IO_ERROR: &str = "The CLI stopped responding. Check its installation and sign-in.";
const UNSAFE_RESULT: &str = "The CLI attempted a native tool. Alloy stopped this response. Check your CLI version and managed policies.";

pub async fn discover(provider: &Provider, settings: &Settings) -> Result<Discovery, String> {
    let client = Client::locate(provider.kind)?;
    timeout(METADATA, async {
        client.authenticate().await?;
        let (entries, limits, status) = match provider.kind {
            ProviderKind::Codex => {
                let (entries, limits) = codex::metadata(&client, true).await?;
                (entries, limits, "Signed in with ChatGPT")
            }
            ProviderKind::Claude => (claude::models(&client).await?, vec![], "Signed in with Claude"),
            ProviderKind::Api => return Err("Select a subscription connection.".into()),
        };
        let models = crate::catalog::models(settings, provider, &entries);
        Ok(Discovery { models, status: status.into(), limits })
    }).await.map_err(|_| "The CLI timed out while checking models.")?
}

pub async fn limits(provider: &Provider) -> Result<Vec<Limit>, String> {
    if provider.kind != ProviderKind::Codex { return Ok(vec![]); }
    let client = Client::locate(provider.kind)?;
    timeout(METADATA, async {
        client.authenticate().await?;
        Ok(codex::metadata(&client, false).await?.1)
    }).await.map_err(|_| "The CLI timed out checking usage.")?
}

pub async fn complete(
    provider: &Provider, model: &Model, effort: &str, messages: Value, tools: &[Value], cancel: &CancellationToken,
) -> Result<Reply, ApiError> {
    let client = Client::locate(provider.kind).map_err(ApiError::Rejected)?;
    tokio::select! {
        biased;
        _ = cancel.cancelled() => Err(ApiError::Stopped),
        result = timeout(TURN, client.turn(model, effort, messages, tools)) => {
            result.map_err(|_| ApiError::Rejected("The CLI request timed out.".into()))?.map_err(ApiError::Rejected)
        }
    }
}

pub async fn generate_image(model: &Model, prompt: &str, refs: Vec<(String, Vec<u8>)>, cancel: &CancellationToken) -> Result<Reply, String> {
    let client = Client::locate(ProviderKind::Codex)?;
    tokio::select! {
        biased;
        _ = cancel.cancelled() => Err("Image generation stopped.".into()),
        result = timeout(TURN, codex::generate(&client, model, prompt, refs)) => {
            result.map_err(|_| "Image generation timed out.".to_owned())?
        }
    }
}

struct Client {
    exe: PathBuf,
    kind: ProviderKind,
    work: TempDir,
    #[cfg(test)]
    fixture: Option<PathBuf>,
}

impl Drop for Client {
    fn drop(&mut self) {
        // Windows sometimes releases the CLI's image or directory handles a
        // few milliseconds after its process exits. TempDir only tries once.
        // The path here belongs exclusively to this freshly created TempDir.
        for ms in [2, 4, 8, 16, 32, 64] {
            match std::fs::remove_dir_all(self.work.path()) {
                Ok(()) => { self.work.disable_cleanup(true); return; }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return,
                Err(_) => std::thread::sleep(Duration::from_millis(ms)),
            }
        }
    }
}

struct Output {
    status: ExitStatus,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

/// On Windows, initiating process termination can return while the child still
/// holds its current directory open. Wait briefly for those handles on cancel
/// before TempDir tries to remove the directory and any image attachments.
struct CliJob(Job);
impl Drop for CliJob {
    fn drop(&mut self) {
        if self.0.active() == 0 { return; }
        self.0.kill();
        for _ in 0..50 {
            if self.0.active() == 0 { break; }
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}

impl Client {
    fn locate(kind: ProviderKind) -> Result<Self, String> {
        let path = std::env::var_os("PATH").unwrap_or_default();
        let mut directories = std::env::split_paths(&path).filter(|dir| dir.is_absolute()).collect::<Vec<_>>();
        if let Some(home) = std::env::var_os("USERPROFILE") {
            directories.push(Path::new(&home).join(".local").join("bin"));
        }
        let exe = directories.iter().find_map(|dir| binary(kind, dir)).ok_or(match kind {
            ProviderKind::Codex => "Install the official Codex CLI, run codex login with ChatGPT and restart Alloy.",
            ProviderKind::Claude => "Install Claude Code, run claude auth login with a Claude subscription and restart Alloy.",
            _ => "This connection is an API.",
        })?;
        let work = tempfile::Builder::new().prefix("alloy-cli-").tempdir()
            .map_err(|_| "Could not create an isolated working folder for the CLI.")?;
        Ok(Self { exe, kind, work, #[cfg(test)] fixture: None })
    }

    /// Avoid the active project, shell shims, configured gateways and inherited
    /// API credentials. Login storage remains owned and read only by the CLI.
    fn command(&self, args: &[OsString]) -> Command {
        let mut cmd = Command::new(&self.exe);
        cmd.env_clear();
        for name in [
            "SystemRoot", "SystemDrive", "WINDIR", "ComSpec", "ProgramFiles", "ProgramFiles(x86)",
            "ProgramData", "LOCALAPPDATA", "APPDATA", "USERPROFILE", "USERNAME", "HOMEDRIVE", "HOMEPATH",
            "HOME", "PATH", "PATHEXT", "TEMP", "TMP", "LANG", "LC_ALL", "PROCESSOR_ARCHITECTURE",
            "NUMBER_OF_PROCESSORS", "CODEX_HOME", "CLAUDE_CONFIG_DIR",
        ] {
            if let Some(v) = std::env::var_os(name) { cmd.env(name, v); }
        }
        #[cfg(test)] {
            cmd.env("CODEX_HOME", self.work.path()).env("CLAUDE_CONFIG_DIR", self.work.path());
            if let Some(path) = &self.fixture { cmd.arg(path); }
        }
        cmd.env("DISABLE_AUTOUPDATER", "1")
            .env("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1")
            .env("NO_COLOR", "1")
            .args(args).current_dir(self.work.path()).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        cmd
    }

    async fn run(&self, args: &[OsString], input: &[u8]) -> Result<Output, String> {
        Self::execute(self.command(args), input).await
    }

    async fn execute(mut command: Command, input: &[u8]) -> Result<Output, String> {
        let (mut child, job) = spawn_in_job(&mut command).map_err(|e| format!("Could not start the CLI. {e}"))?;
        let _job = CliJob(job);
        let mut stdin = child.stdin.take().ok_or(IO_ERROR)?;
        let stdout = child.stdout.take().ok_or(IO_ERROR)?;
        let stderr = child.stderr.take().ok_or(IO_ERROR)?;
        let write = async move {
            stdin.write_all(input).await?;
            stdin.shutdown().await
        };
        // Drain both streams while writing large attachments. Dropping this
        // future on timeout/stop closes the Windows job and its whole tree.
        let ((), stdout, stderr, status) = tokio::try_join!(
            write, bounded(stdout), bounded(stderr), child.wait()
        ).map_err(|_| IO_ERROR)?;
        Ok(Output { status, stdout, stderr })
    }

    async fn authenticate(&self) -> Result<(), String> {
        match self.kind {
            ProviderKind::Codex => codex::authenticate(self).await,
            ProviderKind::Claude => claude::authenticate(self).await,
            _ => Err("Select a subscription connection.".into()),
        }
    }

    async fn turn(&self, model: &Model, effort: &str, messages: Value, tools: &[Value]) -> Result<Reply, String> {
        let id = model.remote();
        if id.is_empty() || id.starts_with('-') || id.chars().any(|c| c.is_control() || c.is_whitespace()) {
            return Err("Check the exact model ID in Settings.".into());
        }
        if !effort.is_empty() && !effort.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return Err("Check this model’s reasoning options in Settings.".into());
        }
        timeout(METADATA, self.authenticate()).await.map_err(|_| "The CLI timed out checking your sign-in.")??;
        let input = protocol::Input::new(messages, tools)?;
        match self.kind {
            ProviderKind::Codex => codex::turn(self, model, effort, input, tools).await,
            ProviderKind::Claude => claude::turn(self, model, effort, input, tools).await,
            _ => Err("Select a subscription connection.".into()),
        }
    }
}

async fn bounded(reader: impl AsyncRead + Unpin) -> std::io::Result<Vec<u8>> {
    let mut buffer = vec![];
    reader.take(MAX_OUTPUT + 1).read_to_end(&mut buffer).await?;
    if buffer.len() as u64 > MAX_OUTPUT { return Err(std::io::Error::other("CLI response too large")); }
    Ok(buffer)
}

fn binary(kind: ProviderKind, dir: &Path) -> Option<PathBuf> {
    let name = match kind {
        ProviderKind::Codex => "codex.exe",
        ProviderKind::Claude => "claude.exe",
        ProviderKind::Api => return None,
    };
    let direct = dir.join(name);
    if direct.is_file() { return Some(direct); }
    // Official npm installations put a .cmd shim on PATH. Resolve its native
    // target directly so no argument is ever interpreted by a command shell.
    if kind == ProviderKind::Codex {
        let package = dir.join("node_modules/@openai/codex");
        let (platform, arch) = if cfg!(target_arch = "aarch64") { ("arm64", "aarch64") } else { ("x64", "x86_64") };
        let native = format!("node_modules/@openai/codex-win32-{platform}");
        for root in [package.join(&native), dir.join(&native), package] {
            for sub in ["bin", "codex"] {
                let candidate = root.join(format!("vendor/{arch}-pc-windows-msvc/{sub}/codex.exe"));
                if candidate.is_file() { return Some(candidate); }
            }
        }
    }
    None
}

fn args(values: &[&str]) -> Vec<OsString> { values.iter().map(OsString::from).collect() }

/// Raw tool logs, access tokens and untrusted provider errors never go to the
/// renderer. Classify failures using only fixed public messages.
fn failure(kind: ProviderKind, output: &[u8]) -> String {
    let name = match kind { ProviderKind::Codex => "Codex", ProviderKind::Claude => "Claude Code", _ => "CLI" };
    let s = String::from_utf8_lossy(output).to_ascii_lowercase();
    let message = if s.contains("limit exceeded") || s.contains("rate_limit") || s.contains("usage limit") || s.contains("credits_required") {
        "reached an account limit. Check your remaining usage in the CLI."
    } else if s.contains("context length") || s.contains("context window") || s.contains("context_length") {
        "reported that the request exceeds the context window."
    } else if s.contains("login") || s.contains("sign in") || s.contains("unauthorized") || s.contains("not logged") {
        "needs you to sign in again with your subscription."
    } else if s.contains("unexpected argument") || s.contains("unknown option") || s.contains("unknown feature") {
        "does not support the required options. Update the official CLI and try again."
    } else if s.contains("model") && (s.contains("not found") || s.contains("not supported") || s.contains("unavailable")) {
        "cannot use the selected model. Check its exact ID and availability on your plan."
    } else {
        "could not complete the request. Check the CLI version, connection and model access."
    };
    format!("{name} {message}")
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod loopback;
