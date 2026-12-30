import { forwardRef, useEffect } from "react";

interface Props {
  src: string;
  onTimeUpdate: (t: number) => void;
  onDurationChange: (d: number) => void;
  onPlayingChange: (playing: boolean) => void;
}

const VideoPlayer = forwardRef<HTMLVideoElement, Props>(function VideoPlayer(
  { src, onTimeUpdate, onDurationChange, onPlayingChange },
  ref
) {
  // Force a reload when src changes by resetting the element
  useEffect(() => {
    const v = (ref as React.MutableRefObject<HTMLVideoElement | null>).current;
    if (v) {
      v.load();
    }
  }, [src, ref]);

  return (
    <div className="video-stage">
      <video
        ref={ref}
        src={src}
        onTimeUpdate={(e) => onTimeUpdate(e.currentTarget.currentTime)}
        onLoadedMetadata={(e) => onDurationChange(e.currentTarget.duration)}
        onPlay={() => onPlayingChange(true)}
        onPause={() => onPlayingChange(false)}
        preload="auto"
      />
    </div>
  );
});

export default VideoPlayer;
