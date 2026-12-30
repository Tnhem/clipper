use crate::commands::{Codec, ExportArgs, ExportMode, ProgressPayload, VideoInfo};
use anyhow::{anyhow, Result};
use once_cell::sync::Lazy;
use std::process::Stdio;
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::Mutex;

static CURRENT_PROCESS: Lazy<Mutex<Option<Child>>> = Lazy::new(|| Mutex::new(None));

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;

fn configure_command(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let _ = cmd;
}

pub async fn check_available() -> bool {
    let mut cmd = Command::new("ffmpeg");
    cmd.arg("-version").stdout(Stdio::null()).stderr(Stdio::null());
    configure_command(&mut cmd);
    cmd.status().await.map(|s| s.success()).unwrap_or(false)
}

pub async fn probe(path: &str) -> Result<VideoInfo> {
    let mut cmd = Command::new("ffprobe");
    cmd.args([
        "-v", "error",
        "-select_streams", "v:0",
        "-show_entries",
        "stream=width,height,codec_name,r_frame_rate:format=duration,size",
        "-of", "json",
        path,
    ]);
    configure_command(&mut cmd);
    let output = cmd.output().await?;

    if !output.status.success() {
        return Err(anyhow!(
            "ffprobe failed: {}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }

    let json: serde_json::Value = serde_json::from_slice(&output.stdout)?;
    let stream = &json["streams"][0];
    let format = &json["format"];

    let duration: f64 = format["duration"].as_str().unwrap_or("0").parse().unwrap_or(0.0);
    let width = stream["width"].as_u64().unwrap_or(0) as u32;
    let height = stream["height"].as_u64().unwrap_or(0) as u32;
    let video_codec = stream["codec_name"].as_str().unwrap_or("unknown").to_string();
    let size_bytes: u64 = format["size"].as_str().unwrap_or("0").parse().unwrap_or(0);

    let fps_str = stream["r_frame_rate"].as_str().unwrap_or("0/1");
    let fps = parse_rational(fps_str);

    let mut acmd = Command::new("ffprobe");
    acmd.args([
        "-v", "error",
        "-select_streams", "a:0",
        "-show_entries", "stream=codec_name",
        "-of", "json",
        path,
    ]);
    configure_command(&mut acmd);
    let audio_output = acmd.output().await?;

    let audio_codec = if audio_output.status.success() {
        let aj: serde_json::Value =
            serde_json::from_slice(&audio_output.stdout).unwrap_or_default();
        aj["streams"][0]["codec_name"].as_str().map(|s| s.to_string())
    } else {
        None
    };

    Ok(VideoInfo {
        duration, width, height, video_codec, audio_codec, fps, size_bytes,
    })
}

fn parse_rational(s: &str) -> f64 {
    let parts: Vec<&str> = s.split('/').collect();
    if parts.len() == 2 {
        let n: f64 = parts[0].parse().unwrap_or(0.0);
        let d: f64 = parts[1].parse().unwrap_or(1.0);
        if d != 0.0 { n / d } else { 0.0 }
    } else {
        s.parse().unwrap_or(0.0)
    }
}

pub async fn export(app: AppHandle, args: ExportArgs) -> Result<()> {
    let duration = args.end_seconds - args.start_seconds;
    if duration <= 0.0 {
        return Err(anyhow!("Invalid time range"));
    }

    let info = probe(&args.input).await?;
    let cmd_args = build_args(&args, duration, &info)?;

    let mut cmd = Command::new("ffmpeg");
    cmd.args(&cmd_args);
    cmd.stdout(Stdio::piped());
    cmd.stderr(Stdio::piped());
    configure_command(&mut cmd);

    let mut child = cmd.spawn()?;

    let stderr = child.stderr.take().ok_or_else(|| anyhow!("no stderr"))?;
    let stdout = child.stdout.take().ok_or_else(|| anyhow!("no stdout"))?;

    {
        let mut current = CURRENT_PROCESS.lock().await;
        *current = Some(child);
    }

    let app_clone = app.clone();

    let progress_handle = tokio::spawn(async move {
        let mut reader = BufReader::new(stdout).lines();
        let mut current_us: u64 = 0;
        let mut speed: f64 = 0.0;

        while let Ok(Some(line)) = reader.next_line().await {
            if let Some(val) = line.strip_prefix("out_time_us=") {
                current_us = val.parse().unwrap_or(0);
            } else if let Some(val) = line.strip_prefix("out_time_ms=") {
                current_us = val.parse().unwrap_or(0);
            } else if let Some(val) = line.strip_prefix("speed=") {
                let trimmed = val.trim_end_matches('x').trim();
                speed = trimmed.parse().unwrap_or(0.0);
            } else if line.starts_with("progress=") {
                let payload = ProgressPayload {
                    current_seconds: (current_us as f64) / 1_000_000.0,
                    total_seconds: duration,
                    speed,
                };
                let _ = app_clone.emit("export-progress", payload);
            }
        }
    });

    let stderr_handle = tokio::spawn(async move {
        let mut reader = BufReader::new(stderr).lines();
        let mut last_lines: Vec<String> = Vec::new();
        while let Ok(Some(line)) = reader.next_line().await {
            last_lines.push(line);
            if last_lines.len() > 30 {
                last_lines.remove(0);
            }
        }
        last_lines.join("\n")
    });

    let status = {
        let mut current = CURRENT_PROCESS.lock().await;
        if let Some(mut child) = current.take() {
            child.wait().await?
        } else {
            return Err(anyhow!("Cancelled"));
        }
    };

    progress_handle.abort();
    let stderr_text = stderr_handle.await.unwrap_or_default();

    if !status.success() {
        return Err(anyhow!("ffmpeg failed:\n{}", stderr_text));
    }

    let _ = app.emit("export-complete", ());
    Ok(())
}

pub async fn cancel() {
    let mut current = CURRENT_PROCESS.lock().await;
    if let Some(mut child) = current.take() {
        let _ = child.kill().await;
    }
}

/// Pick an output height that gives the encoder enough bits per pixel-frame.
fn compute_target_height(src_w: u32, src_h: u32, video_bps: f64, fps: f64, codec: Codec) -> u32 {
    let target_bpp = codec.target_bpp();
    let f = if fps > 0.0 { fps } else { 30.0 };
    let target_pixels = video_bps / (target_bpp * f);
    let aspect = src_w as f64 / src_h.max(1) as f64;
    let ideal_h = (target_pixels / aspect).sqrt();

    let ladder = [360u32, 480, 540, 720, 900, 1080, 1440, 2160];

    let mut chosen = ladder.iter().copied().find(|&h| h <= src_h).unwrap_or(src_h);
    for &h in &ladder {
        if h <= src_h && (h as f64) <= ideal_h + 50.0 {
            chosen = h;
        }
    }
    chosen & !1
}

/// Effective output fps: clamp manual selection at source fps, fall back to source.
fn effective_fps(target_fps: Option<f64>, src_fps: f64) -> f64 {
    match target_fps {
        Some(f) if f > 0.0 => f.min(src_fps),
        _ => src_fps,
    }
}

fn build_args(args: &ExportArgs, duration: f64, info: &VideoInfo) -> Result<Vec<String>> {
    let mut out: Vec<String> = Vec::new();

    out.push("-hide_banner".into());
    out.push("-y".into());
    out.push("-progress".into());
    out.push("pipe:1".into());
    out.push("-nostats".into());

    match args.mode {
        ExportMode::Lossless => {
            out.push("-ss".into());
            out.push(format_seconds(args.start_seconds));
            out.push("-i".into());
            out.push(args.input.clone());
            out.push("-to".into());
            out.push(format_seconds(duration));

            // Lossless = stream copy video. If audio gain is requested, re-encode audio only.
            if !args.keep_audio {
                out.push("-c:v".into());
                out.push("copy".into());
                out.push("-an".into());
            } else if args.audio_gain_db.abs() > 0.001 {
                out.push("-c:v".into());
                out.push("copy".into());
                out.push("-c:a".into());
                out.push("aac".into());
                out.push("-b:a".into());
                out.push("192k".into());
                out.push("-af".into());
                out.push(format!("volume={:.2}dB", args.audio_gain_db));
            } else {
                out.push("-c".into());
                out.push("copy".into());
            }

            out.push("-avoid_negative_ts".into());
            out.push("make_zero".into());
        }
        ExportMode::Precise => {
            out.push("-i".into());
            out.push(args.input.clone());
            out.push("-ss".into());
            out.push(format_seconds(args.start_seconds));
            out.push("-to".into());
            out.push(format_seconds(args.end_seconds));

            // Video filter chain (just fps in Precise — no resolution downscale)
            let eff_fps = effective_fps(args.target_fps, info.fps);
            if eff_fps < info.fps {
                out.push("-vf".into());
                out.push(format!("fps={:.3}", eff_fps));
            }

            out.push("-c:v".into());
            out.push(args.codec.nvenc_name().into());
            out.push("-preset".into());
            out.push("p7".into());
            out.push("-tune".into());
            out.push("hq".into());
            out.push("-rc".into());
            out.push("vbr".into());
            out.push("-cq".into());
            out.push("22".into());
            out.push("-b:v".into());
            out.push("0".into());
            out.push("-spatial-aq".into());
            out.push("1".into());
            out.push("-temporal-aq".into());
            out.push("1".into());
            out.push("-aq-strength".into());
            out.push("12".into());
            out.push("-b_ref_mode".into());
            out.push("middle".into());
            out.push("-bf".into());
            out.push("3".into());
            out.push("-pix_fmt".into());
            out.push("yuv420p".into());

            push_audio_args(args, 192_000.0, &mut out);
        }
        ExportMode::Compress => {
            out.push("-i".into());
            out.push(args.input.clone());
            out.push("-ss".into());
            out.push(format_seconds(args.start_seconds));
            out.push("-to".into());
            out.push(format_seconds(args.end_seconds));

            let target_mb = args
                .target_size_mb
                .ok_or_else(|| anyhow!("target_size_mb required for compress mode"))?;

            let safety = 0.95;
            let target_bits = target_mb * 1024.0 * 1024.0 * 8.0 * safety;

            let audio_bps: f64 = if args.keep_audio {
                if target_mb <= 8.0 { 64_000.0 }
                else if target_mb <= 25.0 { 96_000.0 }
                else { 128_000.0 }
            } else { 0.0 };

            let audio_bits = audio_bps * duration;
            let video_bps = ((target_bits - audio_bits) / duration).max(50_000.0);
            let video_bps_i = video_bps as i64;

            // Effective output fps drives both filter and downscale calc.
            let eff_fps = effective_fps(args.target_fps, info.fps);

            // Resolution: manual override (capped at source), else source-aware auto.
            // Auto uses *effective* fps so dropping to 30fps from 60fps keeps more pixels.
            let target_h = match args.target_height {
                Some(h) => h.min(info.height) & !1,
                None => compute_target_height(info.width, info.height, video_bps, eff_fps, args.codec),
            };

            // Build chained video filter
            let mut vf: Vec<String> = Vec::new();
            if target_h < info.height {
                vf.push(format!("scale=-2:{}:flags=lanczos", target_h));
            }
            if eff_fps < info.fps {
                vf.push(format!("fps={:.3}", eff_fps));
            }
            if !vf.is_empty() {
                out.push("-vf".into());
                out.push(vf.join(","));
            }

            out.push("-c:v".into());
            out.push(args.codec.nvenc_name().into());
            out.push("-preset".into());
            out.push("p7".into());
            out.push("-tune".into());
            out.push("hq".into());
            out.push("-rc".into());
            out.push("vbr".into());
            out.push("-multipass".into());
            out.push("fullres".into());
            out.push("-rc-lookahead".into());
            out.push("60".into());
            out.push("-spatial-aq".into());
            out.push("1".into());
            out.push("-temporal-aq".into());
            out.push("1".into());
            out.push("-aq-strength".into());
            out.push("12".into());
            out.push("-b_ref_mode".into());
            out.push("middle".into());
            out.push("-bf".into());
            out.push("3".into());
            out.push("-b:v".into());
            out.push(video_bps_i.to_string());
            out.push("-maxrate".into());
            out.push(((video_bps * 1.5) as i64).to_string());
            out.push("-bufsize".into());
            out.push(((video_bps * 2.0) as i64).to_string());
            out.push("-pix_fmt".into());
            out.push("yuv420p".into());

            push_audio_args(args, audio_bps, &mut out);
        }
    }

    out.push("-movflags".into());
    out.push("+faststart".into());
    out.push(args.output.clone());

    Ok(out)
}

/// Push audio codec/bitrate args plus optional volume filter (for Precise/Compress).
fn push_audio_args(args: &ExportArgs, bitrate_bps: f64, out: &mut Vec<String>) {
    if !args.keep_audio {
        out.push("-an".into());
        return;
    }
    out.push("-c:a".into());
    out.push("aac".into());
    out.push("-b:a".into());
    out.push(format!("{}", bitrate_bps as i64));
    if args.audio_gain_db.abs() > 0.001 {
        out.push("-af".into());
        out.push(format!("volume={:.2}dB", args.audio_gain_db));
    }
}

fn format_seconds(s: f64) -> String {
    format!("{:.3}", s)
}
