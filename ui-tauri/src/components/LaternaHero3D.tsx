import { useEffect, useRef, useState } from "react";
import type { Translator } from "../lib/i18n";

type HeroModel = "laterna" | "rolleiflex";
type HeroMode = "dither" | "ascii";

interface Point3D {
  x: number;
  y: number;
  z: number;
  nx: number;
  ny: number;
  nz: number;
  color: [number, number, number];
  kind: "body" | "brass" | "lens" | "glow" | "prism";
}

const PRISM_BANDS: [number, number, number][] = [
  [232, 30, 79],   // Crimson
  [240, 92, 69],   // Coral
  [245, 140, 56],  // Orange
  [245, 216, 96],  // Yellow
  [232, 168, 191], // Rose
  [64, 88, 218],   // Cobalt
];

const BAYER4 = [
  [0, 8, 2, 10],
  [12, 4, 14, 6],
  [3, 11, 1, 9],
  [15, 7, 13, 5],
];

const ASCII_RAMP = " .:-=+*#%@";

function makeRng(seed: number) {
  let s = seed >>> 0;
  return () => {
    s = (s * 1664525 + 1013904223) >>> 0;
    return s / 4294967296;
  };
}

function buildLaternaPoints(): Point3D[] {
  const pts: Point3D[] = [];
  const rand = makeRng(4207);

  // Main lantern housing (centered slightly left so prism ray fans cleanly right)
  const ox = -0.32;
  const bw = 0.78, bh = 0.92, bd = 0.68;
  for (let i = 0; i < 620; i++) {
    const face = Math.floor(rand() * 6);
    let x = 0, y = 0, z = 0, nx = 0, ny = 0, nz = 0;
    const u = rand() - 0.5;
    const v = rand() - 0.5;
    if (face === 0) { x = bw / 2; y = v * bh; z = u * bd; nx = 1; }
    else if (face === 1) { x = -bw / 2; y = v * bh; z = u * bd; nx = -1; }
    else if (face === 2) { x = u * bw; y = bh / 2; z = v * bd; ny = 1; }
    else if (face === 3) { x = u * bw; y = -bh / 2; z = v * bd; ny = -1; }
    else if (face === 4) { x = u * bw; y = v * bh; z = bd / 2; nz = 1; }
    else { x = u * bw; y = v * bh; z = -bd / 2; nz = -1; }
    const edge = Math.abs(u) > 0.43 || Math.abs(v) > 0.43;
    pts.push({
      x: x + ox,
      y: y + 0.04,
      z,
      nx, ny, nz,
      color: edge ? [214, 178, 122] : [142, 152, 170],
      kind: edge ? "brass" : "body",
    });
  }

  // Curved top chimney & dome cap
  for (let i = 0; i < 220; i++) {
    const ang = rand() * Math.PI * 2;
    const t = rand();
    const r = t < 0.72 ? 0.22 : 0.22 + (0.14 * Math.sin(((t - 0.72) / 0.28) * Math.PI));
    const y = -0.44 - t * 0.42;
    pts.push({
      x: ox + Math.cos(ang) * r,
      y,
      z: Math.sin(ang) * r,
      nx: Math.cos(ang),
      ny: t > 0.8 ? -0.6 : 0,
      nz: Math.sin(ang),
      color: t > 0.7 ? [232, 186, 114] : [170, 176, 190],
      kind: t > 0.7 ? "brass" : "body",
    });
  }

  // Rear curved handle
  for (let i = 0; i < 70; i++) {
    const t = i / 69;
    const a = (t - 0.5) * Math.PI * 1.05;
    pts.push({
      x: ox - bw / 2 - 0.16 * Math.cos(a),
      y: 0.04 + 0.30 * Math.sin(a),
      z: (rand() - 0.5) * 0.04,
      nx: -Math.cos(a), ny: Math.sin(a), nz: 0,
      color: [224, 182, 112],
      kind: "brass",
    });
  }

  // Stepped brass projection lens barrel pointing +X
  for (let i = 0; i < 260; i++) {
    const ang = rand() * Math.PI * 2;
    const t = rand();
    const r = t < 0.45 ? 0.30 : t < 0.8 ? 0.23 : 0.26;
    const x = ox + bw / 2 + t * 0.52;
    pts.push({
      x,
      y: 0.02 + Math.cos(ang) * r,
      z: Math.sin(ang) * r,
      nx: 0.25,
      ny: Math.cos(ang),
      nz: Math.sin(ang),
      color: t > 0.8 ? [246, 212, 146] : [224, 178, 108],
      kind: "brass",
    });
  }

  // Glowing lens aperture disc
  const lensX = ox + bw / 2 + 0.53;
  for (let i = 0; i < 110; i++) {
    const ang = rand() * Math.PI * 2;
    const r = Math.sqrt(rand()) * 0.20;
    pts.push({
      x: lensX,
      y: 0.02 + Math.cos(ang) * r,
      z: Math.sin(ang) * r,
      nx: 1, ny: 0, nz: 0,
      color: [255, 240, 200],
      kind: "glow",
    });
  }

  // Dramatic 6-band Prism Rainbow fan emerging from lens
  for (let i = 0; i < 340; i++) {
    const bandIdx = i % PRISM_BANDS.length;
    const bandCenter = (bandIdx - 2.5) / 3.0; // -0.83..+0.83
    const dist = 0.06 + rand() * 1.15;
    const spreadY = bandCenter * (0.14 + dist * 0.52) + (rand() - 0.5) * 0.07;
    const spreadZ = (rand() - 0.5) * (0.08 + dist * 0.36);
    pts.push({
      x: lensX + dist,
      y: 0.02 + spreadY,
      z: spreadZ,
      nx: 0.6, ny: 0.2, nz: 0.7,
      color: PRISM_BANDS[bandIdx],
      kind: "prism",
    });
  }

  return pts;
}

function buildRolleiflexPoints(): Point3D[] {
  const pts: Point3D[] = [];
  const rand = makeRng(6001);

  // Iconic boxy TLR body
  const bw = 0.74, bh = 1.06, bd = 0.72;
  for (let i = 0; i < 660; i++) {
    const face = Math.floor(rand() * 6);
    let x = 0, y = 0, z = 0, nx = 0, ny = 0, nz = 0;
    const u = rand() - 0.5;
    const v = rand() - 0.5;
    if (face === 0) { x = bw / 2; y = v * bh; z = u * bd; nx = 1; }
    else if (face === 1) { x = -bw / 2; y = v * bh; z = u * bd; nx = -1; }
    else if (face === 2) { x = u * bw; y = bh / 2; z = v * bd; ny = 1; }
    else if (face === 3) { x = u * bw; y = -bh / 2; z = v * bd; ny = -1; }
    else if (face === 4) { x = u * bw; y = v * bh; z = bd / 2; nz = 1; }
    else { x = u * bw; y = v * bh; z = -bd / 2; nz = -1; }
    const chrome = Math.abs(u) > 0.44 || Math.abs(v) > 0.45;
    pts.push({
      x, y: y + 0.14, z,
      nx, ny, nz,
      color: chrome ? [220, 226, 238] : [118, 124, 138],
      kind: chrome ? "brass" : "body",
    });
  }

  // Open waist-level viewfinder hood on top
  const hw = 0.68, hh = 0.36, hd = 0.62;
  for (let i = 0; i < 200; i++) {
    const face = Math.floor(rand() * 4);
    const u = rand() - 0.5;
    const v = rand() - 0.5;
    let x = 0, z = 0, nx = 0, nz = 0;
    if (face === 0) { x = hw / 2; z = u * hd; nx = 1; }
    else if (face === 1) { x = -hw / 2; z = u * hd; nx = -1; }
    else if (face === 2) { x = u * hw; z = hd / 2; nz = 1; }
    else { x = u * hw; z = -hd / 2; nz = -1; }
    pts.push({
      x,
      y: -0.40 - (v + 0.5) * hh,
      z,
      nx, ny: -0.2, nz,
      color: [204, 212, 226],
      kind: "brass",
    });
  }

  // Twin stacked lenses pointing +Z (viewing lens upper, taking lens lower)
  const lensCenters = [-0.08, 0.36];
  for (let li = 0; li < lensCenters.length; li++) {
    const ly = lensCenters[li];
    const rad = li === 0 ? 0.19 : 0.21;
    for (let i = 0; i < 160; i++) {
      const ang = rand() * Math.PI * 2;
      const t = rand();
      pts.push({
        x: Math.cos(ang) * rad,
        y: ly + Math.sin(ang) * rad,
        z: bd / 2 + t * 0.24,
        nx: Math.cos(ang),
        ny: Math.sin(ang),
        nz: 0.25,
        color: t > 0.72 ? [238, 242, 248] : [184, 192, 206],
        kind: "lens",
      });
    }
    // Glowing prism-tinted glass element
    for (let i = 0; i < 60; i++) {
      const ang = rand() * Math.PI * 2;
      const r = Math.sqrt(rand()) * (rad * 0.78);
      const band = PRISM_BANDS[(i + li * 2) % PRISM_BANDS.length];
      pts.push({
        x: Math.cos(ang) * r,
        y: ly + Math.sin(ang) * r,
        z: bd / 2 + 0.25,
        nx: 0, ny: 0, nz: 1,
        color: [
          Math.round(band[0] * 0.55 + 115),
          Math.round(band[1] * 0.55 + 115),
          Math.round(band[2] * 0.55 + 115),
        ],
        kind: "glow",
      });
    }
  }

  // Side focus knob
  for (let i = 0; i < 70; i++) {
    const ang = rand() * Math.PI * 2;
    const t = rand();
    pts.push({
      x: bw / 2 + t * 0.16,
      y: 0.16 + Math.cos(ang) * 0.19,
      z: Math.sin(ang) * 0.19,
      nx: 0.5, ny: Math.cos(ang), nz: Math.sin(ang),
      color: [224, 194, 146],
      kind: "brass",
    });
  }

  // Subtle diagonal prism flare emerging near the front taking lens
  for (let i = 0; i < 220; i++) {
    const bIdx = i % PRISM_BANDS.length;
    const bOff = (bIdx - 2.5) / 3.0;
    const dist = 0.08 + rand() * 0.85;
    pts.push({
      x: dist * 0.55 + bOff * 0.22 + (rand() - 0.5) * 0.06,
      y: 0.36 + bOff * (0.14 + dist * 0.34),
      z: bd / 2 + 0.28 + dist * 0.72,
      nx: 0.4, ny: 0.2, nz: 0.8,
      color: PRISM_BANDS[bIdx],
      kind: "prism",
    });
  }

  return pts;
}

const LATERNA_POINTS = buildLaternaPoints();
const ROLLEI_POINTS = buildRolleiflexPoints();

interface LaternaHero3DProps {
  hovered: boolean;
  t: Translator;
}

export function LaternaHero3D({ hovered, t }: LaternaHero3DProps) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const [model, setModel] = useState<HeroModel>("laterna");
  const [mode, setMode] = useState<HeroMode>("dither");
  const mouseRef = useRef({ x: 0, y: 0 });
  const hoveredRef = useRef(hovered);
  hoveredRef.current = hovered;

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    const points = model === "laterna" ? LATERNA_POINTS : ROLLEI_POINTS;
    let rafId = 0;
    let angle = -0.35;
    let last = performance.now();

    const draw = (now: number) => {
      const dt = Math.min(0.05, (now - last) / 1000);
      last = now;
      angle += dt * (hoveredRef.current ? 0.75 : 0.46);

      const rect = canvas.getBoundingClientRect();
      const dpr = Math.min(window.devicePixelRatio || 1, 2);
      const cw = Math.max(240, Math.round(rect.width));
      const ch = Math.max(180, Math.round(rect.height));
      if (canvas.width !== cw * dpr || canvas.height !== ch * dpr) {
        canvas.width = cw * dpr;
        canvas.height = ch * dpr;
      }
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      ctx.clearRect(0, 0, cw, ch);

      const rotY = angle + mouseRef.current.x * 0.55;
      const rotX = -0.18 + Math.sin(angle * 0.65) * 0.08 + mouseRef.current.y * 0.35;
      const cosY = Math.cos(rotY), sinY = Math.sin(rotY);
      const cosX = Math.cos(rotX), sinX = Math.sin(rotX);

      const fov = Math.min(cw, ch) * 0.78;
      const camZ = 3.1;
      const cx = cw * 0.5;
      const cy = ch * 0.52;
      const boost = hoveredRef.current ? 1.25 : 1.0;

      // Subtle ambient prism bloom behind object
      const radGrad = ctx.createRadialGradient(cx, cy, 10, cx, cy, Math.min(cw, ch) * 0.48);
      radGrad.addColorStop(0, hoveredRef.current ? "rgba(245, 160, 82, 0.16)" : "rgba(240, 120, 80, 0.09)");
      radGrad.addColorStop(0.55, "rgba(74, 96, 218, 0.055)");
      radGrad.addColorStop(1, "rgba(0, 0, 0, 0)");
      ctx.fillStyle = radGrad;
      ctx.fillRect(0, 0, cw, ch);

      const projected: { sx: number; sy: number; z: number; lum: number; p: Point3D }[] = new Array(points.length);
      for (let i = 0; i < points.length; i++) {
        const p = points[i];
        // Rotate Y then X
        const x1 = p.x * cosY + p.z * sinY;
        const z1 = -p.x * sinY + p.z * cosY;
        const y2 = p.y * cosX - z1 * sinX;
        const z2 = p.y * sinX + z1 * cosX;

        const nx1 = p.nx * cosY + p.nz * sinY;
        const nz1 = -p.nx * sinY + p.nz * cosY;
        const ny2 = p.ny * cosX - nz1 * sinX;
        const nz2 = p.ny * sinX + nz1 * cosX;

        const depth = camZ + z2;
        const persp = fov / Math.max(0.6, depth);
        const sx = cx + x1 * persp;
        const sy = cy + y2 * persp;

        // Key light + subtle rim
        const ndl = Math.max(0, nx1 * 0.52 + ny2 * -0.44 + nz2 * 0.72);
        const lum = p.kind === "glow" || p.kind === "prism"
          ? Math.min(1, (0.72 + ndl * 0.28) * boost)
          : Math.min(1, (0.28 + ndl * 0.72) * boost);
        projected[i] = { sx, sy, z: z2, lum, p };
      }

      projected.sort((a, b) => b.z - a.z);

      if (mode === "ascii") {
        ctx.textAlign = "center";
        ctx.textBaseline = "middle";
        for (let i = 0; i < projected.length; i++) {
          const item = projected[i];
          const depthAlpha = Math.min(1, Math.max(0.22, 0.78 - item.z * 0.28));
          const charIdx = Math.min(
            ASCII_RAMP.length - 1,
            Math.max(1, Math.floor(item.lum * (ASCII_RAMP.length - 1)))
          );
          const chGlyph = item.p.kind === "prism" ? "*" : ASCII_RAMP[charIdx];
          const size = Math.max(8, Math.min(13, 10.5 - item.z * 1.4));
          ctx.font = `600 ${size.toFixed(1)}px "Cascadia Mono", "Consolas", ui-monospace, monospace`;
          const [r, g, b] = item.p.color;
          ctx.fillStyle = `rgba(${r},${g},${b},${(depthAlpha * (0.45 + 0.55 * item.lum)).toFixed(3)})`;
          ctx.fillText(chGlyph, item.sx, item.sy);
        }
      } else {
        for (let i = 0; i < projected.length; i++) {
          const item = projected[i];
          const bVal = BAYER4[Math.abs(Math.round(item.sy * 0.45)) % 4][Math.abs(Math.round(item.sx * 0.45)) % 4] / 16;
          if (item.p.kind === "body" && item.lum < bVal * 0.72) continue;
          const depthScale = Math.max(0.65, 1.35 - item.z * 0.22);
          const sz = (item.p.kind === "prism" ? 3.2 : item.p.kind === "glow" ? 3.6 : 2.8) * depthScale;
          const alpha = Math.min(0.96, (item.p.kind === "prism" ? 0.65 : 0.42 + item.lum * 0.54));
          const [r, g, b] = item.p.color;
          ctx.fillStyle = `rgba(${r},${g},${b},${alpha.toFixed(3)})`;
          ctx.fillRect(item.sx - sz * 0.5, item.sy - sz * 0.5, sz, sz);
        }
      }

      rafId = requestAnimationFrame(draw);
    };

    rafId = requestAnimationFrame(draw);
    return () => cancelAnimationFrame(rafId);
  }, [model, mode]);

  return (
    <div
      style={{ position: "relative", width: "100%", height: 260, display: "flex", alignItems: "center", justifyContent: "center" }}
      onMouseMove={(e) => {
        const r = e.currentTarget.getBoundingClientRect();
        mouseRef.current = {
          x: ((e.clientX - r.left) / Math.max(1, r.width) - 0.5) * 2,
          y: ((e.clientY - r.top) / Math.max(1, r.height) - 0.5) * 2,
        };
      }}
      onMouseLeave={() => {
        mouseRef.current = { x: 0, y: 0 };
      }}
    >
      <canvas ref={canvasRef} style={{ width: "100%", height: "100%", display: "block" }} />

      <div
        style={{
          position: "absolute",
          bottom: 4,
          left: "50%",
          transform: "translateX(-50%)",
          display: "flex",
          gap: 8,
          zIndex: 4,
          width: "max-content",
          whiteSpace: "nowrap",
        }}
        onClick={(e) => e.stopPropagation()}
      >
        <div className="seg-bar" style={{ padding: 2, borderRadius: 999, flexShrink: 0 }}>
          <button
            type="button"
            className={`seg-btn ${model === "laterna" ? "is-active" : ""}`}
            style={{ borderRadius: 999, padding: "2px 10px", fontSize: 10, flex: "none", whiteSpace: "nowrap" }}
            onClick={() => setModel("laterna")}
          >
            {t("hero.model_laterna", "Laterna")}
          </button>
          <button
            type="button"
            className={`seg-btn ${model === "rolleiflex" ? "is-active" : ""}`}
            style={{ borderRadius: 999, padding: "2px 10px", fontSize: 10, flex: "none", whiteSpace: "nowrap" }}
            onClick={() => setModel("rolleiflex")}
          >
            {t("hero.model_rolleiflex", "Rolleiflex")}
          </button>
        </div>

        <div className="seg-bar" style={{ padding: 2, borderRadius: 999, flexShrink: 0 }}>
          <button
            type="button"
            className={`seg-btn ${mode === "dither" ? "is-active" : ""}`}
            style={{ borderRadius: 999, padding: "2px 10px", fontSize: 10, flex: "none", whiteSpace: "nowrap" }}
            onClick={() => setMode("dither")}
          >
            {t("hero.mode_dither", "Dither")}
          </button>
          <button
            type="button"
            className={`seg-btn ${mode === "ascii" ? "is-active" : ""}`}
            style={{ borderRadius: 999, padding: "2px 10px", fontSize: 10, flex: "none", whiteSpace: "nowrap" }}
            onClick={() => setMode("ascii")}
          >
            {t("hero.mode_ascii", "ASCII")}
          </button>
        </div>
      </div>
    </div>
  );
}
