//! User-picked recordings stay on disk. A random local key controls playback.
//! Messages carry portable frames and speech, never a path that an imported
//! database or a model response could turn into permission to read a file.
use super::{Eng, R, blocking, dictation};
use harness_core::{
    agent::Engine,
    images,
    model::{Frame, Video},
    paths::{Sandbox, plain},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fs::{self, File},
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    process::Stdio,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU8, Ordering},
    },
    time::{Duration, UNIX_EPOCH},
};
use tauri::{
    AppHandle, State,
    http::{Request, Response},
    ipc::Channel,
};
use tauri_plugin_opener::OpenerExt;
use tokio::{io::AsyncReadExt, process::Command, sync::Semaphore};
use uuid::Uuid;

const MISSING: &str = "The original recording was moved or changed. Attach it again to play it.";
const DECODE: &str =
    "Couldn’t decode this recording. Try an MP4 with H.264 or HEVC video and AAC audio.";
const CANCELLED: &str = "Video preparation cancelled.";
const MAX_SECONDS: f64 = 3600.;
const MAX_BYTES: u64 = 16 * 1024 * 1024 * 1024;
const PART: u64 = 2 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
struct Source {
    path: PathBuf,
    size: u64,
    modified: u128,
    mime: String,
}

fn local(path: &Path) -> bool {
    matches!(path.components().next(), Some(std::path::Component::Prefix(p)) if matches!(p.kind(), std::path::Prefix::Disk(_)))
        && path.is_absolute()
}

fn info(path: &Path) -> R<(u64, u128)> {
    let m = fs::metadata(path).map_err(|_| MISSING)?;
    if !m.is_file() || m.len() < 12 || m.len() > MAX_BYTES {
        return Err("Choose a local recording up to 16 GB.".into());
    }
    let time = m
        .modified()
        .map_err(|_| MISSING)?
        .duration_since(UNIX_EPOCH)
        .map_err(|_| MISSING)?;
    Ok((m.len(), time.as_nanos()))
}

pub struct Media {
    refs: PathBuf,
    resources: PathBuf,
    work: Mutex<HashMap<String, Arc<AtomicU8>>>,
    limit: Semaphore,
    previews: Mutex<HashMap<String, tempfile::TempPath>>,
    // Chosen destinations are local to the current session, outside backups,
    // tool output and provider messages. A model cannot supply these paths.
    saved: Mutex<HashMap<String, PathBuf>>,
}

impl Media {
    pub fn active(&self) -> bool {
        !self.work.lock().unwrap().is_empty()
    }

    pub fn new(data: &Path, resources: PathBuf) -> Self {
        Self {
            refs: data.join("recordings"),
            resources: resources.join("resources"),
            work: Mutex::default(),
            limit: Semaphore::new(2),
            previews: Mutex::default(),
            saved: Mutex::default(),
        }
    }

    /// Called only from the file picker, an explicit drop or a chosen @ reference.
    pub fn attach(&self, path: &Path) -> R<Value> {
        if !local(path) {
            return Err("Select a recording on a local drive.".into());
        }
        let path = plain(&fs::canonicalize(path).map_err(|_| MISSING)?);
        if !local(&path) {
            return Err("Select a recording on a local drive.".into());
        }
        let (size, modified) = info(&path)?;
        let mut header = [0; 12];
        File::open(&path)
            .and_then(|mut f| f.read_exact(&mut header))
            .map_err(|_| MISSING)?;
        let mime = if &header[4..8] == b"ftyp" {
            "video/mp4"
        } else if header.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]) {
            "video/webm"
        } else {
            return Err(DECODE.into());
        };
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let id = Uuid::new_v4().simple().to_string();
        let entry = Source {
            path,
            size,
            modified,
            mime: mime.into(),
        };
        let err = "Couldn’t save the local recording reference.";
        fs::create_dir_all(&self.refs).map_err(|_| err)?;
        let file = File::create_new(self.refs.join(&id)).map_err(|_| err)?;
        serde_json::to_writer(file, &entry).map_err(|_| err)?;
        Ok(json!({"video": {"id": id, "name": name}}))
    }

    fn source(&self, id: &str) -> R<Source> {
        if id.len() != 32 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(MISSING.into());
        }
        let file = File::open(self.refs.join(id)).map_err(|_| MISSING)?;
        let src: Source = serde_json::from_reader(file.take(64 * 1024)).map_err(|_| MISSING)?;
        if !local(&src.path)
            || plain(&fs::canonicalize(&src.path).map_err(|_| MISSING)?) != src.path
            || info(&src.path)? != (src.size, src.modified)
        {
            return Err(MISSING.into());
        }
        Ok(src)
    }

    /// Serve only bounded byte ranges. Seeking in a large OBS recording must not
    /// copy gigabytes through IPC or load the full video in the renderer.
    pub fn stream(&self, req: Request<Vec<u8>>) -> Response<Vec<u8>> {
        let reply = Response::builder()
            .header("accept-ranges", "bytes")
            .header("cache-control", "no-store")
            .header("x-content-type-options", "nosniff");
        let failure = || Response::builder().status(404).body(vec![]).unwrap();
        if req.method() != "GET" && req.method() != "HEAD" {
            return failure();
        }
        let key = req.uri().path().trim_start_matches('/');
        let (path, mime) = if let Some(id) = key.strip_suffix("/preview") {
            match self.previews.lock().unwrap().get(id) {
                Some(path) => (path.to_path_buf(), "video/mp4".to_owned()),
                None => return failure(),
            }
        } else {
            let Ok(source) = self.source(key) else {
                return failure();
            };
            (source.path, source.mime)
        };
        let Ok(mut f) = File::open(path) else {
            return failure();
        };
        let Ok(meta) = f.metadata() else {
            return failure();
        };
        let size = meta.len();
        let range = req.headers().get("range").and_then(|h| h.to_str().ok());
        let Some((start, end)) = bytes_range(range, size) else {
            return reply
                .status(416)
                .header("content-range", format!("bytes */{size}"))
                .body(vec![])
                .unwrap();
        };
        let len = end - start + 1;
        let mut bytes = vec![];
        if req.method() != "HEAD"
            && (f.seek(SeekFrom::Start(start)).is_err()
                || f.take(len).read_to_end(&mut bytes).is_err()
                || bytes.len() as u64 != len)
        {
            return failure();
        }
        let mut result = reply
            .header("content-type", mime)
            .header("content-length", len);
        if range.is_some() || len < size {
            result = result
                .status(206)
                .header("content-range", format!("bytes {start}-{end}/{size}"));
        }
        result.body(bytes).unwrap()
    }

    fn job(&self, key: String) -> R<Job<'_>> {
        let mut jobs = self.work.lock().unwrap();
        if jobs.contains_key(&key) {
            return Err("This recording is already being prepared.".into());
        }
        let flag = Arc::new(AtomicU8::new(0));
        jobs.insert(key.clone(), flag.clone());
        Ok(Job {
            media: self,
            key,
            flag,
        })
    }
}

fn bytes_range(header: Option<&str>, size: u64) -> Option<(u64, u64)> {
    let end = size.checked_sub(1)?;
    let Some(header) = header else {
        return Some((0, end.min(PART - 1)));
    };
    let (a, b) = header.strip_prefix("bytes=")?.split_once('-')?;
    if a.is_empty() {
        let count = b.parse::<u64>().ok()?.min(PART).min(size);
        return (count > 0).then_some((size - count, end));
    }
    let start = a.parse::<u64>().ok()?;
    let last = if b.is_empty() {
        end
    } else {
        end.min(b.parse::<u64>().ok()?)
    };
    (start <= last).then(|| (start, last.min(start.saturating_add(PART - 1))))
}

struct Job<'a> {
    media: &'a Media,
    key: String,
    flag: Arc<AtomicU8>,
}
impl Drop for Job<'_> {
    fn drop(&mut self) {
        self.media.work.lock().unwrap().remove(&self.key);
    }
}
impl Job<'_> {
    async fn cancelled(&self) {
        while self.flag.load(Ordering::Acquire) != dictation::CANCEL {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    fn command(&self, probe: bool, source: &Source, seek: Option<f64>) -> Command {
        let dir = self.media.resources.join("media");
        let mut cmd = Command::new(dir.join(if probe { "ffprobe.exe" } else { "ffmpeg.exe" }));
        cmd.current_dir(&dir)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .args([
                "-v",
                "error",
                "-max_alloc",
                "134217728",
                "-protocol_whitelist",
                "file",
                "-f",
                if source.mime == "video/mp4" {
                    "mov"
                } else {
                    "matroska"
                },
            ]);
        if !probe {
            cmd.args(["-nostdin", "-threads", "4", "-filter_threads", "2"]);
            if let Some(s) = seek {
                cmd.arg("-ss").arg(format!("{s:.3}"));
            }
        }
        cmd.arg("-i").arg(&source.path);
        cmd
    }

    // Some streaming WebM/MKV writers omit Duration. Remux timestamps only,
    // with an upper time bound and no output file or re-encoding.
    async fn duration(&self, source: &Source, meta: &Value) -> R<f64> {
        let reported = meta["format"]["duration"]
            .as_str()
            .and_then(|s| s.parse::<f64>().ok());
        if let Some(value) = reported.filter(|d| d.is_finite() && *d > 0.) {
            return Ok(value);
        }
        let mut scan = self.command(false, source, None);
        scan.args([
            "-t",
            "3601",
            "-map",
            "0:v:0",
            "-c",
            "copy",
            "-f",
            "null",
            "-",
            "-progress",
            "pipe:1",
            "-nostats",
        ]);
        let bytes = run(scan, 128_000, 75).await?;
        String::from_utf8_lossy(&bytes)
            .lines()
            .rev()
            .find_map(|line| line.strip_prefix("out_time_us=")?.parse::<u64>().ok())
            .filter(|&us| us > 0)
            .map(|us| us as f64 / 1_000_000.)
            .ok_or_else(|| DECODE.into())
    }

    async fn analyze(
        &self,
        e: Arc<Engine>,
        id: String,
        source: Source,
        progress: Channel<String>,
    ) -> R<Video> {
        let _slot = self.media.limit.acquire().await.map_err(|_| CANCELLED)?;
        let _ = progress.send("Reading video".into());
        let mut probe = self.command(true, &source, None);
        probe.args([
            "-show_entries",
            "stream=codec_type,width,height:format=duration",
            "-of",
            "json",
        ]);
        let meta: Value =
            serde_json::from_slice(&run(probe, 64_000, 30).await?).map_err(|_| DECODE)?;
        let duration = self.duration(&source, &meta).await?;
        if duration > MAX_SECONDS {
            return Err("Choose a clip up to one hour long.".into());
        }
        let streams = meta["streams"].as_array().ok_or(DECODE)?;
        let track = streams
            .iter()
            .find(|s| s["codec_type"] == "video")
            .ok_or(DECODE)?;
        let w = track["width"].as_u64().unwrap_or_default();
        let h = track["height"].as_u64().unwrap_or_default();
        if !(1..=8192).contains(&w) || !(1..=8192).contains(&h) || w * h > 36_000_000 {
            return Err("This recording’s frame size isn’t supported.".into());
        }
        let audio = streams.iter().any(|s| s["codec_type"] == "audio");
        let mut captures = vec![];
        let times = sample_times(duration);
        let mut previous = 0;
        for (i, &seconds) in times.iter().enumerate() {
            if self.flag.load(Ordering::Acquire) == dictation::CANCEL {
                return Err(CANCELLED.into());
            }
            let _ = progress.send(format!("Sampling frame {} of {}", i + 1, times.len()));
            let mut frame = self.command(false, &source, Some(seconds));
            frame.args(["-map","0:v:0","-frames:v","1","-vf",
                "scale=w='min(iw,1440)':h='min(ih,900)':force_original_aspect_ratio=decrease:force_divisible_by=2",
                "-c:v","mjpeg","-q:v","3","-f","image2pipe","pipe:1"]);
            let Ok(data) = run(frame, 4_000_000, 30).await else {
                continue;
            };
            if data.is_empty() {
                continue;
            }
            // Skip identical frames in recordings of a static window.
            let checksum = std::hash::BuildHasher::hash_one(
                &std::hash::BuildHasherDefault::<std::hash::DefaultHasher>::default(),
                &data,
            );
            if previous == checksum {
                continue;
            }
            previous = checksum;
            captures.push((seconds, data));
        }
        let voice = self.media.resources.join("dictation");
        let mut transcript = String::new();
        if audio {
            for start in (0..duration.ceil() as usize).step_by(60) {
                if self.flag.load(Ordering::Acquire) == dictation::CANCEL {
                    return Err(CANCELLED.into());
                }
                let _ = progress.send(format!(
                    "Transcribing locally · {}/{}",
                    1 + start / 60,
                    (duration / 60.).ceil() as usize
                ));
                let mut sound = self.command(false, &source, Some(start as f64));
                sound.args([
                    "-map",
                    "0:a:0",
                    "-t",
                    "60",
                    "-ac",
                    "1",
                    "-ar",
                    "16000",
                    "-c:a",
                    "pcm_s16le",
                    "-f",
                    "s16le",
                    "pipe:1",
                ]);
                let Ok(pcm) = run(sound, 2_000_000, 60).await else {
                    continue;
                };
                let words = dictation::caption(&voice, &pcm, start, &self.flag).await?;
                if !words.is_empty() {
                    if !transcript.is_empty() {
                        transcript.push('\n');
                    }
                    transcript += &words;
                }
            }
        }
        if self.flag.load(Ordering::Acquire) == dictation::CANCEL {
            return Err(CANCELLED.into());
        }
        if captures.is_empty() && transcript.is_empty() {
            return Err(DECODE.into());
        }
        self.media.source(&id)?;
        let _ = progress.send("Finishing preview".into());
        let frames = blocking(move || {
            captures
                .into_iter()
                .map(|(seconds, data)| {
                    let jpg = images::prepare(&data)?;
                    Ok(Frame {
                        id: e.store.add_image(&jpg)?,
                        seconds,
                    })
                })
                .collect::<R<Vec<_>>>()
        })
        .await?;
        let name = source
            .path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        Ok(Video {
            id,
            name,
            frames,
            transcript,
            duration,
        })
    }
}

// Endpoints include the start and end of a screen recording. Timestamps refer
// to the sampled moments, not the coarser one-minute audio windows.
fn sample_times(duration: f64) -> Vec<f64> {
    if duration < 1. {
        return vec![0.];
    }
    let count = (duration / 12.).ceil().clamp(3., 12.) as usize;
    (0..count)
        .map(|i| (duration - 0.32) * i as f64 / (count - 1) as f64)
        .collect()
}

async fn run(mut cmd: Command, max: u64, seconds: u64) -> R<Vec<u8>> {
    let (mut child, _job) = harness_core::exec::spawn_in_job(&mut cmd)
        .map_err(|_| "Couldn’t start the local video decoder. Check the Alloy installation.")?;
    let stdout = child.stdout.take().ok_or(DECODE)?;
    let work = async move {
        let mut data = vec![];
        stdout
            .take(max + 1)
            .read_to_end(&mut data)
            .await
            .map_err(|_| DECODE)?;
        if data.len() as u64 > max || !child.wait().await.map_err(|_| DECODE)?.success() {
            return Err(DECODE.into());
        }
        Ok(data)
    };
    tokio::time::timeout(Duration::from_secs(seconds), work)
        .await
        .map_err(|_| "Video decoding timed out.")?
}

type Library<'a> = State<'a, Arc<Media>>;

#[tauri::command]
pub async fn analyze_video(
    media: Library<'_>,
    e: Eng<'_>,
    id: String,
    progress: Channel<String>,
) -> R<Video> {
    let source = media.source(&id)?;
    let job = media.job(id.clone())?;
    tokio::select! {
        result = job.analyze(e.inner().clone(), id, source, progress) => result,
        _ = job.cancelled() => Err(CANCELLED.into())
    }
}

/// Most recordings stream directly. WebView2 can lack an HEVC decoder even
/// when OBS records HEVC. Only make a temporary H.264 copy if playback fails.
#[tauri::command]
pub async fn compatible_video(media: Library<'_>, id: String) -> R<()> {
    let source = media.source(&id)?;
    if media.previews.lock().unwrap().contains_key(&id) {
        return Ok(());
    }
    let job = media.job(format!("{id}/preview"))?;
    let encode = async {
        let _slot = media.limit.acquire().await.map_err(|_| CANCELLED)?;
        let tmp = tempfile::Builder::new()
            .prefix("alloy-preview-")
            .suffix(".mp4")
            .tempfile()
            .map_err(|_| "Couldn’t create a temporary video preview.")?
            .into_temp_path();
        let mut video = job.command(false, &source, None);
        video.args(["-map","0:v:0","-map","0:a:0?","-t","3600","-vf",
            "fps=24,scale=w='min(iw,1280)':h='min(ih,720)':force_original_aspect_ratio=decrease:force_divisible_by=2,format=nv12",
            "-c:v","h264_mf","-b:v","2200k","-c:a","aac","-ac","2","-b:a","128k","-movflags","+faststart","-f","mp4","-y"]).arg(&tmp);
        run(video, 4096, 900).await?;
        media.previews.lock().unwrap().insert(id, tmp);
        Ok(())
    };
    tokio::select! {
        result = encode => result,
        _ = job.cancelled() => Err(CANCELLED.into())
    }
}

#[tauri::command]
pub fn cancel_video(media: Library<'_>, id: String, preview: bool) {
    let key = if preview {
        format!("{id}/preview")
    } else {
        id.clone()
    };
    if let Some(flag) = media.work.lock().unwrap().get(&key) {
        flag.store(dictation::CANCEL, Ordering::Release);
    }
    if preview {
        media.previews.lock().unwrap().remove(&id);
    }
}

#[tauri::command]
pub async fn reveal_video(app: AppHandle, media: Library<'_>, id: String) -> R<()> {
    let source = media.source(&id)?;
    app.opener()
        .reveal_item_in_dir(source.path)
        .map_err(|e| e.to_string())
}

fn project_path(e: &Engine, folder: &str, path: &str) -> R<PathBuf> {
    if !local(Path::new(folder)) || !e.store.folders()?.iter().any(|f| f == folder) {
        return Err("Open the project to preview this file.".into());
    }
    let relative = Path::new(path);
    let allowed = !path.starts_with(['/', '\\'])
        && !path.contains(['?', '*', '\0'])
        && !relative
            .components()
            .any(|s| matches!(s, std::path::Component::ParentDir))
        && (!relative.has_root() || local(relative));
    if !allowed || path.len() > 4096 {
        return Err("Only local images in the project can be previewed.".into());
    }
    let file = Sandbox::new(Path::new(folder))?.resolve(path)?;
    if !local(&file) {
        return Err("Only local images in the project can be previewed.".into());
    }
    Ok(file)
}

#[tauri::command]
pub async fn project_image(e: Eng<'_>, folder: String, path: String) -> R<tauri::ipc::Response> {
    let engine = e.inner().clone();
    blocking(move || {
        images::preview(&project_path(&engine, &folder, &path)?).map(tauri::ipc::Response::new)
    })
    .await
}

#[tauri::command]
pub async fn reveal_image(app: AppHandle, e: Eng<'_>, folder: String, path: String) -> R<()> {
    let file = project_path(&e, &folder, &path)?;
    if !file.is_file() {
        return Err("The original image is no longer here.".into());
    }
    app.opener()
        .reveal_item_in_dir(file)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn reveal_saved_image(app: AppHandle, media: Library<'_>, id: String) -> R<()> {
    let path = media
        .saved
        .lock()
        .unwrap()
        .get(&id)
        .cloned()
        .ok_or("Save this image first.")?;
    if !path.is_file() {
        return Err("The saved image is no longer here.".into());
    }
    app.opener()
        .reveal_item_in_dir(path)
        .map_err(|e| e.to_string())
}

/// Saving an in-chat image always goes through a user-chosen destination.
/// The OS file dialog handles explicit overwrite confirmation.
#[tauri::command]
pub async fn save_image(
    app: AppHandle,
    e: Eng<'_>,
    media: Library<'_>,
    id: String,
) -> R<Option<String>> {
    use tauri_plugin_dialog::DialogExt;
    let engine = e.inner().clone();
    let media = media.inner().clone();
    blocking(move || {
        let (mime, data) = engine
            .store
            .image(&id)
            .ok_or("Image no longer available.")?;
        let ext = match &*mime {
            "image/jpeg" => "jpg",
            "image/png" => "png",
            "image/webp" => "webp",
            "image/gif" => "gif",
            _ => return Err("Unsupported image format.".into()),
        };
        let Some(file) = app
            .dialog()
            .file()
            .set_file_name(format!("Alloy.{ext}"))
            .add_filter("Image", &[ext])
            .blocking_save_file()
        else {
            return Ok(None);
        };
        let path = file.into_path().map_err(|_| "Use a local file.")?;
        if !path
            .extension()
            .is_some_and(|x| x.eq_ignore_ascii_case(ext))
        {
            return Err(format!("Choose a .{ext} filename."));
        }
        fs::write(&path, data).map_err(|_| "Couldn’t save the image to that folder.")?;
        let location = path.to_string_lossy().to_string();
        media.saved.lock().unwrap().insert(id, path);
        Ok(Some(location))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    #[ignore = "set ALLOY_TEST_RECORDINGS to local paths containing speech"]
    async fn local_recordings() {
        let paths = std::env::var_os("ALLOY_TEST_RECORDINGS").unwrap();
        let temp = tempfile::tempdir().unwrap();
        let media = Media::new(temp.path(), env!("CARGO_MANIFEST_DIR").into());
        let engine = Engine::new(
            harness_core::store::Store::memory().unwrap(),
            Arc::new(|_| {}),
            Arc::new(|_| None),
        );
        for path in std::env::split_paths(&paths) {
            let item = media.attach(&path).unwrap();
            let id = item["video"]["id"].as_str().unwrap().to_string();
            let source = media.source(&id).unwrap();
            let job = media.job(id.clone()).unwrap();
            let result = job
                .analyze(engine.clone(), id, source, Channel::new(|_| Ok(())))
                .await
                .unwrap();
            println!(
                "{:.1}s, {} frames, {} words",
                result.duration,
                result.frames.len(),
                result.transcript.split_whitespace().count()
            );
            assert!(!result.frames.is_empty());
            assert!(result.transcript.split_whitespace().count() > 5);
            for frame in result.frames {
                let (mime, bytes) = engine.store.image(&frame.id).unwrap();
                assert_eq!(mime, "image/jpeg");
                assert!(bytes.len() > 1000);
            }
        }
    }
    #[test]
    fn bounded_ranges_support_scrubbing_and_reject_invalid_ranges() {
        assert_eq!(bytes_range(Some("bytes=12-20"), 17), Some((12, 16)));
        assert_eq!(bytes_range(Some("bytes=0-"), u64::MAX), Some((0, PART - 1)));
        assert_eq!(bytes_range(Some("bytes=-5"), 15), Some((10, 14)));
        assert_eq!(bytes_range(Some("bytes=-22"), 15), Some((0, 14)));
        for s in [
            "bytes=15-30",
            "bytes=-0",
            "bytes=-",
            "bytes=3-5,8-9",
            "bytes=2-1",
            "bytes=//",
        ] {
            assert_eq!(bytes_range(Some(s), 15), None);
        }
        assert_eq!(bytes_range(None, 0), None);
    }
    #[tokio::test]
    async fn local_clip_yields_timed_speech_and_pictures_without_a_network() {
        let temp = tempfile::tempdir().unwrap();
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let media = Media::new(temp.path(), root.into());
        let engine = Engine::new(
            harness_core::store::Store::memory().unwrap(),
            Arc::new(|_| {}),
            Arc::new(|_| None),
        );
        let item = media
            .attach(&root.join("tests/fixtures/recording.mp4"))
            .unwrap();
        let id = item["video"]["id"].as_str().unwrap().to_string();
        let source = media.source(&id).unwrap();
        let job = media.job(id.clone()).unwrap();
        let d = job.duration(&source, &json!({})).await.unwrap();
        assert!((10.5..12.).contains(&d));
        let clip = job
            .analyze(engine, id, source, Channel::new(|_| Ok(())))
            .await
            .unwrap();
        assert!((clip.duration - d).abs() < 0.3);
        assert!(clip.frames.len() >= 2);
        assert!(clip.transcript.starts_with("[00:"));
        assert!(
            clip.transcript
                .to_ascii_lowercase()
                .contains("what your country can do for you")
        );
    }
    #[test]
    fn sampling_is_bounded_and_includes_both_ends() {
        for d in [0.2, 1., 7., 17., 300., 900., 3600.] {
            let t = sample_times(d);
            assert!(t.len() <= 12 && !t.is_empty());
            assert_eq!(t[0], 0.);
            assert!(t.iter().all(|s| *s >= 0. && *s < d));
            assert!(t.last().unwrap() >= &(d - 1.));
        }
    }
    #[test]
    fn only_a_selected_unchanged_file_can_be_streamed() {
        let temp = tempfile::tempdir().unwrap();
        let media = Media::new(temp.path(), temp.path().into());
        let src = temp.path().join("a clip.mp4");
        fs::write(&src, b"0000ftypisom1234").unwrap();
        let r = media.attach(&src).unwrap();
        let id = r["video"]["id"].as_str().unwrap();
        assert_eq!(id.len(), 32);
        let request = |key: &str| {
            Request::builder()
                .uri(format!("http://media.localhost/{key}"))
                .header("range", "bytes=4-7")
                .body(vec![])
                .unwrap()
        };
        let response = media.stream(request(id));
        assert_eq!(response.status(), 206);
        assert_eq!(response.headers()["content-range"], "bytes 4-7/16");
        assert_eq!(response.body(), b"ftyp");
        assert_eq!(media.stream(request("../a.mp4")).status(), 404);
        fs::write(&src, b"0000ftypisom12345").unwrap();
        assert_eq!(media.stream(request(id)).status(), 404);
    }
}
