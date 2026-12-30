import type { Codec } from "./types";
import { CODEC_TARGET_BPP } from "./types";

export function formatTime(seconds: number, showMs = false): string {
  if (!isFinite(seconds) || seconds < 0) return showMs ? "00:00.000" : "00:00";
  const h = Math.floor(seconds / 3600);
  const m = Math.floor((seconds % 3600) / 60);
  const s = Math.floor(seconds % 60);
  const ms = Math.floor((seconds % 1) * 1000);

  const base = h > 0 ? `${pad(h)}:${pad(m)}:${pad(s)}` : `${pad(m)}:${pad(s)}`;
  return showMs ? `${base}.${pad(ms, 3)}` : base;
}

function pad(n: number, width = 2): string {
  return n.toString().padStart(width, "0");
}

export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 ** 2) return `${(bytes / 1024).toFixed(1)} KB`;
  if (bytes < 1024 ** 3) return `${(bytes / 1024 ** 2).toFixed(1)} MB`;
  return `${(bytes / 1024 ** 3).toFixed(2)} GB`;
}

export function formatBitrate(bps: number): string {
  if (bps < 1000) return `${bps.toFixed(0)} bps`;
  if (bps < 1_000_000) return `${(bps / 1000).toFixed(0)} kbps`;
  return `${(bps / 1_000_000).toFixed(2)} Mbps`;
}

export function estimateVideoBitrate(
  targetMb: number,
  durationSeconds: number,
  keepAudio: boolean
): number {
  if (durationSeconds <= 0) return 0;
  const audioBps = keepAudio
    ? targetMb <= 8
      ? 64_000
      : targetMb <= 25
      ? 96_000
      : 128_000
    : 0;
  const totalBits = targetMb * 1024 * 1024 * 8 * 0.95;
  const audioBits = audioBps * durationSeconds;
  return Math.max((totalBits - audioBits) / durationSeconds, 50_000);
}

export interface Quality {
  label: string;
  tone: "good" | "warn" | "bad";
}

/** Codec-aware quality estimate based on ratio of actual bpp to codec's "good" floor. */
export function estimateQuality(
  bps: number,
  width: number,
  height: number,
  fps: number,
  codec: Codec
): Quality {
  if (width === 0 || height === 0) return { label: "—", tone: "good" };
  const f = fps > 0 ? fps : 30;
  const bpp = bps / (width * height * f);
  const ratio = bpp / CODEC_TARGET_BPP[codec];

  if (ratio > 1.7) return { label: "Excellent", tone: "good" };
  if (ratio > 1.0) return { label: "Good", tone: "good" };
  if (ratio > 0.5) return { label: "Acceptable", tone: "warn" };
  if (ratio > 0.25) return { label: "Poor", tone: "warn" };
  return { label: "Very poor", tone: "bad" };
}

/** Mirror of Rust compute_target_height — keeps UI in sync with backend choice. */
export function computeTargetHeight(
  srcW: number,
  srcH: number,
  videoBps: number,
  fps: number,
  codec: Codec
): number {
  const targetBpp = CODEC_TARGET_BPP[codec];
  const f = fps > 0 ? fps : 30;
  const targetPixels = videoBps / (targetBpp * f);
  const aspect = srcW / Math.max(1, srcH);
  const idealH = Math.sqrt(targetPixels / aspect);

  const ladder = [360, 480, 540, 720, 900, 1080, 1440, 2160];
  let chosen = ladder.find((h) => h <= srcH) ?? srcH;
  for (const h of ladder) {
    if (h <= srcH && h <= idealH + 50) chosen = h;
  }
  return chosen & ~1;
}

/** "auto" → compute, number → cap at source. */
export function resolveTargetHeight(
  manual: number | "auto",
  srcW: number,
  srcH: number,
  videoBps: number,
  fps: number,
  codec: Codec
): number {
  if (manual === "auto") {
    return computeTargetHeight(srcW, srcH, videoBps, fps, codec);
  }
  return Math.min(manual, srcH) & ~1;
}

/** "auto" → source fps, number → capped at source. */
export function resolveTargetFps(manual: number | "auto", srcFps: number): number {
  if (manual === "auto") return srcFps;
  return Math.min(manual, srcFps > 0 ? srcFps : manual);
}

export function basename(path: string): string {
  return path.split(/[\\/]/).pop() || path;
}

export function stem(path: string): string {
  return basename(path).replace(/\.[^.]+$/, "");
}
