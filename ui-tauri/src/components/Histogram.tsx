import { useMemo } from "react";
import type { HistogramData } from "../types";

const W = 300;
const H = 76;

function buildSmoothPath(values: number[]): { line: string; area: string } {
  if (!values || values.length < 2) {
    return { line: "", area: "" };
  }
  const pts = values.map((v, i) => ({
    x: (i / (values.length - 1)) * W,
    y: H - 2 - Math.min(1, Math.max(0, v)) * (H - 8),
  }));
  let line = `M ${pts[0].x.toFixed(1)} ${pts[0].y.toFixed(1)}`;
  for (let i = 0; i < pts.length - 1; i++) {
    const p0 = pts[Math.max(0, i - 1)];
    const p1 = pts[i];
    const p2 = pts[i + 1];
    const p3 = pts[Math.min(pts.length - 1, i + 2)];
    const cp1x = p1.x + (p2.x - p0.x) / 6;
    const cp1y = Math.min(H - 1, Math.max(2, p1.y + (p2.y - p0.y) / 6));
    const cp2x = p2.x - (p3.x - p1.x) / 6;
    const cp2y = Math.min(H - 1, Math.max(2, p2.y - (p3.y - p1.y) / 6));
    line += ` C ${cp1x.toFixed(1)} ${cp1y.toFixed(1)}, ${cp2x.toFixed(1)} ${cp2y.toFixed(1)}, ${p2.x.toFixed(1)} ${p2.y.toFixed(1)}`;
  }
  const area = `${line} L ${W} ${H} L 0 ${H} Z`;
  return { line, area };
}

export function Histogram({ data }: { data: HistogramData | null }) {
  const paths = useMemo(() => {
    if (!data) return null;
    return {
      luma: buildSmoothPath(data.luma),
      r: buildSmoothPath(data.r),
      g: buildSmoothPath(data.g),
      b: buildSmoothPath(data.b),
    };
  }, [data]);

  return (
    <div className="histogram-card">
      <div className="histogram-header">
        <span>RGB Histogram</span>
      </div>
      <svg className="histogram-svg" viewBox={`0 0 ${W} ${H}`} preserveAspectRatio="none">
        <defs>
          <linearGradient id="hg-luma" x1="0" y1="0" x2="0" y2="1">
            <stop offset="0%" stopColor="rgba(232,236,244,0.34)" />
            <stop offset="100%" stopColor="rgba(232,236,244,0.03)" />
          </linearGradient>
          <linearGradient id="hg-r" x1="0" y1="0" x2="0" y2="1">
            <stop offset="0%" stopColor="rgba(240,92,92,0.42)" />
            <stop offset="100%" stopColor="rgba(240,92,92,0.02)" />
          </linearGradient>
          <linearGradient id="hg-g" x1="0" y1="0" x2="0" y2="1">
            <stop offset="0%" stopColor="rgba(66,204,136,0.38)" />
            <stop offset="100%" stopColor="rgba(66,204,136,0.02)" />
          </linearGradient>
          <linearGradient id="hg-b" x1="0" y1="0" x2="0" y2="1">
            <stop offset="0%" stopColor="rgba(74,158,255,0.44)" />
            <stop offset="100%" stopColor="rgba(74,158,255,0.02)" />
          </linearGradient>
        </defs>

        {/* Faint grid matching sheet1 / sheet4 */}
        {[19, 38, 57].map((y) => (
          <line key={y} x1={0} y1={y} x2={W} y2={y} stroke="rgba(255,255,255,0.065)" strokeWidth="0.75" />
        ))}
        {[75, 150, 225].map((x) => (
          <line key={x} x1={x} y1={0} x2={x} y2={H} stroke="rgba(255,255,255,0.065)" strokeWidth="0.75" />
        ))}

        {paths && (
          <g style={{ mixBlendMode: "screen" }}>
            <path d={paths.luma.area} fill="url(#hg-luma)" />
            <path d={paths.r.area} fill="url(#hg-r)" />
            <path d={paths.g.area} fill="url(#hg-g)" />
            <path d={paths.b.area} fill="url(#hg-b)" />
            <path d={paths.luma.line} fill="none" stroke="rgba(220,226,236,0.45)" strokeWidth="1" />
            <path d={paths.r.line} fill="none" stroke="rgba(248,108,108,0.88)" strokeWidth="1.25" />
            <path d={paths.g.line} fill="none" stroke="rgba(82,218,148,0.84)" strokeWidth="1.25" />
            <path d={paths.b.line} fill="none" stroke="rgba(96,174,255,0.9)" strokeWidth="1.25" />
          </g>
        )}
      </svg>
    </div>
  );
}
