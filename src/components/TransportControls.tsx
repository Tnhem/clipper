import { formatTime } from "../utils";

interface Props {
  playing: boolean;
  currentTime: number;
  duration: number;
  inPoint: number;
  outPoint: number;
  onTogglePlay: () => void;
  onSeek: (delta: number) => void;
  onSeekTo: (t: number) => void;
  onSetIn: () => void;
  onSetOut: () => void;
  onJumpIn: () => void;
  onJumpOut: () => void;
  fps: number;
}

export default function TransportControls(props: Props) {
  const frameStep = 1 / (props.fps > 0 ? props.fps : 30);

  return (
    <div className="transport">
      <div className="transport-group">
        <button className="transport-btn mark" onClick={props.onSetIn} title="Set in point (I)">
          <BracketIcon side="in" />
        </button>
        <button className="transport-btn" onClick={props.onJumpIn} title="Jump to in point">
          <JumpIcon side="in" />
        </button>
      </div>

      <div className="transport-divider" />

      <div className="transport-group">
        <button
          className="transport-btn"
          onClick={() => props.onSeek(-5)}
          title="Back 5s (Shift+Left)"
        >
          <SkipIcon dir="back" />
        </button>
        <button
          className="transport-btn"
          onClick={() => props.onSeek(-frameStep)}
          title="Previous frame (,)"
        >
          <FrameIcon dir="back" />
        </button>
        <button className="transport-btn play" onClick={props.onTogglePlay} title="Play/Pause (Space)">
          {props.playing ? <PauseIcon /> : <PlayIcon />}
        </button>
        <button
          className="transport-btn"
          onClick={() => props.onSeek(frameStep)}
          title="Next frame (.)"
        >
          <FrameIcon dir="forward" />
        </button>
        <button
          className="transport-btn"
          onClick={() => props.onSeek(5)}
          title="Forward 5s (Shift+Right)"
        >
          <SkipIcon dir="forward" />
        </button>
      </div>

      <div className="transport-divider" />

      <div className="transport-group">
        <button className="transport-btn" onClick={props.onJumpOut} title="Jump to out point">
          <JumpIcon side="out" />
        </button>
        <button className="transport-btn mark" onClick={props.onSetOut} title="Set out point (O)">
          <BracketIcon side="out" />
        </button>
      </div>

      <div className="transport-spacer" />

      <div className="time-display">
        <span>{formatTime(props.currentTime, true)}</span>
        <span className="sep">/</span>
        <span className="total">{formatTime(props.duration, true)}</span>
      </div>
    </div>
  );
}

function PlayIcon() {
  return (
    <svg width="11" height="11" viewBox="0 0 24 24" fill="currentColor">
      <path d="M8 5v14l11-7z" />
    </svg>
  );
}

function PauseIcon() {
  return (
    <svg width="11" height="11" viewBox="0 0 24 24" fill="currentColor">
      <path d="M6 4h4v16H6zM14 4h4v16h-4z" />
    </svg>
  );
}

function SkipIcon({ dir }: { dir: "back" | "forward" }) {
  return (
    <svg
      width="14"
      height="14"
      viewBox="0 0 24 24"
      fill="currentColor"
      style={{ transform: dir === "back" ? "scaleX(-1)" : undefined }}
    >
      <path d="M5 5v14l8-7zM14 5v14h2V5z" />
    </svg>
  );
}

function FrameIcon({ dir }: { dir: "back" | "forward" }) {
  return (
    <svg
      width="12"
      height="12"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="2"
      strokeLinecap="round"
      style={{ transform: dir === "back" ? "scaleX(-1)" : undefined }}
    >
      <path d="M9 6l6 6-6 6" />
      <path d="M18 6v12" />
    </svg>
  );
}

function BracketIcon({ side }: { side: "in" | "out" }) {
  if (side === "in") {
    return (
      <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.5" strokeLinecap="round">
        <path d="M8 4v16M8 4h6M8 20h6" />
      </svg>
    );
  }
  return (
    <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.5" strokeLinecap="round">
      <path d="M16 4v16M16 4h-6M16 20h-6" />
    </svg>
  );
}

function JumpIcon({ side }: { side: "in" | "out" }) {
  return (
    <svg
      width="12"
      height="12"
      viewBox="0 0 24 24"
      fill="currentColor"
      style={{ transform: side === "out" ? "scaleX(-1)" : undefined }}
    >
      <path d="M6 5v14h2V5zM10 12l9-7v14z" />
    </svg>
  );
}
