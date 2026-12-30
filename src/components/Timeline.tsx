import { useCallback, useEffect, useRef, useState } from "react";

interface Props {
  duration: number;
  currentTime: number;
  inPoint: number;
  outPoint: number;
  onSeek: (t: number) => void;
  onSetIn: (t: number) => void;
  onSetOut: (t: number) => void;
}

type DragKind = "in" | "out" | "seek" | null;

const TICK_COUNT = 40;

export default function Timeline({
  duration,
  currentTime,
  inPoint,
  outPoint,
  onSeek,
  onSetIn,
  onSetOut,
}: Props) {
  const trackRef = useRef<HTMLDivElement>(null);
  const [dragging, setDragging] = useState<DragKind>(null);

  const xToTime = useCallback(
    (clientX: number) => {
      const el = trackRef.current;
      if (!el) return 0;
      const rect = el.getBoundingClientRect();
      const ratio = Math.max(0, Math.min(1, (clientX - rect.left) / rect.width));
      return ratio * duration;
    },
    [duration]
  );

  const startDrag = (kind: Exclude<DragKind, null>) => (e: React.PointerEvent) => {
    e.stopPropagation();
    (e.target as HTMLElement).setPointerCapture(e.pointerId);
    setDragging(kind);
    // For seek drags, also seek immediately
    if (kind === "seek") {
      onSeek(xToTime(e.clientX));
    }
  };

  useEffect(() => {
    if (!dragging) return;

    const handleMove = (e: PointerEvent) => {
      const t = xToTime(e.clientX);
      if (dragging === "in") {
        onSetIn(Math.min(t, outPoint - 0.05));
      } else if (dragging === "out") {
        onSetOut(Math.max(t, inPoint + 0.05));
      } else if (dragging === "seek") {
        onSeek(t);
      }
    };

    const handleUp = () => setDragging(null);

    window.addEventListener("pointermove", handleMove);
    window.addEventListener("pointerup", handleUp);
    return () => {
      window.removeEventListener("pointermove", handleMove);
      window.removeEventListener("pointerup", handleUp);
    };
  }, [dragging, xToTime, inPoint, outPoint, onSeek, onSetIn, onSetOut]);

  const inPct = duration > 0 ? (inPoint / duration) * 100 : 0;
  const outPct = duration > 0 ? (outPoint / duration) * 100 : 100;
  const headPct = duration > 0 ? (currentTime / duration) * 100 : 0;

  return (
    <div className="timeline-wrap">
      <div className="timeline" ref={trackRef} onPointerDown={startDrag("seek")}>
        <div className="timeline-ticks">
          {Array.from({ length: TICK_COUNT }).map((_, i) => (
            <div key={i} className="timeline-tick" />
          ))}
        </div>

        <div
          className="timeline-region"
          style={{ left: `${inPct}%`, width: `${outPct - inPct}%` }}
        />

        <div
          className="timeline-handle in"
          style={{ left: `calc(${inPct}% - 4px)` }}
          onPointerDown={startDrag("in")}
        />
        <div
          className="timeline-handle out"
          style={{ left: `calc(${outPct}% - 4px)` }}
          onPointerDown={startDrag("out")}
        />

        <div className="timeline-playhead" style={{ left: `${headPct}%` }} />
      </div>
    </div>
  );
}
