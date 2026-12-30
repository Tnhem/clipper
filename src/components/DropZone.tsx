import { useState } from "react";

interface Props {
  onBrowse: () => void;
}

export default function DropZone({ onBrowse }: Props) {
  const [active, setActive] = useState(false);

  return (
    <div
      className={`dropzone ${active ? "active" : ""}`}
      onClick={onBrowse}
      onDragEnter={() => setActive(true)}
      onDragLeave={() => setActive(false)}
      onDrop={() => setActive(false)}
    >
      <div className="dropzone-icon">
        <svg width="32" height="32" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.5">
          <rect x="2" y="6" width="14" height="12" rx="2" />
          <path d="m22 8-6 4 6 4V8Z" />
        </svg>
      </div>
      <div className="dropzone-text">Drop a video here or click to browse</div>
      <div className="dropzone-hint">
        <span>Supports</span>
        <span className="kbd">mp4</span>
        <span className="kbd">mov</span>
        <span className="kbd">mkv</span>
        <span className="kbd">webm</span>
      </div>
    </div>
  );
}
