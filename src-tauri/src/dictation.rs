//! Offline dictation. One recording at a time, never saved to the chat or to disk.
use cpal::{FromSample, Sample};
#[cfg(not(feature = "desktop-tests"))]
use cpal::{
    SampleFormat, SizedSample,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use std::{
    io::Cursor,
    path::Path,
    process::Stdio,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU8, Ordering},
    },
    time::{Duration, Instant},
};
use tauri::{Manager, State, WebviewWindow, ipc::Channel};
use tokio::{io::AsyncWriteExt, process::Command};

const LISTENING: u8 = 0;
const FINISH: u8 = 1;
pub(crate) const CANCEL: u8 = 2;
const MAX_SECONDS: usize = 300;
const UPDATE: Duration = Duration::from_millis(80);
const MODEL: &str = "ggml-base.en-q8_0.bin";
const DETECTOR: &str = "ggml-silero-v6.2.0.bin";
const INSTALL_ERROR: &str = "Offline dictation files are missing. Reinstall Alloy to restore them.";
const INPUT_ERROR: &str =
    "Can't open the microphone. Check your Windows input device and microphone privacy settings.";
const NO_SPEECH: &str = "No speech detected. Check the microphone and try again.";

struct Take {
    id: String,
    action: Arc<AtomicU8>,
}

// Also release the device if the command future is dropped while capture is running.
struct Session<'a> {
    owner: &'a Dictation,
    action: Arc<AtomicU8>,
}

impl Drop for Session<'_> {
    fn drop(&mut self) {
        self.action.store(CANCEL, Ordering::Release);
        self.owner.0.lock().unwrap().take();
    }
}

#[derive(Default)]
pub struct Dictation(Mutex<Option<Take>>);

impl Dictation {
    pub fn active(&self) -> bool {
        self.0.lock().unwrap().is_some()
    }

    pub fn cancel(&self) {
        if let Some(take) = self.0.lock().unwrap().as_ref() {
            take.action.store(CANCEL, Ordering::Release);
        }
    }

    fn begin(&self, id: String) -> Result<Session<'_>, String> {
        let mut current = self.0.lock().unwrap();
        if current.is_some() {
            return Err("A recording is already in progress.".into());
        }
        let action = Arc::new(AtomicU8::new(LISTENING));
        *current = Some(Take {
            id,
            action: action.clone(),
        });
        Ok(Session {
            owner: self,
            action,
        })
    }

    fn stop(&self, id: &str, discard: bool) {
        if let Some(take) = self.0.lock().unwrap().as_ref().filter(|t| t.id == id) {
            // A late Stop must never undo a cancellation.
            take.action
                .fetch_max(if discard { CANCEL } else { FINISH }, Ordering::AcqRel);
        }
    }
}

#[derive(serde::Serialize)]
pub struct Progress {
    transcribing: bool,
    seconds: u64,
    level: f32,
}

#[tauri::command]
pub fn end_dictation(state: State<'_, Dictation>, id: String, discard: bool) {
    state.stop(&id, discard);
}

#[tauri::command]
pub async fn dictate(
    window: WebviewWindow,
    state: State<'_, Dictation>,
    id: String,
    events: Channel<Progress>,
) -> Result<String, String> {
    let session = state.begin(id)?;
    // A close-to-tray event may have raced the initial async IPC. Never
    // activate the device when there is no visible recording indicator.
    if !window.is_visible().unwrap_or(false) || window.is_minimized().unwrap_or(true) {
        return Ok(String::new());
    }
    let dir = window
        .path()
        .resource_dir()
        .map_err(|_| INSTALL_ERROR)?
        .join("resources/dictation");
    let exe = engine();
    if ![exe, MODEL, DETECTOR]
        .iter()
        .all(|file| dir.join(file).is_file())
    {
        return Err(INSTALL_ERROR.into());
    }
    let signal = session.action.clone();
    let audio = tauri::async_runtime::spawn_blocking(move || capture(signal, events))
        .await
        .map_err(|_| INPUT_ERROR)?;
    if session.action.load(Ordering::Acquire) == CANCEL {
        return Ok(String::new());
    }
    transcribe(&dir, exe, audio?, &session.action).await
}

#[derive(Default)]
struct Recording {
    samples: Vec<i16>,
    peak: f32,
}

impl Recording {
    fn append<T: Sample>(&mut self, data: &[T], channels: usize, limit: usize)
    where
        f32: FromSample<T>,
    {
        for frame in data
            .chunks_exact(channels)
            .take(limit.saturating_sub(self.samples.len()))
        {
            let mono = frame.iter().map(|&s| f32::from_sample(s)).sum::<f32>() / channels as f32;
            let value = if mono.is_finite() {
                mono.clamp(-1., 1.)
            } else {
                0.
            };
            self.peak = self.peak.max(value.abs());
            self.samples.push((value * i16::MAX as f32) as i16);
        }
    }
}

#[cfg(not(feature = "desktop-tests"))]
fn input<T: SizedSample>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    recording: Arc<Mutex<Recording>>,
    failed: Arc<AtomicBool>,
) -> Result<cpal::Stream, String>
where
    f32: FromSample<T>,
{
    let channels = config.channels as usize;
    let limit = config.sample_rate.0 as usize * MAX_SECONDS;
    device
        .build_input_stream(
            config,
            move |data: &[T], _| recording.lock().unwrap().append(data, channels, limit),
            move |_| failed.store(true, Ordering::Release),
            None,
        )
        .map_err(|_| INPUT_ERROR.into())
}

#[cfg(not(feature = "desktop-tests"))]
fn open_input(
    recording: Arc<Mutex<Recording>>,
    failed: Arc<AtomicBool>,
    action: &AtomicU8,
) -> Result<(Option<cpal::Stream>, u32), String> {
    let device = cpal::default_host()
        .default_input_device()
        .ok_or("No default microphone found.")?;
    let supported = device.default_input_config().map_err(|_| INPUT_ERROR)?;
    let config = supported.config();
    let rate = config.sample_rate.0;
    if config.channels == 0 || !(8_000..=192_000).contains(&rate) {
        return Err("Unsupported microphone format. Try another Windows input device.".into());
    }
    if action.load(Ordering::Acquire) == CANCEL {
        return Ok((None, rate));
    }
    let stream = match supported.sample_format() {
        SampleFormat::U8 => input::<u8>,
        SampleFormat::I16 => input::<i16>,
        SampleFormat::I32 => input::<i32>,
        SampleFormat::I64 => input::<i64>,
        SampleFormat::F32 => input::<f32>,
        _ => return Err("Unsupported microphone sample format.".into()),
    }(&device, &config, recording, failed)?;
    stream.play().map_err(|_| INPUT_ERROR)?;
    Ok((Some(stream), rate))
}

// The isolated WebView2 test build has no path to a physical microphone.
// Only replace the sample source. IPC, stop, cancellation, WAV encoding,
// packaged resources, speech recognition and draft insertion run normally.
#[cfg(feature = "desktop-tests")]
fn open_input(
    recording: Arc<Mutex<Recording>>,
    _failed: Arc<AtomicBool>,
    _action: &AtomicU8,
) -> Result<(Option<cpal::Stream>, u32), String> {
    let data = include_bytes!("../tests/fixtures/dictation.wav");
    let mut reader = hound::WavReader::new(Cursor::new(data)).map_err(|_| INPUT_ERROR)?;
    let spec = reader.spec();
    let samples = reader
        .samples::<i16>()
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| INPUT_ERROR)?;
    recording.lock().unwrap().append(
        &samples,
        usize::from(spec.channels),
        spec.sample_rate as usize * MAX_SECONDS,
    );
    Ok((None, spec.sample_rate))
}

fn capture(action: Arc<AtomicU8>, events: Channel<Progress>) -> Result<Vec<u8>, String> {
    if action.load(Ordering::Acquire) == CANCEL {
        return Ok(Vec::new());
    }
    let recording = Arc::new(Mutex::new(Recording::default()));
    let failed = Arc::new(AtomicBool::new(false));
    let (stream, rate) = open_input(recording.clone(), failed.clone(), &action)?;
    let started = Instant::now();
    let mut last_packet = started;
    let mut count = 0;
    loop {
        let (samples, peak) = {
            let mut audio = recording.lock().unwrap();
            (audio.samples.len(), std::mem::take(&mut audio.peak))
        };
        if samples != count {
            count = samples;
            last_packet = Instant::now();
        }
        let signal = action.load(Ordering::Acquire);
        if signal == CANCEL {
            return Ok(Vec::new());
        }
        if failed.load(Ordering::Acquire) || last_packet.elapsed() > Duration::from_secs(4) {
            return Err("Microphone disconnected or stopped providing audio.".into());
        }
        let seconds = started.elapsed().as_secs();
        if signal == FINISH || seconds >= MAX_SECONDS as u64 || count >= rate as usize * MAX_SECONDS
        {
            break;
        }
        // Send only the level and elapsed time to the UI. Never send recorded audio.
        events
            .send(Progress {
                transcribing: false,
                seconds,
                level: (peak * 4.).sqrt().min(1.),
            })
            .map_err(|_| "The dictation window closed.")?;
        std::thread::sleep(UPDATE);
    }
    drop(stream);
    events
        .send(Progress {
            transcribing: true,
            seconds: started.elapsed().as_secs(),
            level: 0.,
        })
        .map_err(|_| "The dictation window closed.")?;
    let samples = std::mem::take(&mut recording.lock().unwrap().samples);
    encode(&samples, rate)
}

// Trim long quiet edges, leaving a quarter second around speech. Reject silent
// takes and isolated clicks before the decoder can invent text for them.
fn encode(samples: &[i16], rate: u32) -> Result<Vec<u8>, String> {
    trimmed_audio(samples, rate).map(|(wav, _)| wav)
}

/// Return the trimmed start in milliseconds so the video player can seek to
/// the same place the speech recognizer saw, including long quiet intros.
fn trimmed_audio(samples: &[i16], rate: u32) -> Result<(Vec<u8>, u64), String> {
    let block = rate as usize / 100;
    let (mut first, mut last, mut voiced) = (samples.len(), 0, 0);
    for (i, chunk) in samples.chunks(block).enumerate() {
        let energy: i64 = chunk.iter().map(|&x| i64::from(x).pow(2)).sum();
        if energy > 100_i64.pow(2) * chunk.len() as i64 {
            first = first.min(i * block);
            last = (i + 1) * block;
            voiced += 1;
        }
    }
    if voiced < 5 {
        return Err(NO_SPEECH.into());
    }
    let margin = rate as usize / 4;
    let start = first.saturating_sub(margin);
    let speech = &samples[start..samples.len().min(last + margin)];
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: rate,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    // Keep the actual device rate. The bundled engine resamples to 16 kHz.
    let mut bytes = Vec::with_capacity(speech.len() * 2 + 44);
    let error = |_| "Couldn't prepare the recorded audio.";
    let mut writer = hound::WavWriter::new(Cursor::new(&mut bytes), spec).map_err(error)?;
    for &sample in speech {
        writer.write_sample(sample).map_err(error)?;
    }
    for _ in speech.len()..rate as usize {
        writer.write_sample(0_i16).map_err(error)?;
    }
    writer.finalize().map_err(error)?;
    Ok((bytes, start as u64 * 1000 / u64::from(rate)))
}

fn engine() -> &'static str {
    #[cfg(target_arch = "x86_64")]
    if std::is_x86_feature_detected!("avx2")
        && std::is_x86_feature_detected!("fma")
        && std::is_x86_feature_detected!("f16c")
        && std::is_x86_feature_detected!("bmi2")
    {
        return "whisper-avx2.exe";
    }
    "whisper-x64.exe"
}

async fn transcribe(
    dir: &Path,
    exe: &str,
    wav: Vec<u8>,
    action: &AtomicU8,
) -> Result<String, String> {
    let text = recognize(dir, exe, wav, action, false).await?;
    Ok(text.split_whitespace().collect::<Vec<_>>().join(" "))
}

async fn recognize(
    dir: &Path,
    exe: &str,
    wav: Vec<u8>,
    action: &AtomicU8,
    timestamps: bool,
) -> Result<String, String> {
    let threads = std::thread::available_parallelism()
        .map_or(2, |v| v.get().min(6))
        .to_string();
    let mut cmd = Command::new(dir.join(exe));
    cmd.current_dir(dir)
        // Use relative ASCII model names under Unicode Windows install paths.
        .args([
            "-m", MODEL, "-l", "en", "-t", &threads, "-ng", "-np", "-nt", "-sns",
        ])
        // A voice detector keeps fan noise from becoming invented text. Short
        // speech windows and extra padding preserve brief words and consonants.
        .args([
            "--vad", "-vm", DETECTOR, "-vspd", "120", "-vp", "140", "-vsd", "300",
        ])
        .args([
            if timestamps { "-osrt" } else { "-otxt" },
            "-of",
            "-",
            "-f",
            "-",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    // Job lifetime covers stdin as well as inference. Cancellation, timeout or
    // app exit closes the job and reaps the fixed, bundled helper.
    let (mut child, _job) = harness_core::exec::spawn_in_job(&mut cmd)
        .map_err(|_| "Can't start the offline speech engine. Check your Alloy installation.")?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or("Can't connect to the speech engine.")?;
    let run = async move {
        stdin.write_all(&wav).await?;
        drop(stdin);
        drop(wav);
        child.wait_with_output().await
    };
    let cancelled = async {
        while action.load(Ordering::Acquire) != CANCEL {
            tokio::time::sleep(UPDATE).await;
        }
    };
    let error = "Local transcription failed. Check your Alloy installation and try again.";
    let output = tokio::select! {
        output = run => output.map_err(|_| error)?,
        _ = cancelled => return Ok(String::new()),
        _ = tokio::time::sleep(Duration::from_secs(300)) => return Err("Local transcription timed out.".into()),
    };
    if action.load(Ordering::Acquire) == CANCEL {
        return Ok(String::new());
    }
    if !output.status.success() {
        return Err(error.into());
    }
    let transcript = String::from_utf8_lossy(&output.stdout);
    if transcript.trim().is_empty() {
        return Err(NO_SPEECH.into());
    }
    Ok(transcript.into_owned())
}

fn cues(srt: &str, offset_ms: u64) -> String {
    let mut cues = vec![];
    let mut lines = srt.lines();
    while let Some(line) = lines.next() {
        let Some((from, _)) = line.split_once(" --> ") else {
            continue;
        };
        let mut t = from.split([':', ',']).map(str::parse::<u64>);
        let (Some(Ok(0)), Some(Ok(m)), Some(Ok(s)), Some(Ok(ms))) =
            (t.next(), t.next(), t.next(), t.next())
        else {
            continue;
        };
        if m > 1 || s >= 60 || ms >= 1000 {
            continue;
        }
        let sec = 60 * m + s + (offset_ms + ms) / 1000;
        let text = lines
            .by_ref()
            .take_while(|line| !line.trim().is_empty())
            .flat_map(str::split_whitespace)
            .collect::<Vec<_>>()
            .join(" ");
        if !text.is_empty() {
            cues.push(format!("[{:02}:{:02}] {text}", sec / 60, sec % 60));
        }
    }
    cues.join("\n")
}

/// Run the same offline voice detector and English model on a mono 16 kHz
/// section of a video. Silence is normal for screen recordings.
pub(crate) async fn caption(
    dir: &Path,
    pcm: &[u8],
    start: usize,
    action: &AtomicU8,
) -> Result<String, String> {
    let samples: Vec<_> = pcm
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&p| i16::from_le_bytes(p))
        .collect();
    let result = match trimmed_audio(&samples, 16_000) {
        Ok((wav, trim_ms)) => recognize(dir, engine(), wav, action, true)
            .await
            .map(|srt| cues(&srt, start as u64 * 1000 + trim_ms)),
        Err(e) => Err(e),
    };
    match result {
        Err(e) if e == NO_SPEECH => Ok(String::new()),
        other => other,
    }
}

#[test]
fn clip_cues_preserve_offsets_across_silence_and_chunk_boundaries() {
    let subtitles = "1\r\n00:00:00,490 --> 00:00:02,800\r\n Hello\r\n there.\r\n\r\n2\r\n00:00:04,250 --> 00:00:05,100\r\n Welcome.\r\n";
    assert_eq!(
        cues(subtitles, 117_880),
        "[01:58] Hello there.\n[02:02] Welcome."
    );
    let samples: Vec<_> = (0..32_000)
        .map(|i| if i < 16_000 { 0 } else { 500 })
        .collect();
    assert_eq!(trimmed_audio(&samples, 16000).unwrap().1, 750);
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPEECH: &[u8] = include_bytes!("../tests/fixtures/dictation.wav");

    #[test]
    fn stop_is_per_session_and_discard_wins() {
        let state = Dictation::default();
        let first = state.begin("one".into()).unwrap();
        assert!(state.begin("two".into()).is_err());
        state.stop("one", false);
        assert_eq!(first.action.load(Ordering::Acquire), FINISH);
        state.stop("one", true);
        state.stop("one", false);
        assert_eq!(first.action.load(Ordering::Acquire), CANCEL);
        drop(first);
        let second = state.begin("two".into()).unwrap();
        state.stop("one", true);
        assert_eq!(second.action.load(Ordering::Acquire), LISTENING);
        state.cancel();
        assert_eq!(second.action.load(Ordering::Acquire), CANCEL);
        drop(second);
        let interrupted = state.begin("three".into()).unwrap().action.clone();
        assert_eq!(interrupted.load(Ordering::Acquire), CANCEL);
    }

    #[test]
    fn downmix_clamp_and_cap() {
        let mut audio = Recording::default();
        audio.append(
            &[1_f32, -1., 0.5, 0.5, -2., -2., f32::NAN, 1., 0.5, 0.5],
            2,
            4,
        );
        audio.append(&[i16::MAX], 1, 4);
        assert_eq!(audio.samples, [0, 16383, -32767, 0]);
        assert_eq!(audio.peak, 1.);
    }

    #[test]
    fn silence_and_accidental_clicks_do_not_reach_whisper() {
        let mut audio = vec![0_i16; 48_000];
        assert_eq!(encode(&audio, 48_000).unwrap_err(), NO_SPEECH);
        audio[800] = i16::MIN;
        assert_eq!(encode(&audio, 48_000).unwrap_err(), NO_SPEECH);
        audio[5_000..10_000].fill(-8000);
        let wav = encode(&audio, 48_000).unwrap();
        let reader = hound::WavReader::new(Cursor::new(wav)).unwrap();
        assert_eq!(reader.spec().channels, 1);
        assert_eq!(reader.spec().bits_per_sample, 16);
        assert_eq!(reader.spec().sample_rate, 48_000);
        assert_eq!(reader.duration(), 48_000);
    }

    #[tokio::test]
    async fn offline_transcription_from_stereo_input() {
        // Simulate 48 kHz stereo WASAPI data using the upstream 16 kHz test
        // recording. Run the actual installed CPU helper without touching a mic.
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("resources/dictation");
        let mut audio = Recording::default();
        let mut reader = hound::WavReader::new(Cursor::new(SPEECH)).unwrap();
        assert_eq!(reader.spec().sample_rate, 16_000);
        for sample in reader.samples::<i16>() {
            audio.append(&[sample.unwrap(); 6], 2, 48_000 * MAX_SECONDS);
        }
        let wav = encode(&audio.samples, 48_000).unwrap();
        let action = AtomicU8::new(FINISH);
        let text = transcribe(&dir, engine(), wav, &action).await.unwrap();
        assert!(text.contains("what your country can do for you"), "{text}");
        assert!(text.contains("what you can do for your country"), "{text}");
        assert!(!text.contains("-->"));

        let cancel = async {
            tokio::time::sleep(Duration::from_millis(25)).await;
            action.store(CANCEL, Ordering::Release);
        };
        let (text, _) = tokio::join!(transcribe(&dir, engine(), SPEECH.to_vec(), &action), cancel);
        assert!(text.unwrap().is_empty());
    }

    #[tokio::test]
    async fn constant_background_noise_does_not_invent_words() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("resources/dictation");
        let mut sample = 0x9fec45_u32;
        let noise = (0..16_000 * 4)
            .map(|_| {
                sample = sample.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (sample >> 21) as i16 - 1024
            })
            .collect::<Vec<_>>();
        let wav = encode(&noise, 16_000).unwrap();
        let action = AtomicU8::new(FINISH);
        let result = transcribe(&dir, engine(), wav, &action).await;
        assert_eq!(result.unwrap_err(), NO_SPEECH);
    }
}
