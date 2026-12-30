import { useEffect, useRef, useState, useCallback } from "react";
import { invoke, convertFileSrc } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import type {
  VideoInfo,
  ExportMode,
  Codec,
  TargetSize,
  TargetHeight,
  TargetFps,
  ProgressPayload,
} from "./types";
import DropZone from "./components/DropZone";
import VideoPlayer from "./components/VideoPlayer";
import Timeline from "./components/Timeline";
import TransportControls from "./components/TransportControls";
import SettingsBar from "./components/SettingsBar";
import ProgressOverlay from "./components/ProgressOverlay";
import { basename, stem } from "./utils";

export default function App() {
  const [filePath, setFilePath] = useState<string | null>(null);
  const [videoInfo, setVideoInfo] = useState<VideoInfo | null>(null);

  const [currentTime, setCurrentTime] = useState(0);
  const [duration, setDuration] = useState(0);
  const [playing, setPlaying] = useState(false);

  const [inPoint, setInPoint] = useState(0);
  const [outPoint, setOutPoint] = useState(0);

  const [mode, setMode] = useState<ExportMode>("compress");
  const [codec, setCodec] = useState<Codec>("h265");
  const [targetSize, setTargetSize] = useState<TargetSize>(25);
  const [targetHeight, setTargetHeight] = useState<TargetHeight>("auto");
  const [targetFps, setTargetFps] = useState<TargetFps>("auto");
  const [audioGainDb, setAudioGainDb] = useState(0);
  const [keepAudio, setKeepAudio] = useState(true);

  const [exporting, setExporting] = useState(false);
  const [progress, setProgress] = useState<ProgressPayload | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [ffmpegOk, setFfmpegOk] = useState<boolean | null>(null);

  const videoRef = useRef<HTMLVideoElement>(null);

  // ----- FFmpeg availability check -----
  useEffect(() => {
    invoke<boolean>("check_ffmpeg")
      .then(setFfmpegOk)
      .catch(() => setFfmpegOk(false));
  }, []);

  // ----- Export progress / completion events -----
  useEffect(() => {
    const unlistens: Promise<() => void>[] = [];

    unlistens.push(
      listen<ProgressPayload>("export-progress", (e) => {
        setProgress(e.payload);
      })
    );

    unlistens.push(
      listen("export-complete", () => {
        setExporting(false);
        setProgress(null);
      })
    );

    return () => {
      Promise.all(unlistens).then((fns) => fns.forEach((f) => f()));
    };
  }, []);

  // ----- File loading -----
  const loadFile = useCallback(async (path: string) => {
    try {
      const info = await invoke<VideoInfo>("get_video_info", { path });
      setVideoInfo(info);
      setFilePath(path);
      setInPoint(0);
      setOutPoint(info.duration);
      setCurrentTime(0);
      setDuration(info.duration);
      setKeepAudio(info.audio_codec !== null);
      setError(null);
    } catch (e) {
      setError(`Failed to load video: ${e}`);
    }
  }, []);

  const browseFile = useCallback(async () => {
    const selected = await openDialog({
      multiple: false,
      filters: [
        {
          name: "Video",
          extensions: ["mp4", "mov", "mkv", "avi", "webm", "m4v", "wmv", "flv"],
        },
      ],
    });
    if (selected && typeof selected === "string") {
      loadFile(selected);
    }
  }, [loadFile]);

  // ----- Drag-and-drop files into the window -----
  useEffect(() => {
    const unlistenP = listen<{ paths: string[] }>("tauri://drag-drop", (e) => {
      if (e.payload.paths.length > 0) {
        loadFile(e.payload.paths[0]);
      }
    });
    return () => {
      unlistenP.then((fn) => fn());
    };
  }, [loadFile]);

  // ----- Playback helpers -----
  const togglePlay = useCallback(() => {
    const v = videoRef.current;
    if (!v) return;
    if (v.paused) v.play();
    else v.pause();
  }, []);

  const seek = useCallback(
    (delta: number) => {
      const v = videoRef.current;
      if (!v) return;
      v.currentTime = Math.max(0, Math.min(duration, v.currentTime + delta));
    },
    [duration]
  );

  const seekTo = useCallback(
    (t: number) => {
      const v = videoRef.current;
      if (!v) return;
      v.currentTime = Math.max(0, Math.min(duration, t));
    },
    [duration]
  );

  const setInHere = useCallback(() => {
    setInPoint(Math.min(currentTime, outPoint - 0.05));
  }, [currentTime, outPoint]);

  const setOutHere = useCallback(() => {
    setOutPoint(Math.max(currentTime, inPoint + 0.05));
  }, [currentTime, inPoint]);

  // ----- Keyboard shortcuts -----
  useEffect(() => {
    const handler = (e: KeyboardEvent) => {
      if (exporting || !filePath) return;
      const target = e.target as HTMLElement;
      if (target.tagName === "INPUT") return;

      switch (e.key.toLowerCase()) {
        case " ":
          e.preventDefault();
          togglePlay();
          break;
        case "arrowleft":
          e.preventDefault();
          seek(e.shiftKey ? -5 : -0.5);
          break;
        case "arrowright":
          e.preventDefault();
          seek(e.shiftKey ? 5 : 0.5);
          break;
        case ",":
          e.preventDefault();
          seek(-1 / (videoInfo?.fps || 30));
          break;
        case ".":
          e.preventDefault();
          seek(1 / (videoInfo?.fps || 30));
          break;
        case "i":
          setInHere();
          break;
        case "o":
          setOutHere();
          break;
      }
    };
    window.addEventListener("keydown", handler);
    return () => window.removeEventListener("keydown", handler);
  }, [togglePlay, seek, setInHere, setOutHere, exporting, filePath, videoInfo]);

  // ----- Export -----
  const handleExport = useCallback(async () => {
    if (!filePath) return;

    const baseName = stem(filePath);
    const suffix =
      mode === "lossless" ? "cut" : mode === "precise" ? "trim" : `${targetSize}mb`;
    const suggested = `${baseName}_${suffix}.mp4`;

    const outputPath = await saveDialog({
      defaultPath: suggested,
      filters: [{ name: "MP4", extensions: ["mp4"] }],
    });

    if (!outputPath) return;

    setExporting(true);
    setProgress(null);
    setError(null);

    try {
      await invoke("export_video", {
        args: {
          input: filePath,
          output: outputPath,
          start_seconds: inPoint,
          end_seconds: outPoint,
          mode,
          codec,
          target_size_mb: mode === "compress" ? targetSize : null,
          target_height:
            mode === "compress" && targetHeight !== "auto" ? targetHeight : null,
          target_fps: targetFps !== "auto" ? targetFps : null,
          audio_gain_db: audioGainDb,
          keep_audio: keepAudio && videoInfo?.audio_codec !== null,
        },
      });
    } catch (e) {
      setError(String(e));
      setExporting(false);
      setProgress(null);
    }
  }, [filePath, mode, codec, targetSize, targetHeight, targetFps, audioGainDb, keepAudio, inPoint, outPoint, videoInfo]);

  const cancelExport = useCallback(async () => {
    await invoke("cancel_export");
    setExporting(false);
    setProgress(null);
  }, []);

  const videoSrc = filePath ? convertFileSrc(filePath) : null;

  return (
    <div className="app">
      <header className="header">
        <div className="logo">
          <div className="logo-mark" />
          <span>Clipper</span>
        </div>
        <div className="filename">{filePath ? basename(filePath) : "No file loaded"}</div>
        <div className="header-actions">
          <button className="icon-btn" onClick={browseFile} title="Open file">
            <FolderIcon />
          </button>
        </div>
      </header>

      {ffmpegOk === false && (
        <div className="setup-warning">
          <span>⚠</span>
          <span>
            <strong>FFmpeg not found on PATH.</strong> Install with{" "}
            <code>winget install Gyan.FFmpeg</code> and restart the app.
          </span>
        </div>
      )}

      <main className="main">
        {!filePath || !videoInfo ? (
          <DropZone onBrowse={browseFile} />
        ) : (
          <>
            <VideoPlayer
              ref={videoRef}
              src={videoSrc!}
              onTimeUpdate={setCurrentTime}
              onDurationChange={setDuration}
              onPlayingChange={setPlaying}
            />
            <TransportControls
              playing={playing}
              currentTime={currentTime}
              duration={duration}
              inPoint={inPoint}
              outPoint={outPoint}
              fps={videoInfo.fps}
              onTogglePlay={togglePlay}
              onSeek={seek}
              onSeekTo={seekTo}
              onSetIn={setInHere}
              onSetOut={setOutHere}
              onJumpIn={() => seekTo(inPoint)}
              onJumpOut={() => seekTo(outPoint)}
            />
            <Timeline
              duration={duration}
              currentTime={currentTime}
              inPoint={inPoint}
              outPoint={outPoint}
              onSeek={seekTo}
              onSetIn={setInPoint}
              onSetOut={setOutPoint}
            />
            <SettingsBar
              mode={mode}
              onModeChange={setMode}
              codec={codec}
              onCodecChange={setCodec}
              targetSize={targetSize}
              onTargetSizeChange={setTargetSize}
              targetHeight={targetHeight}
              onTargetHeightChange={setTargetHeight}
              targetFps={targetFps}
              onTargetFpsChange={setTargetFps}
              audioGainDb={audioGainDb}
              onAudioGainDbChange={setAudioGainDb}
              keepAudio={keepAudio}
              onKeepAudioChange={setKeepAudio}
              videoInfo={videoInfo}
              segmentDuration={outPoint - inPoint}
              onExport={handleExport}
              canExport={!exporting && outPoint > inPoint}
            />
          </>
        )}
      </main>

      {exporting && <ProgressOverlay progress={progress} onCancel={cancelExport} />}

      {error && (
        <div className="toast">
          <div className="toast-header">
            <div className="toast-title">Export failed</div>
            <button className="toast-close" onClick={() => setError(null)}>
              ×
            </button>
          </div>
          <div className="toast-body">{error}</div>
        </div>
      )}
    </div>
  );
}

function FolderIcon() {
  return (
    <svg
      width="14"
      height="14"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="2"
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      <path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z" />
    </svg>
  );
}
