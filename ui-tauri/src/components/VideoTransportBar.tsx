import { Pause, Play, Repeat } from "lucide-react";
import type { VideoSessionState } from "../types";

interface VideoTransportBarProps {
  video: VideoSessionState;
  onTogglePlay: () => void;
  onSeek: (frame: number) => void;
  onToggleLoop: () => void;
}

function fmtTimecode(frame: number, fps: number): string {
  const sec = frame / Math.max(1, fps);
  const m = Math.floor(sec / 60);
  const s = Math.floor(sec % 60);
  const f = Math.floor(frame % Math.max(1, Math.round(fps)));
  return `${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}:${String(f).padStart(2, "0")}`;
}

export function VideoTransportBar({ video, onTogglePlay, onSeek, onToggleLoop }: VideoTransportBarProps) {
  const fps = video.info ? video.info.fps.num / Math.max(1, video.info.fps.den) : 24;
  const total = video.info?.frame_count ?? Math.max(1, Math.round((video.info?.duration_secs ?? 1) * fps));
  const maxFrame = Math.max(0, total - 1);

  return (
    <div className="glass-panel video-transport" style={{ "--m-rgb": "108, 122, 245" } as React.CSSProperties}>
      <button type="button" className="strip-icon-btn is-active" onClick={onTogglePlay} style={{ width: 26, height: 26, color: "#eceff4", background: "rgba(108,122,245,0.34)" }}>
        {video.playing ? <Pause size={13} fill="currentColor" /> : <Play size={13} fill="currentColor" />}
      </button>

      <span className="tabular" style={{ fontSize: 11, color: "rgba(236,239,244,0.78)", minWidth: 60 }}>
        {fmtTimecode(video.frame, fps)}
      </span>

      <input
        type="range"
        className="sl-input"
        style={{ flex: 1, "--pct": `${maxFrame > 0 ? (video.frame / maxFrame) * 100 : 0}%` } as React.CSSProperties}
        min={0}
        max={maxFrame}
        step={1}
        value={Math.min(maxFrame, video.frame)}
        onChange={(e) => onSeek(parseInt(e.target.value, 10))}
      />

      <span className="tabular" style={{ fontSize: 10.5, color: "rgba(236,239,244,0.58)" }}>
        {video.frame + 1} / {total}
      </span>

      <button type="button" className={`strip-icon-btn ${video.loopEnabled ? "is-active" : ""}`} onClick={onToggleLoop} title="Loop">
        <Repeat size={13} />
      </button>
    </div>
  );
}
