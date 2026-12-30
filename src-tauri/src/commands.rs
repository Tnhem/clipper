use crate::ffmpeg;
use serde::{Deserialize, Serialize};
use tauri::AppHandle;

#[derive(Serialize, Clone)]
pub struct VideoInfo {
    pub duration: f64,
    pub width: u32,
    pub height: u32,
    pub video_codec: String,
    pub audio_codec: Option<String>,
    pub fps: f64,
    pub size_bytes: u64,
}

#[derive(Deserialize, Clone, Copy, Debug)]
#[serde(rename_all = "lowercase")]
pub enum ExportMode {
    Lossless,
    Precise,
    Compress,
}

#[derive(Deserialize, Clone, Copy, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Codec {
    H264,
    H265,
    Av1,
}

impl Codec {
    pub fn nvenc_name(&self) -> &'static str {
        match self {
            Codec::H264 => "h264_nvenc",
            Codec::H265 => "hevc_nvenc",
            Codec::Av1 => "av1_nvenc",
        }
    }
    pub fn target_bpp(&self) -> f64 {
        // Bits-per-pixel-frame "good quality" floor per codec
        match self {
            Codec::H264 => 0.085,
            Codec::H265 => 0.060,
            Codec::Av1 => 0.045,
        }
    }
}

#[derive(Deserialize, Debug)]
pub struct ExportArgs {
    pub input: String,
    pub output: String,
    pub start_seconds: f64,
    pub end_seconds: f64,
    pub mode: ExportMode,
    pub codec: Codec,
    pub target_size_mb: Option<f64>,
    pub target_height: Option<u32>,
    pub target_fps: Option<f64>,
    pub audio_gain_db: f64,
    pub keep_audio: bool,
}

#[derive(Serialize, Clone)]
pub struct ProgressPayload {
    pub current_seconds: f64,
    pub total_seconds: f64,
    pub speed: f64,
}

#[tauri::command]
pub async fn check_ffmpeg() -> Result<bool, String> {
    Ok(ffmpeg::check_available().await)
}

#[tauri::command]
pub async fn get_video_info(path: String) -> Result<VideoInfo, String> {
    ffmpeg::probe(&path).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn export_video(app: AppHandle, args: ExportArgs) -> Result<(), String> {
    ffmpeg::export(app, args).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn cancel_export() -> Result<(), String> {
    ffmpeg::cancel().await;
    Ok(())
}
