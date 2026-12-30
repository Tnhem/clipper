//! Reading a video's properties with ffprobe.

use crate::process::command;
use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub struct AudioTrack {
    pub codec: String,
    pub title: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Media {
    pub path: PathBuf,
    /// Seconds.
    pub duration: f64,
    /// Size as displayed, with any rotation flag already applied.
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub video_codec: String,
    /// ffmpeg's index of the video stream (cover art is skipped).
    pub video_stream: u64,
    pub audio: Vec<AudioTrack>,
}

impl Media {
    /// The "p" number: 1080 for both 1920x1080 and 1080x1920.
    pub fn short_side(&self) -> u32 {
        self.width.min(self.height)
    }

    pub fn fps_or_default(&self) -> f64 {
        if self.fps > 0.0 {
            self.fps
        } else {
            30.0
        }
    }

    pub fn file_name(&self) -> String {
        self.path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    }
}

pub fn ffmpeg_available() -> bool {
    ["ffmpeg", "ffprobe"].iter().all(|program| {
        command(program)
            .arg("-version")
            .output()
            .is_ok_and(|o| o.status.success())
    })
}

pub fn probe(path: &Path) -> Result<Media, String> {
    let output = command("ffprobe")
        .args(["-v", "error", "-show_streams", "-show_format", "-of", "json"])
        .arg(path)
        .output()
        .map_err(|e| format!("Couldn't run ffprobe: {e}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    let json: Value = serde_json::from_slice(&output.stdout).map_err(|e| e.to_string())?;
    parse(path, &json)
}

fn parse(path: &Path, json: &Value) -> Result<Media, String> {
    let streams = json["streams"].as_array().map(Vec::as_slice).unwrap_or(&[]);
    let video = streams
        .iter()
        .find(|s| s["codec_type"] == "video" && s["disposition"]["attached_pic"] != 1)
        .ok_or("This file has no video track.")?;

    let duration = number(&json["format"]["duration"])
        .or_else(|| number(&video["duration"]))
        .filter(|d| *d > 0.0)
        .ok_or("Couldn't read this video's length.")?;

    let mut width = video["width"].as_u64().unwrap_or(0) as u32;
    let mut height = video["height"].as_u64().unwrap_or(0) as u32;
    if width == 0 || height == 0 {
        return Err("Couldn't read this video's resolution.".into());
    }
    // Phones store portrait video as landscape plus a rotation flag. ffmpeg applies
    // the flag when decoding, so everything here has to use the rotated size.
    let rotation = video["side_data_list"]
        .as_array()
        .and_then(|list| list.iter().find_map(|d| d["rotation"].as_f64()))
        .unwrap_or(0.0);
    if (rotation.abs().round() as i64) % 180 == 90 {
        std::mem::swap(&mut width, &mut height);
    }

    let audio = streams
        .iter()
        .filter(|s| s["codec_type"] == "audio")
        .map(|s| AudioTrack {
            codec: s["codec_name"].as_str().unwrap_or("unknown").to_string(),
            title: s["tags"]["title"].as_str().map(str::to_string),
        })
        .collect();

    Ok(Media {
        path: path.to_path_buf(),
        duration,
        width,
        height,
        fps: frame_rate(video),
        video_codec: video["codec_name"].as_str().unwrap_or("unknown").to_string(),
        video_stream: video["index"].as_u64().unwrap_or(0),
        audio,
    })
}

/// `r_frame_rate` is exact for constant-rate files but can be nonsense (e.g. 90000)
/// for variable-rate ones, so it's only trusted when it agrees with the average.
fn frame_rate(video: &Value) -> f64 {
    let nominal = rational(video["r_frame_rate"].as_str().unwrap_or(""));
    let average = rational(video["avg_frame_rate"].as_str().unwrap_or(""));
    if average <= 0.0 || (nominal / average - 1.0).abs() < 0.01 {
        nominal
    } else {
        average
    }
}

fn number(v: &Value) -> Option<f64> {
    v.as_str()?.parse().ok()
}

fn rational(s: &str) -> f64 {
    let (n, d) = s.split_once('/').unwrap_or((s, "1"));
    match (n.parse::<f64>(), d.parse::<f64>()) {
        (Ok(n), Ok(d)) if d != 0.0 => n / d,
        _ => 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn video(extra: Value) -> Value {
        let mut v = json!({
            "index": 0, "codec_type": "video", "codec_name": "h264",
            "width": 1920, "height": 1080,
            "r_frame_rate": "30000/1001", "avg_frame_rate": "30000/1001",
        });
        for (k, x) in extra.as_object().unwrap() {
            v[k] = x.clone();
        }
        v
    }

    fn parse_streams(streams: Value) -> Result<Media, String> {
        parse(
            Path::new("a.mp4"),
            &json!({ "streams": streams, "format": { "duration": "10.5" } }),
        )
    }

    #[test]
    fn rotation_flag_swaps_the_size() {
        for rotation in [90, -90, 270] {
            let v = video(json!({ "side_data_list": [{ "rotation": rotation }] }));
            let m = parse_streams(json!([v])).unwrap();
            assert_eq!((m.width, m.height, m.short_side()), (1080, 1920, 1080));
        }
        let v = video(json!({ "side_data_list": [{ "rotation": 180 }] }));
        assert_eq!(parse_streams(json!([v])).unwrap().width, 1920);
    }

    #[test]
    fn variable_frame_rate_uses_the_average() {
        let v = video(json!({ "r_frame_rate": "90000/1", "avg_frame_rate": "60/1" }));
        assert_eq!(parse_streams(json!([v])).unwrap().fps, 60.0);
        let v = video(json!({}));
        assert!((parse_streams(json!([v])).unwrap().fps - 29.97).abs() < 0.01);
    }

    #[test]
    fn cover_art_is_not_the_video() {
        let cover = video(json!({ "disposition": { "attached_pic": 1 } }));
        let real = video(json!({ "index": 1 }));
        assert_eq!(parse_streams(json!([cover, real])).unwrap().video_stream, 1);
        assert!(parse_streams(json!([cover])).is_err());
    }
}
