import type {
  ExportMode,
  Codec,
  TargetSize,
  TargetHeight,
  TargetFps,
  VideoInfo,
} from "../types";
import {
  CODECS,
  CODEC_LABELS,
  TARGET_SIZES,
  TARGET_HEIGHTS,
  TARGET_FPS_OPTIONS,
} from "../types";
import {
  estimateQuality,
  estimateVideoBitrate,
  formatBitrate,
  formatTime,
  resolveTargetFps,
  resolveTargetHeight,
} from "../utils";

interface Props {
  mode: ExportMode;
  onModeChange: (m: ExportMode) => void;
  codec: Codec;
  onCodecChange: (c: Codec) => void;
  targetSize: TargetSize;
  onTargetSizeChange: (s: TargetSize) => void;
  targetHeight: TargetHeight;
  onTargetHeightChange: (h: TargetHeight) => void;
  targetFps: TargetFps;
  onTargetFpsChange: (f: TargetFps) => void;
  audioGainDb: number;
  onAudioGainDbChange: (g: number) => void;
  keepAudio: boolean;
  onKeepAudioChange: (v: boolean) => void;
  videoInfo: VideoInfo;
  segmentDuration: number;
  onExport: () => void;
  canExport: boolean;
}

const CODEC_TOOLTIPS: Record<Codec, string> = {
  h264: "Universal compatibility — works everywhere, biggest files",
  h265: "30–40% smaller than H.264, plays in Discord desktop and modern apps",
  av1: "Smallest files, slowest decode — Discord, Chrome, Edge, Firefox",
};

export default function SettingsBar({
  mode,
  onModeChange,
  codec,
  onCodecChange,
  targetSize,
  onTargetSizeChange,
  targetHeight,
  onTargetHeightChange,
  targetFps,
  onTargetFpsChange,
  audioGainDb,
  onAudioGainDbChange,
  keepAudio,
  onKeepAudioChange,
  videoInfo,
  segmentDuration,
  onExport,
  canExport,
}: Props) {
  const reencoding = mode !== "lossless";
  const compressMode = mode === "compress";

  const bps = compressMode
    ? estimateVideoBitrate(targetSize, segmentDuration, keepAudio)
    : 0;

  const effectiveFps = resolveTargetFps(targetFps, videoInfo.fps);

  const effectiveHeight = compressMode
    ? resolveTargetHeight(
        targetHeight,
        videoInfo.width,
        videoInfo.height,
        bps,
        effectiveFps,
        codec
      )
    : videoInfo.height;

  const effectiveWidth = Math.round(
    (videoInfo.width * effectiveHeight) / Math.max(1, videoInfo.height)
  );

  const quality = compressMode
    ? estimateQuality(bps, effectiveWidth, effectiveHeight, effectiveFps, codec)
    : null;

  const hasAudio = videoInfo.audio_codec !== null;
  const downscaled = effectiveHeight < videoInfo.height;
  const fpsDropped = effectiveFps < videoInfo.fps - 0.1;

  return (
    <div className="settings-bar">
      <div className="setting-group">
        <div className="setting-label">Mode</div>
        <div className="segmented">
          <button
            className={mode === "lossless" ? "active" : ""}
            onClick={() => onModeChange("lossless")}
            title="Stream-copy cut, near-instant, keyframe-aligned"
          >
            Lossless cut
          </button>
          <button
            className={mode === "precise" ? "active" : ""}
            onClick={() => onModeChange("precise")}
            title="Re-encode for frame-accurate cuts, no size target"
          >
            Precise cut
          </button>
          <button
            className={mode === "compress" ? "active" : ""}
            onClick={() => onModeChange("compress")}
            title="Cut and compress to target file size"
          >
            Compress
          </button>
        </div>
      </div>

      <div className="setting-group">
        <div className="setting-label">Codec</div>
        <div className="segmented">
          {CODECS.map((c) => (
            <button
              key={c}
              className={codec === c ? "active" : ""}
              onClick={() => onCodecChange(c)}
              disabled={!reencoding}
              title={CODEC_TOOLTIPS[c]}
            >
              {CODEC_LABELS[c]}
            </button>
          ))}
        </div>
      </div>

      <div className="setting-group">
        <div className="setting-label">Size</div>
        <div className="size-grid">
          {TARGET_SIZES.map((size) => (
            <button
              key={size}
              className={`size-btn ${targetSize === size ? "active" : ""}`}
              onClick={() => onTargetSizeChange(size)}
              disabled={!compressMode}
            >
              {size}MB
            </button>
          ))}
        </div>
      </div>

      <div className="setting-group">
        <div className="setting-label">Resolution</div>
        <div className="size-grid">
          {TARGET_HEIGHTS.map((h) => {
            const tooBig = h !== "auto" && h > videoInfo.height;
            return (
              <button
                key={String(h)}
                className={`size-btn ${targetHeight === h ? "active" : ""}`}
                onClick={() => onTargetHeightChange(h)}
                disabled={!compressMode || tooBig}
                title={
                  tooBig
                    ? `Source is ${videoInfo.height}p — can't upscale`
                    : h === "auto"
                    ? "Pick the best resolution for the target size automatically"
                    : ""
                }
              >
                {h === "auto" ? "Auto" : h === 2160 ? "4K" : `${h}p`}
              </button>
            );
          })}
        </div>
      </div>

      <div className="setting-group">
        <div className="setting-label">Framerate</div>
        <div className="size-grid">
          {TARGET_FPS_OPTIONS.map((f) => {
            const tooFast = f !== "auto" && f > videoInfo.fps + 0.1;
            return (
              <button
                key={String(f)}
                className={`size-btn ${targetFps === f ? "active" : ""}`}
                onClick={() => onTargetFpsChange(f)}
                disabled={!reencoding || tooFast}
                title={
                  tooFast
                    ? `Source is ${videoInfo.fps.toFixed(0)} fps — can't go higher`
                    : f === "auto"
                    ? "Keep source frame rate"
                    : ""
                }
              >
                {f === "auto" ? "Auto" : f}
              </button>
            );
          })}
        </div>
      </div>

      <div className="setting-group">
        <div className="setting-label">Audio</div>
        <div className="audio-controls">
          <label
            className="checkbox"
            title={hasAudio ? "" : "Source has no audio"}
          >
            <input
              type="checkbox"
              checked={keepAudio && hasAudio}
              disabled={!hasAudio}
              onChange={(e) => onKeepAudioChange(e.target.checked)}
            />
            <span className="checkbox-label">Keep</span>
          </label>
          <div className="gain-wrap" title="Audio volume adjustment in decibels">
            <input
              type="number"
              min={-30}
              max={20}
              step={0.5}
              value={audioGainDb}
              disabled={!keepAudio || !hasAudio}
              onChange={(e) => {
                const v = parseFloat(e.target.value);
                onAudioGainDbChange(isNaN(v) ? 0 : v);
              }}
            />
            <span className="unit">dB</span>
          </div>
        </div>
      </div>

      <div className="info-panel">
        <div className="info-row">
          <span className="info-label">Length</span>
          <span className="info-value">{formatTime(segmentDuration, true)}</span>
        </div>
        {compressMode ? (
          <>
            <div className="info-row">
              <span className="info-label">Output</span>
              <span className="info-value">
                {effectiveWidth}×{effectiveHeight}
                {fpsDropped ? ` @ ${Math.round(effectiveFps)}fps` : ""}
                {" · "}
                {CODEC_LABELS[codec]}
                {(downscaled || fpsDropped) && (
                  <span style={{ color: "var(--text-faint)", marginLeft: 6 }}>
                    (from {videoInfo.width}×{videoInfo.height}
                    {fpsDropped ? ` @ ${Math.round(videoInfo.fps)}fps` : ""})
                  </span>
                )}
              </span>
            </div>
            <div className="info-row">
              <span className="info-label">Bitrate</span>
              <span className="info-value">{formatBitrate(bps)}</span>
            </div>
            <div className="info-row">
              <span className="info-label">Quality</span>
              <span className={`info-value ${quality?.tone || ""}`}>
                {quality?.label || "—"}
              </span>
            </div>
          </>
        ) : (
          <div className="info-row">
            <span className="info-label">Source</span>
            <span className="info-value">
              {videoInfo.width}×{videoInfo.height} ·{" "}
              {Math.round(videoInfo.fps)}fps · {videoInfo.video_codec}
            </span>
          </div>
        )}
      </div>

      <div className="spacer" />

      <button className="export-btn" onClick={onExport} disabled={!canExport}>
        <ExportIcon />
        Export
      </button>
    </div>
  );
}

function ExportIcon() {
  return (
    <svg
      width="13"
      height="13"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="2"
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      <path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4M7 10l5 5 5-5M12 15V3" />
    </svg>
  );
}
