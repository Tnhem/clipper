//! Building ffmpeg command lines and running exports in the background.

use crate::media::Media;
use crate::plan::{self, Audio, Codec, Compression, Mode, Settings};
use crate::process::{command, Process};
use std::ffi::OsString;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

/// Seeking a hair early keeps rounding from dropping the first frame.
const SEEK_MARGIN: f64 = 0.001;
/// Extra encodes allowed when a compressed file lands over its target.
const MAX_RETRIES: u32 = 2;

/// What this PC's graphics card can encode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Support {
    No,
    /// Works, but without B-frames (older NVIDIA cards).
    Basic,
    Full,
}

/// Try a tiny encode, because having the encoder in ffmpeg says nothing about the GPU.
pub fn detect_support(codec: Codec) -> Support {
    let works = |support| {
        command("ffmpeg")
            .args(["-v", "error", "-f", "lavfi", "-i", "color=s=640x360:r=30:d=0.2"])
            .args(encoder_args(codec, support))
            .args(["-f", "null", "-"])
            .output()
            .is_ok_and(|o| o.status.success())
    };
    if works(Support::Full) {
        Support::Full
    } else if works(Support::Basic) {
        Support::Basic
    } else {
        Support::No
    }
}

#[derive(Clone, Debug)]
pub struct Request {
    pub media: Media,
    pub settings: Settings,
    pub start: f64,
    pub end: f64,
    pub output: PathBuf,
    pub support: Support,
}

impl Request {
    fn seconds(&self) -> f64 {
        self.end - self.start
    }
}

// ---------- ffmpeg arguments ----------

fn encoder_args(codec: Codec, support: Support) -> Vec<String> {
    let mut a = strings(&[
        "-c:v", codec.encoder(), "-preset", "p7", "-tune", "hq", "-rc", "vbr",
        "-spatial-aq", "1", "-temporal-aq", "1", "-aq-strength", "12",
    ]);
    if support == Support::Full {
        a.extend(strings(&["-bf", "3", "-b_ref_mode", "middle"]));
    }
    a.extend(strings(&["-pix_fmt", "yuv420p"]));
    a
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

fn build_args(r: &Request, compression: Option<&Compression>, output: &Path) -> Vec<OsString> {
    let (media, s) = (&r.media, &r.settings);
    let lossless = s.mode == Mode::Lossless;

    // Seeking before -i jumps straight to the clip instead of decoding up to it. When
    // re-encoding it's still frame-accurate. A stream copy snaps back to a keyframe, so
    // there the margin goes the other way, to keep an in-point set on a keyframe.
    let seek = if lossless { r.start + SEEK_MARGIN } else { (r.start - SEEK_MARGIN).max(0.0) };

    let mut a: Vec<OsString> = Vec::new();
    let mut push = |items: Vec<String>| a.extend(items.into_iter().map(OsString::from));
    push(strings(&["-hide_banner", "-y", "-v", "error", "-progress", "pipe:1", "-nostats"]));
    push(vec!["-ss".into(), format!("{seek:.6}"), "-i".into()]);
    a.push(media.path.clone().into_os_string());

    let mut push = |items: Vec<String>| a.extend(items.into_iter().map(OsString::from));
    push(vec!["-t".into(), format!("{:.6}", r.seconds())]);
    push(vec!["-map".into(), format!("0:{}", media.video_stream)]);

    if lossless {
        push(strings(&["-c:v", "copy", "-avoid_negative_ts", "make_zero"]));
    } else {
        push(video_filters(r, compression));
        push(encoder_args(s.codec, r.support));
        push(match compression {
            None => strings(&["-cq", "22", "-b:v", "0"]),
            Some(c) => vec![
                "-multipass".into(), "fullres".into(),
                "-rc-lookahead".into(), "60".into(),
                "-b:v".into(), (c.video_bps as i64).to_string(),
                "-maxrate".into(), ((c.video_bps * 1.5) as i64).to_string(),
                "-bufsize".into(), ((c.video_bps * 2.0) as i64).to_string(),
            ],
        });
    }
    let output_is_hevc = if lossless { media.video_codec == "hevc" } else { s.codec == Codec::H265 };
    if output_is_hevc {
        // Apple players ignore H.265 files without this tag.
        push(strings(&["-tag:v", "hvc1"]));
    }

    push(audio_args(media, s, compression.map_or(192_000.0, |c| c.audio_bps)));
    push(strings(&["-movflags", "+faststart"]));
    a.push(output.as_os_str().to_owned());
    a
}

fn video_filters(r: &Request, compression: Option<&Compression>) -> Vec<String> {
    let media = &r.media;
    let (width, height) = match compression {
        Some(c) => (c.width, c.height),
        None => plan::scaled_size(media, media.short_side()),
    };
    let fps = plan::output_fps(media, &r.settings);

    let mut filters = Vec::new();
    // Dropping frames first means fewer frames to scale.
    if fps < media.fps_or_default() - 0.01 {
        filters.push(format!("fps={fps:.3}"));
    }
    if (width, height) != (media.width, media.height) {
        filters.push(format!("scale={width}:{height}:flags=lanczos"));
    }
    if filters.is_empty() {
        Vec::new()
    } else {
        vec!["-vf".into(), filters.join(",")]
    }
}

fn audio_args(media: &Media, s: &Settings, bitrate: f64) -> Vec<String> {
    if plan::audio_track_count(media, s.audio) == 0 {
        return strings(&["-an"]);
    }
    let gain = (s.gain_db.abs() > 0.001).then(|| format!("volume={:.2}dB", s.gain_db));
    let mut a = Vec::new();

    if s.audio == Audio::Mix && media.audio.len() > 1 {
        let inputs: String = (0..media.audio.len()).map(|i| format!("[0:a:{i}]")).collect();
        let mut chain = format!("{inputs}amix=inputs={}:normalize=0", media.audio.len());
        if let Some(gain) = &gain {
            chain.push(',');
            chain.push_str(gain);
        }
        a.extend(["-filter_complex".into(), format!("{chain}[mix]"), "-map".into(), "[mix]".into()]);
    } else {
        let track = match s.audio {
            Audio::All => "0:a".to_string(),
            Audio::Track(i) => format!("0:a:{}", i.min(media.audio.len() - 1)),
            Audio::Mix | Audio::Off => "0:a:0".to_string(),
        };
        a.extend(["-map".into(), track]);

        // Copy untouched audio in Lossless mode, if MP4 players can read the format.
        let mp4_safe = |i: usize| {
            matches!(media.audio[i].codec.as_str(), "aac" | "mp3" | "ac3" | "eac3" | "opus" | "flac" | "alac")
        };
        let all_safe = match s.audio {
            Audio::Track(i) => mp4_safe(i.min(media.audio.len() - 1)),
            _ => (0..media.audio.len()).all(mp4_safe),
        };
        if s.mode == Mode::Lossless && gain.is_none() && all_safe {
            a.extend(strings(&["-c:a", "copy"]));
            return a;
        }
        if let Some(gain) = gain {
            a.extend(["-af".into(), gain]);
        }
    }
    a.extend(["-c:a".into(), "aac".into(), "-b:a".into(), (bitrate as i64).to_string()]);
    a
}

// ---------- running ----------

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Progress {
    /// 0 to 1.
    pub fraction: f64,
    pub speed: f64,
    pub seconds_left: Option<f64>,
    /// Above 0 when re-encoding because the last try came out too big.
    pub retry: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Done { path: PathBuf, bytes: u64, over_target: bool },
    Cancelled,
    Failed(String),
}

#[derive(Default)]
struct Shared {
    /// Only ever locked briefly. Holding it while waiting for ffmpeg would block cancel().
    child: Mutex<Option<Process>>,
    cancelled: AtomicBool,
    progress: Mutex<Progress>,
}

/// An export running on its own thread. Dropping it cancels it and cleans up.
pub struct Job {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<Outcome>>,
}

impl Job {
    pub fn start(request: Request, wake: impl Fn() + Send + 'static) -> Job {
        let shared = Arc::new(Shared::default());
        let worker = shared.clone();
        let thread = thread::spawn(move || {
            let outcome = run(&request, &worker, &wake);
            wake();
            outcome
        });
        Job { shared, thread: Some(thread) }
    }

    pub fn cancel(&self) {
        // Order matters: see `run_ffmpeg`, which checks the flag under the same lock.
        self.shared.cancelled.store(true, Ordering::SeqCst);
        if let Some(child) = self.shared.child.lock().unwrap().as_mut() {
            child.kill();
        }
    }

    pub fn progress(&self) -> Progress {
        *self.shared.progress.lock().unwrap()
    }

    /// The result, once finished. Returns it only once.
    pub fn poll(&mut self) -> Option<Outcome> {
        if !self.thread.as_ref()?.is_finished() {
            return None;
        }
        Some(self.wait())
    }

    fn wait(&mut self) -> Outcome {
        match self.thread.take().map(JoinHandle::join) {
            Some(Ok(outcome)) => outcome,
            _ => Outcome::Failed("The export stopped unexpectedly.".into()),
        }
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        if self.thread.is_some() {
            self.cancel();
            self.wait();
        }
    }
}

/// Deletes the unfinished file unless it was moved into place.
struct PartialFile(PathBuf);

impl Drop for PartialFile {
    fn drop(&mut self) {
        // After a kill, Windows can take a moment to let go of the file.
        for _ in 0..100 {
            match std::fs::remove_file(&self.0) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                    thread::sleep(Duration::from_millis(20));
                }
                _ => return,
            }
        }
    }
}

fn run(r: &Request, shared: &Shared, wake: &dyn Fn()) -> Outcome {
    match try_run(r, shared, wake) {
        Ok(outcome) => outcome,
        Err(_) if shared.cancelled.load(Ordering::SeqCst) => Outcome::Cancelled,
        Err(message) => Outcome::Failed(message),
    }
}

fn try_run(r: &Request, shared: &Shared, wake: &dyn Fn()) -> Result<Outcome, String> {
    if r.seconds() <= 0.0 {
        return Err("The out point has to be after the in point.".into());
    }
    if same_file(&r.media.path, &r.output) {
        return Err("Pick a different name: this would overwrite the original video.".into());
    }
    let mut compression = match r.settings.mode {
        Mode::Compress => Some(
            plan::compression(&r.media, &r.settings, r.seconds())
                .map_err(|_| "This clip is too long for the target size.".to_string())?,
        ),
        _ => None,
    };
    let limit = compression.map(|_| plan::target_bytes(r.settings.target_mb));

    // Write next to the destination and move into place at the end, so a cancelled or
    // failed export never leaves a broken file or destroys an existing one.
    let partial = PartialFile(partial_path(&r.output));
    let mut bytes = 0;
    for retry in 0..=MAX_RETRIES {
        let args = build_args(r, compression.as_ref(), &partial.0);
        run_ffmpeg(&args, r.seconds(), retry, shared, wake)?;
        bytes = std::fs::metadata(&partial.0).map_err(|e| e.to_string())?.len();
        match (&mut compression, limit) {
            (Some(c), Some(limit)) if bytes > limit => {
                *c = plan::shrink(&r.media, &r.settings, c, bytes as f64 / limit as f64);
            }
            _ => break,
        }
    }

    let path = move_into_place(&partial.0, &r.output)?;
    Ok(Outcome::Done { path, bytes, over_target: limit.is_some_and(|l| bytes > l) })
}

fn run_ffmpeg(
    args: &[OsString],
    seconds: f64,
    retry: u32,
    shared: &Shared,
    wake: &dyn Fn(),
) -> Result<(), String> {
    let (stdout, mut stderr) = {
        let mut slot = shared.child.lock().unwrap();
        if shared.cancelled.load(Ordering::SeqCst) {
            return Err("Cancelled".into());
        }
        let mut cmd = command("ffmpeg");
        cmd.args(args).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = Process::spawn(&mut cmd)
            .map_err(|e| format!("Couldn't run ffmpeg: {e}"))?;
        let pipes = (child.take_stdout().unwrap(), child.take_stderr().unwrap());
        *slot = Some(child);
        pipes
    };
    *shared.progress.lock().unwrap() = Progress { retry, ..Default::default() };

    let errors = thread::spawn(move || {
        let mut text = Vec::new();
        let _ = stderr.read_to_end(&mut text);
        String::from_utf8_lossy(&text).into_owned()
    });

    let mut done = 0.0;
    for line in BufReader::new(stdout).lines().map_while(Result::ok) {
        if let Some(us) = line.strip_prefix("out_time_us=") {
            done = us.trim().parse::<f64>().unwrap_or(0.0).max(0.0) / 1e6;
        } else if let Some(speed) = line.strip_prefix("speed=") {
            let speed = speed.trim().trim_end_matches('x').parse().unwrap_or(0.0);
            *shared.progress.lock().unwrap() = Progress {
                fraction: (done / seconds).clamp(0.0, 1.0),
                speed,
                seconds_left: (speed > 0.0).then(|| (seconds - done).max(0.0) / speed),
                retry,
            };
            wake();
        }
    }

    // stdout is closed, so ffmpeg is exiting. Poll so the lock is never held for long.
    let status = loop {
        let exited = shared.child.lock().unwrap().as_mut().map(Process::try_wait);
        match exited {
            Some(Ok(Some(status))) => break status,
            Some(Ok(None)) => thread::sleep(Duration::from_millis(10)),
            Some(Err(e)) => return Err(e.to_string()),
            None => return Err("ffmpeg went away.".into()),
        }
    };
    *shared.child.lock().unwrap() = None;
    let errors = errors.join().unwrap_or_default();

    if shared.cancelled.load(Ordering::SeqCst) {
        Err("Cancelled".into())
    } else if status.success() {
        Ok(())
    } else {
        Err(last_lines(&errors, 12))
    }
}

fn last_lines(text: &str, count: usize) -> String {
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    if lines.is_empty() {
        return "ffmpeg stopped without saying why.".into();
    }
    lines[lines.len().saturating_sub(count)..].join("\n")
}

fn same_file(a: &Path, b: &Path) -> bool {
    matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

fn partial_path(output: &Path) -> PathBuf {
    let stem = output.file_stem().unwrap_or_default().to_string_lossy();
    output.with_file_name(format!("{stem}.clipper-{}.partial.mp4", std::process::id()))
}

/// Rename to `output`. If that file is locked (say, open in a player), use
/// "name (2).mp4" rather than throwing the finished export away.
fn move_into_place(partial: &Path, output: &Path) -> Result<PathBuf, String> {
    let Err(error) = std::fs::rename(partial, output) else {
        return Ok(output.to_path_buf());
    };
    let stem = output.file_stem().unwrap_or_default().to_string_lossy();
    (2..100)
        .map(|n| output.with_file_name(format!("{stem} ({n}).mp4")))
        .find(|p| !p.exists() && std::fs::rename(partial, p).is_ok())
        .ok_or_else(|| format!("Couldn't save the file: {error}"))
}
