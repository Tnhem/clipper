import type { ProgressPayload } from "../types";
import { formatTime } from "../utils";

interface Props {
  progress: ProgressPayload | null;
  onCancel: () => void;
}

export default function ProgressOverlay({ progress, onCancel }: Props) {
  const pct = progress && progress.total_seconds > 0
    ? Math.min(100, (progress.current_seconds / progress.total_seconds) * 100)
    : 0;

  const eta = progress && progress.speed > 0
    ? (progress.total_seconds - progress.current_seconds) / progress.speed
    : null;

  return (
    <div className="progress-overlay">
      <div className="progress-card">
        <div className="progress-title">Exporting</div>
        <div className="progress-subtitle">
          {progress
            ? `${formatTime(progress.current_seconds)} of ${formatTime(progress.total_seconds)}`
            : "Initializing..."}
        </div>

        <div className="progress-bar">
          <div className="progress-fill" style={{ width: `${pct}%` }} />
        </div>

        <div className="progress-stats">
          <span>{pct.toFixed(1)}%</span>
          <span>{progress ? `${progress.speed.toFixed(1)}x speed` : ""}</span>
          <span>{eta !== null ? `${formatTime(eta)} remaining` : ""}</span>
        </div>

        <button className="cancel-btn" onClick={onCancel}>
          Cancel
        </button>
      </div>
    </div>
  );
}
