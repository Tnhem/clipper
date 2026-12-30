export interface VideoInfo {
  duration: number;
  width: number;
  height: number;
  video_codec: string;
  audio_codec: string | null;
  fps: number;
  size_bytes: number;
}

export type ExportMode = "lossless" | "precise" | "compress";

export type Codec = "h264" | "h265" | "av1";

export const CODECS: Codec[] = ["h264", "h265", "av1"];

export const CODEC_LABELS: Record<Codec, string> = {
  h264: "H.264",
  h265: "H.265",
  av1: "AV1",
};

export const CODEC_TARGET_BPP: Record<Codec, number> = {
  h264: 0.085,
  h265: 0.06,
  av1: 0.045,
};

export type TargetSize = 8 | 25 | 50 | 100 | 200 | 500;

export const TARGET_SIZES: TargetSize[] = [8, 25, 50, 100, 200, 500];

export type TargetHeight = "auto" | 2160 | 1440 | 1080 | 720 | 540 | 480 | 360;

export const TARGET_HEIGHTS: TargetHeight[] = [
  "auto",
  2160,
  1440,
  1080,
  720,
  540,
  480,
  360,
];

export type TargetFps = "auto" | 24 | 30 | 60 | 90 | 120 | 240;

export const TARGET_FPS_OPTIONS: TargetFps[] = [
  "auto",
  24,
  30,
  60,
  90,
  120,
  240,
];

export interface ExportArgs {
  input: string;
  output: string;
  start_seconds: number;
  end_seconds: number;
  mode: ExportMode;
  codec: Codec;
  target_size_mb: number | null;
  target_height: number | null;
  target_fps: number | null;
  audio_gain_db: number;
  keep_audio: boolean;
}

export interface ProgressPayload {
  current_seconds: number;
  total_seconds: number;
  speed: number;
}
