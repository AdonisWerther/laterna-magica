import { useEffect, useRef, useState } from "react";
import type { Translator } from "../lib/i18n";

type HeroModel = "laterna" | "rolleiflex";
type HeroMode = "dither" | "ascii";

const KIND_BODY = 0;
const KIND_BRASS = 1;
const KIND_LENS = 2;
const KIND_GLOW = 3;
const KIND_PRISM = 4;

interface Point3D {
  x: number;
  y: number;
  z: number;
  nx: number;
  ny: number;
  nz: number;
  r: number;
  g: number;
  b: number;
  kind: number;
  mass: number;
}

interface PackedGeometry {
  count: number;
  px: Float32Array;
  py: Float32Array;
  pz: Float32Array;
  nx: Float32Array;
  ny: Float32Array;
  nz: Float32Array;
  colR: Uint8Array;
  colG: Uint8Array;
  colB: Uint8Array;
  kind: Uint8Array;
  mass: Float32Array;
}

const PRISM_BANDS: [number, number, number][] = [
  [238, 42, 88],   // Crimson
  [246, 98, 72],   // Coral
  [250, 152, 58],  // Orange
  [250, 224, 106], // Yellow
  [236, 170, 200], // Rose
  [76, 108, 236],  // Cobalt
];

const BAYER4 = [
  [0, 8, 2, 10],
  [12, 4, 14, 6],
  [3, 11, 1, 9],
  [15, 7, 13, 5],
];

const ASCII_RAMP = " .:-=+*#%@";
const DEPTH_BUCKETS = 64;

function makeRng(seed: number) {
  let s = seed >>> 0;
  return () => {
    s = (s * 1664525 + 1013904223) >>> 0;
    return s / 4294967296;
  };
}

function packGeometry(pts: Point3D[]): PackedGeometry {
  const n = pts.length;
  const px = new Float32Array(n);
  const py = new Float32Array(n);
  const pz = new Float32Array(n);
  const nx = new Float32Array(n);
  const ny = new Float32Array(n);
  const nz = new Float32Array(n);
  const colR = new Uint8Array(n);
  const colG = new Uint8Array(n);
  const colB = new Uint8Array(n);
  const kind = new Uint8Array(n);
  const mass = new Float32Array(n);
  for (let i = 0; i < n; i++) {
    const p = pts[i];
    px[i] = p.x;
    py[i] = p.y;
    pz[i] = p.z;
    nx[i] = p.nx;
    ny[i] = p.ny;
    nz[i] = p.nz;
    colR[i] = p.r;
    colG[i] = p.g;
    colB[i] = p.b;
    kind[i] = p.kind;
    mass[i] = p.mass;
  }
  return { count: n, px, py, pz, nx, ny, nz, colR, colG, colB, kind, mass };
}

function buildLaternaPoints(): PackedGeometry {
  const pts: Point3D[] = [];
  const rand = makeRng(4207);

  const push = (
    x: number,
    y: number,
    z: number,
    nx: number,
    ny: number,
    nz: number,
    r: number,
    g: number,
    b: number,
    kind: number,
    mass = 1.0
  ) => {
    pts.push({ x, y, z, nx, ny, nz, r, g, b, kind, mass });
  };

  const ox = -0.34;
  const bw = 0.78;
  const bh = 0.86;
  const bd = 0.66;
  const bodyCenterY = 0.08;
  const topY = bodyCenterY - bh * 0.5;    // -0.35
  const bottomY = bodyCenterY + bh * 0.5; // +0.51

  // 1) Stepped cast-iron base plinth + brushed-brass bevel molding (2,800 pts) + 4 ball feet (400 pts)
  const plinthSteps = [
    { w: 0.90, d: 0.78, y0: bottomY, y1: bottomY + 0.06, n: 1400, brassRim: true },
    { w: 0.98, d: 0.86, y0: bottomY + 0.06, y1: bottomY + 0.115, n: 1400, brassRim: false },
  ];
  for (const st of plinthSteps) {
    for (let i = 0; i < st.n; i++) {
      const face = Math.floor(rand() * 5);
      const u = rand() - 0.5;
      const v = rand();
      let x = 0, y = 0, z = 0, nx = 0, ny = 0, nz = 0;
      if (face === 0) { x = st.w * 0.5; y = st.y0 + v * (st.y1 - st.y0); z = u * st.d; nx = 1; }
      else if (face === 1) { x = -st.w * 0.5; y = st.y0 + v * (st.y1 - st.y0); z = u * st.d; nx = -1; }
      else if (face === 2) { x = u * st.w; y = st.y0 + v * (st.y1 - st.y0); z = st.d * 0.5; nz = 1; }
      else if (face === 3) { x = u * st.w; y = st.y0 + v * (st.y1 - st.y0); z = -st.d * 0.5; nz = -1; }
      else { x = u * st.w; y = st.y0; z = (v - 0.5) * st.d; ny = -1; }
      const isBrass = st.brassRim && (v < 0.36 || Math.abs(u) > 0.45);
      push(
        ox + x, y, z, nx, ny, nz,
        isBrass ? 228 : 118,
        isBrass ? 186 : 126,
        isBrass ? 118 : 144,
        isBrass ? KIND_BRASS : KIND_BODY,
        1.15
      );
    }
  }

  const feet: [number, number][] = [
    [-0.41, -0.35],
    [0.41, -0.35],
    [-0.41, 0.35],
    [0.41, 0.35],
  ];
  for (const [fx, fz] of feet) {
    for (let i = 0; i < 100; i++) {
      const th = rand() * Math.PI * 2;
      const ph = Math.acos(2 * rand() - 1);
      const rad = 0.055;
      const nx = Math.sin(ph) * Math.cos(th);
      const ny = Math.cos(ph);
      const nz = Math.sin(ph) * Math.sin(th);
      push(ox + fx + nx * rad, bottomY + 0.145 + ny * rad * 0.85, fz + nz * rad, nx, ny, nz, 236, 192, 118, KIND_BRASS, 1.2);
    }
  }

  // 2) Main cast-iron housing with arched mica window cutouts & louvers (7,600 pts)
  for (let i = 0; i < 7600; i++) {
    const face = Math.floor(rand() * 6);
    const u = rand() - 0.5;
    const v = rand() - 0.5;
    let x = 0, y = 0, z = 0, nx = 0, ny = 0, nz = 0;
    if (face === 0) { x = bw * 0.5; y = v * bh; z = u * bd; nx = 1; }
    else if (face === 1) { x = -bw * 0.5; y = v * bh; z = u * bd; nx = -1; }
    else if (face === 2) { x = u * bw; y = bh * 0.5; z = v * bd; ny = 1; }
    else if (face === 3) { x = u * bw; y = -bh * 0.5; z = v * bd; ny = -1; }
    else if (face === 4) { x = u * bw; y = v * bh; z = bd * 0.5; nz = 1; }
    else { x = u * bw; y = v * bh; z = -bd * 0.5; nz = -1; }

    const isSide = face === 4 || face === 5;
    if (isSide) {
      const winX = u * bw;
      const winY = v * bh + 0.04;
      const inArch =
        Math.abs(winX) < 0.13 &&
        ((winY > -0.10 && winY < 0.10) || (winY <= -0.10 && winX * winX + (winY + 0.10) * (winY + 0.10) < 0.13 * 0.13));
      if (inArch) {
        push(ox + x, bodyCenterY + y, z, nx, ny, nz, 255, 208, 130, KIND_GLOW, 0.72);
        continue;
      }
      if (v > 0.25 && v < 0.42 && Math.abs(u) < 0.34 && Math.abs(((v * 34) % 1) - 0.5) < 0.19) {
        push(ox + x, bodyCenterY + y, z + nz * 0.012, nx, -0.35, nz, 198, 166, 120, KIND_BRASS, 1.05);
        continue;
      }
    }

    const edge = Math.abs(u) > 0.445 || Math.abs(v) > 0.445;
    push(
      ox + x, bodyCenterY + y, z, nx, ny, nz,
      edge ? 232 : 142,
      edge ? 192 : 152,
      edge ? 124 : 172,
      edge ? KIND_BRASS : KIND_BODY,
      edge ? 1.1 : 1.0
    );
  }

  // Dense brass corner pillars & cornice rails (900 pts)
  for (let cxIdx = -1; cxIdx <= 1; cxIdx += 2) {
    for (let czIdx = -1; czIdx <= 1; czIdx += 2) {
      const px = ox + cxIdx * (bw * 0.5 + 0.008);
      const pz = czIdx * (bd * 0.5 + 0.008);
      for (let i = 0; i < 125; i++) {
        const t = i / 124;
        const y = topY + t * bh;
        push(px, y, pz, cxIdx * 0.7, 0, czIdx * 0.7, 240, 198, 126, KIND_BRASS, 1.1);
      }
    }
  }
  for (let rail = 0; rail < 2; rail++) {
    const ry = rail === 0 ? topY + 0.012 : bottomY - 0.012;
    for (let i = 0; i < 200; i++) {
      const s = i % 4;
      const u = rand() - 0.5;
      let rx = 0, rz = 0, nx = 0, nz = 0;
      if (s === 0) { rx = bw * 0.5 + 0.012; rz = u * bd; nx = 1; }
      else if (s === 1) { rx = -(bw * 0.5 + 0.012); rz = u * bd; nx = -1; }
      else if (s === 2) { rx = u * bw; rz = bd * 0.5 + 0.012; nz = 1; }
      else { rx = u * bw; rz = -(bd * 0.5 + 0.012); nz = -1; }
      push(ox + rx, ry, rz, nx, rail === 0 ? -0.35 : 0.35, nz, 244, 202, 130, KIND_BRASS, 1.1);
    }
  }

  // Double-line arched brass door trim & latch knobs (700 pts)
  for (let side = -1; side <= 1; side += 2) {
    const zDoor = side * (bd * 0.5 + 0.015);
    for (let ring = 0; ring < 2; ring++) {
      const rad = ring === 0 ? 0.140 : 0.158;
      for (let i = 0; i < 155; i++) {
        const t = i / 154;
        let ax = 0, ay = 0;
        if (t < 0.30) {
          ax = -rad;
          ay = bodyCenterY + 0.08 - (t / 0.30) * 0.22;
        } else if (t < 0.70) {
          const a = Math.PI + ((t - 0.30) / 0.40) * Math.PI;
          ax = Math.cos(a) * rad;
          ay = bodyCenterY - 0.14 + Math.sin(a) * rad;
        } else {
          ax = rad;
          ay = bodyCenterY - 0.14 + ((t - 0.70) / 0.30) * 0.22;
        }
        push(ox + ax, ay, zDoor, 0, 0, side, 244, 202, 130, KIND_BRASS, 1.05);
      }
    }
    // Small brass door latch knob
    for (let i = 0; i < 40; i++) {
      const th = rand() * Math.PI * 2;
      const ph = Math.acos(2 * rand() - 1);
      const r = 0.022;
      push(
        ox + 0.185 + Math.sin(ph) * Math.cos(th) * r,
        bodyCenterY + 0.02 + Math.cos(ph) * r,
        zDoor + side * 0.012 + Math.sin(ph) * Math.sin(th) * r,
        0, 0, side, 250, 214, 142, KIND_BRASS, 1.0
      );
    }
  }

  // Internal glowing amber flame core (600 pts)
  for (let i = 0; i < 600; i++) {
    const ang = rand() * Math.PI * 2;
    const t = rand();
    const r = (1 - t * 0.65) * 0.105 * Math.sqrt(rand());
    push(
      ox + Math.cos(ang) * r,
      bodyCenterY + 0.04 - t * 0.22,
      Math.sin(ang) * r,
      Math.cos(ang), -0.2, Math.sin(ang),
      255, Math.round(234 - t * 44), Math.round(170 - t * 68),
      KIND_GLOW,
      0.55
    );
  }

  // 3) Sculpted chimney stack: fluted collar (900) + ribbed flue (1,900) + domed hood (1,500) + finial (300)
  for (let i = 0; i < 900; i++) {
    const ang = rand() * Math.PI * 2;
    const t = rand();
    const flute = Math.sin(ang * 10) * 0.015;
    const r = 0.265 - t * 0.045 + flute;
    const y = topY - t * 0.10;
    push(ox + Math.cos(ang) * r, y, Math.sin(ang) * r, Math.cos(ang), -0.2, Math.sin(ang), 236, 192, 120, KIND_BRASS, 1.05);
  }
  for (let i = 0; i < 1900; i++) {
    const ang = rand() * Math.PI * 2;
    const t = rand();
    const rib = Math.abs(t - 0.55) < 0.045 ? 0.026 : 0;
    const r = 0.215 - t * 0.048 + rib;
    const y = topY - 0.10 - t * 0.29;
    const isBand = rib > 0 || t > 0.87;
    push(
      ox + Math.cos(ang) * r, y, Math.sin(ang) * r,
      Math.cos(ang), -0.1, Math.sin(ang),
      isBand ? 240 : 164, isBand ? 198 : 170, isBand ? 128 : 186,
      isBand ? KIND_BRASS : KIND_BODY,
      0.95
    );
  }
  for (let i = 0; i < 1500; i++) {
    const ang = rand() * Math.PI * 2;
    const t = rand();
    const r = t < 0.55
      ? 0.175 + Math.sin((t / 0.55) * Math.PI * 0.5) * 0.145
      : 0.32 * Math.cos(((t - 0.55) / 0.45) * Math.PI * 0.46);
    const y = topY - 0.37 - (t < 0.55 ? t * 0.05 : 0.028 + (t - 0.55) * 0.24);
    const isRim = t > 0.44 && t < 0.63;
    push(
      ox + Math.cos(ang) * r, y, Math.sin(ang) * r,
      Math.cos(ang) * 0.7, t > 0.55 ? -0.7 : 0.3, Math.sin(ang) * 0.7,
      isRim ? 246 : 210, isRim ? 202 : 182, isRim ? 128 : 138,
      KIND_BRASS,
      0.9
    );
  }
  for (let i = 0; i < 300; i++) {
    const th = rand() * Math.PI * 2;
    const ph = Math.acos(2 * rand() - 1);
    const rad = 0.048;
    const nx = Math.sin(ph) * Math.cos(th);
    const ny = Math.cos(ph);
    const nz = Math.sin(ph) * Math.sin(th);
    push(ox + nx * rad, topY - 0.525 + ny * rad, nz * rad, nx, ny, nz, 252, 214, 146, KIND_BRASS, 0.85);
  }

  // 4) Rear curved C-scroll brass handle (750 pts)
  for (let i = 0; i < 750; i++) {
    const t = i / 749;
    const a = (t - 0.5) * Math.PI * 1.15;
    const tubeAng = rand() * Math.PI * 2;
    const tubeR = 0.022;
    const rMain = 0.19;
    const cxH = ox - bw * 0.5 - rMain * Math.cos(a);
    const cyH = bodyCenterY - 0.02 + 0.30 * Math.sin(a);
    const nx = -Math.cos(a) * Math.cos(tubeAng);
    const ny = Math.sin(a) * Math.cos(tubeAng);
    const nz = Math.sin(tubeAng);
    push(cxH + nx * tubeR, cyH + ny * tubeR, nz * tubeR, nx, ny, nz, 236, 192, 122, KIND_BRASS, 0.95);
  }

  // 5) Brass slide carrier (Bildbühne) with illuminated slide center (1,450 pts)
  const carrierX = ox + bw * 0.5 + 0.085;
  for (let i = 0; i < 1450; i++) {
    const u = rand() - 0.5;
    const v = rand() - 0.5;
    const frameEdge = Math.abs(u) > 0.31 || Math.abs(v) > 0.35;
    const x = carrierX + (rand() - 0.5) * 0.056;
    const y = bodyCenterY - 0.02 + v * 0.52;
    const z = u * 0.54;
    push(
      x, y, z,
      frameEdge ? 0.35 : 0.95, v > 0.35 ? -0.7 : 0.0, u > 0 ? 0.55 : -0.55,
      frameEdge ? 240 : 254,
      frameEdge ? 198 : 232,
      frameEdge ? 124 : 186,
      frameEdge ? KIND_BRASS : KIND_GLOW,
      frameEdge ? 1.0 : 0.8
    );
  }

  // 6) 3-stage telescoping brass projection lens barrel (3,400) + knob (400) + objective disc (1,200)
  const barrelStart = ox + bw * 0.5 + 0.11;
  const barrelLen = 0.56;
  for (let i = 0; i < 3400; i++) {
    const ang = rand() * Math.PI * 2;
    const t = rand();
    let r = 0.28;
    let isKnurl = false;
    if (t < 0.34) {
      r = 0.295;
      isKnurl = t > 0.255;
    } else if (t < 0.72) {
      r = 0.228;
      isKnurl = t > 0.495 && t < 0.575;
    } else {
      r = 0.242 + (t - 0.72) * 0.145;
      isKnurl = t > 0.86;
    }
    if (isKnurl) {
      r += Math.sin(ang * 26) * 0.012;
    }
    const x = barrelStart + t * barrelLen;
    push(
      x, bodyCenterY - 0.02 + Math.cos(ang) * r, Math.sin(ang) * r,
      isKnurl ? 0.28 : 0.18, Math.cos(ang), Math.sin(ang),
      t > 0.84 ? 252 : isKnurl ? 246 : 230,
      t > 0.84 ? 218 : isKnurl ? 206 : 186,
      t > 0.84 ? 150 : isKnurl ? 136 : 112,
      KIND_BRASS,
      0.95
    );
  }

  const knobX = barrelStart + 0.29;
  for (let i = 0; i < 400; i++) {
    const ang = rand() * Math.PI * 2;
    const t = rand();
    const r = t < 0.55 ? 0.024 : 0.068 + Math.sin(ang * 16) * 0.004;
    push(
      knobX + Math.cos(ang) * r,
      bodyCenterY - 0.02 + Math.sin(ang) * r,
      0.225 + t * 0.12,
      Math.cos(ang) * 0.6, Math.sin(ang) * 0.6, 0.8,
      246, 206, 136, KIND_BRASS, 0.9
    );
  }

  const lensX = barrelStart + barrelLen + 0.01;
  for (let i = 0; i < 1200; i++) {
    const ang = rand() * Math.PI * 2;
    const rr = Math.sqrt(rand());
    const r = rr * 0.215;
    const bulge = (1 - rr * rr) * 0.05;
    push(
      lensX + bulge,
      bodyCenterY - 0.02 + Math.cos(ang) * r,
      Math.sin(ang) * r,
      0.9, Math.cos(ang) * rr * 0.4, Math.sin(ang) * rr * 0.4,
      255, Math.round(246 - rr * 14), Math.round(218 - rr * 28),
      KIND_GLOW,
      0.7
    );
  }

  // 7) Lush volumetric 6-band Prism Rainbow Light Fan (6,200 pts)
  for (let i = 0; i < 6200; i++) {
    const bandIdx = i % PRISM_BANDS.length;
    const bandCenter = (bandIdx - 2.5) / 2.65;
    const u = rand();
    const dist = 0.04 + Math.pow(u, 0.78) * 1.54;
    const tightBand = rand() < 0.78 ? 0.028 + dist * 0.036 : 0.055 + dist * 0.085;
    const spreadY = bandCenter * (0.085 + dist * 0.52) + (rand() - 0.5) * tightBand;
    const spreadZ = (rand() - 0.5) * (0.045 + dist * 0.30);
    const [br, bg, bb] = PRISM_BANDS[bandIdx];
    const fade = Math.max(0.80, 1.02 - dist * 0.12);
    push(
      lensX + 0.03 + dist,
      bodyCenterY - 0.02 + spreadY,
      spreadZ,
      0.55, 0.15, -0.8,
      Math.min(255, Math.round(br * fade + 16)),
      Math.min(255, Math.round(bg * fade + 16)),
      Math.min(255, Math.round(bb * fade + 16)),
      KIND_PRISM,
      0.52 + rand() * 0.48
    );
  }

  return packGeometry(pts);
}

function buildRolleiflexPoints(): PackedGeometry {
  const pts: Point3D[] = [];
  const rand = makeRng(6001);
  const push = (
    x: number,
    y: number,
    z: number,
    nx: number,
    ny: number,
    nz: number,
    r: number,
    g: number,
    b: number,
    kind: number,
    mass = 1.0
  ) => {
    pts.push({ x, y, z, nx, ny, nz, r, g, b, kind, mass });
  };

  const bw = 0.76;
  const bh = 1.04;
  const bd = 0.70;
  for (let i = 0; i < 8600; i++) {
    const face = Math.floor(rand() * 6);
    const u = rand() - 0.5;
    const v = rand() - 0.5;
    let x = 0, y = 0, z = 0, nx = 0, ny = 0, nz = 0;
    if (face === 0) { x = bw * 0.5; y = v * bh; z = u * bd; nx = 1; }
    else if (face === 1) { x = -bw * 0.5; y = v * bh; z = u * bd; nx = -1; }
    else if (face === 2) { x = u * bw; y = bh * 0.5; z = v * bd; ny = 1; }
    else if (face === 3) { x = u * bw; y = -bh * 0.5; z = v * bd; ny = -1; }
    else if (face === 4) { x = u * bw; y = v * bh; z = bd * 0.5; nz = 1; }
    else { x = u * bw; y = v * bh; z = -bd * 0.5; nz = -1; }
    const chrome = Math.abs(u) > 0.44 || Math.abs(v) > 0.45;
    push(
      x, y + 0.14, z, nx, ny, nz,
      chrome ? 226 : 122, chrome ? 232 : 128, chrome ? 244 : 146,
      chrome ? KIND_BRASS : KIND_BODY, chrome ? 1.1 : 1.0
    );
  }

  const hw = 0.68, hh = 0.36, hd = 0.60;
  for (let i = 0; i < 2600; i++) {
    const face = Math.floor(rand() * 4);
    const u = rand() - 0.5;
    const v = rand() - 0.5;
    let x = 0, z = 0, nx = 0, nz = 0;
    if (face === 0) { x = hw * 0.5; z = u * hd; nx = 1; }
    else if (face === 1) { x = -hw * 0.5; z = u * hd; nx = -1; }
    else if (face === 2) { x = u * hw; z = hd * 0.5; nz = 1; }
    else { x = u * hw; z = -hd * 0.5; nz = -1; }
    push(x, -0.38 - (v + 0.5) * hh, z, nx, -0.2, nz, 212, 220, 236, KIND_BRASS, 1.0);
  }

  const lensCenters = [-0.08, 0.36];
  for (let li = 0; li < lensCenters.length; li++) {
    const ly = lensCenters[li];
    const rad = li === 0 ? 0.195 : 0.215;
    for (let i = 0; i < 1600; i++) {
      const ang = rand() * Math.PI * 2;
      const t = rand();
      push(
        Math.cos(ang) * rad, ly + Math.sin(ang) * rad, bd * 0.5 + t * 0.26,
        Math.cos(ang), Math.sin(ang), 0.25,
        t > 0.72 ? 244 : 190, t > 0.72 ? 248 : 198, t > 0.72 ? 252 : 212,
        KIND_LENS, 0.95
      );
    }
    for (let i = 0; i < 700; i++) {
      const ang = rand() * Math.PI * 2;
      const r = Math.sqrt(rand()) * (rad * 0.80);
      const band = PRISM_BANDS[(i + li * 2) % PRISM_BANDS.length];
      push(
        Math.cos(ang) * r, ly + Math.sin(ang) * r, bd * 0.5 + 0.27,
        0, 0, 1,
        Math.round(band[0] * 0.55 + 115),
        Math.round(band[1] * 0.55 + 115),
        Math.round(band[2] * 0.55 + 115),
        KIND_GLOW, 0.75
      );
    }
  }

  for (let i = 0; i < 700; i++) {
    const ang = rand() * Math.PI * 2;
    const t = rand();
    push(bw * 0.5 + t * 0.16, 0.16 + Math.cos(ang) * 0.19, Math.sin(ang) * 0.19, 0.5, Math.cos(ang), Math.sin(ang), 234, 200, 148, KIND_BRASS, 1.0);
  }

  for (let i = 0; i < 3500; i++) {
    const bIdx = i % PRISM_BANDS.length;
    const bOff = (bIdx - 2.5) / 2.8;
    const dist = 0.08 + Math.pow(rand(), 0.82) * 1.12;
    const [br, bg, bb] = PRISM_BANDS[bIdx];
    push(
      dist * 0.55 + bOff * 0.22 + (rand() - 0.5) * 0.045,
      0.36 + bOff * (0.12 + dist * 0.34),
      bd * 0.5 + 0.28 + dist * 0.74,
      0.4, 0.2, -0.8,
      br, bg, bb, KIND_PRISM, 0.52 + rand() * 0.48
    );
  }

  return packGeometry(pts);
}

const LATERNA_GEOM = buildLaternaPoints();
const ROLLEI_GEOM = buildRolleiflexPoints();

interface LaternaHero3DProps {
  hovered: boolean;
  t: Translator;
}

export function LaternaHero3D({ hovered, t }: LaternaHero3DProps) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const [model, setModel] = useState<HeroModel>("laterna");
  const [mode, setMode] = useState<HeroMode>("dither");
  const cursorRef = useRef({
    x: 0,
    y: 0,
    vx: 0,
    vy: 0,
    active: false,
    lastTime: 0,
  });
  const hoveredRef = useRef(hovered);
  hoveredRef.current = hovered;

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    const geom = model === "laterna" ? LATERNA_GEOM : ROLLEI_GEOM;
    const n = geom.count;
    const { px, py, pz, nx, ny, nz, colR, colG, colB, kind, mass } = geom;

    const dispX = new Float32Array(n);
    const dispY = new Float32Array(n);
    const velX = new Float32Array(n);
    const velY = new Float32Array(n);
    const projX = new Float32Array(n);
    const projY = new Float32Array(n);
    const projZ = new Float32Array(n);
    const projLum = new Float32Array(n);
    const bucketHead = new Int32Array(DEPTH_BUCKETS);
    const nextIdx = new Int32Array(n);

    // Pre-computed CSS RGB strings for ASCII fallback
    const baseRgb = new Array<string>(n);
    for (let i = 0; i < n; i++) {
      baseRgb[i] = `rgb(${colR[i]},${colG[i]},${colB[i]})`;
    }

    // Reusable offscreen ImageData buffer for fast direct pixel rasterization
    const offCanvas = document.createElement("canvas");
    const offCtx = offCanvas.getContext("2d");
    let imgData: ImageData | null = null;
    let buf8: Uint8ClampedArray | null = null;
    let buf32: Uint32Array | null = null;
    let bufW = 0;
    let bufH = 0;

    let rafId = 0;
    let angle = -0.45;
    let last = performance.now();

    const draw = (now: number) => {
      const dt = Math.min(0.033, Math.max(0.001, (now - last) / 1000));
      last = now;
      // Autonomous continuous rotation — completely independent of mouse movement
      angle += dt * 0.40;

      const rect = canvas.getBoundingClientRect();
      const dpr = Math.min(window.devicePixelRatio || 1, 2);
      const cw = Math.max(240, Math.round(rect.width));
      const ch = Math.max(180, Math.round(rect.height));
      if (canvas.width !== Math.round(cw * dpr) || canvas.height !== Math.round(ch * dpr)) {
        canvas.width = Math.round(cw * dpr);
        canvas.height = Math.round(ch * dpr);
      }
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      ctx.clearRect(0, 0, cw, ch);

      const renderScale = Math.min(window.devicePixelRatio || 1, 1.5);
      const rw = Math.max(240, Math.round(cw * renderScale));
      const rh = Math.max(180, Math.round(ch * renderScale));
      if (offCtx && (bufW !== rw || bufH !== rh || !imgData)) {
        bufW = rw;
        bufH = rh;
        offCanvas.width = rw;
        offCanvas.height = rh;
        imgData = offCtx.createImageData(rw, rh);
        buf8 = imgData.data;
        buf32 = new Uint32Array(buf8.buffer);
      }

      const rotY = angle;
      const rotX = -0.14 + Math.sin(angle * 0.55) * 0.06;
      const cosY = Math.cos(rotY);
      const sinY = Math.sin(rotY);
      const cosX = Math.cos(rotX);
      const sinX = Math.sin(rotX);

      const fov = Math.min(cw * 0.92, ch * 1.08);
      const camZ = 3.0;
      const cx = cw * 0.5;
      const cy = ch * 0.42;
      const boost = hoveredRef.current ? 1.12 : 1.0;

      // Subtle ambient prism bloom behind the lantern
      const radGrad = ctx.createRadialGradient(
        cx,
        cy,
        Math.min(cw, ch) * 0.03,
        cx,
        cy,
        Math.min(cw, ch) * 0.52
      );
      radGrad.addColorStop(0, "rgba(245, 168, 92, 0.12)");
      radGrad.addColorStop(0.5, "rgba(86, 106, 224, 0.055)");
      radGrad.addColorStop(1, "rgba(0, 0, 0, 0)");
      ctx.fillStyle = radGrad;
      ctx.fillRect(0, 0, cw, ch);

      // Decay cursor velocity smoothly so sweeping gives an organic gravitational wake
      const cur = cursorRef.current;
      const velDecay = Math.exp(-8.5 * dt);
      cur.vx *= velDecay;
      cur.vy *= velDecay;
      const mx = cur.x;
      const my = cur.y;
      const mActive = cur.active;
      const mvx = cur.vx;
      const mvy = cur.vy;
      const influenceR = Math.max(135, Math.min(cw, ch) * 0.25);
      const influenceR2 = influenceR * influenceR;
      const damp = Math.exp(-4.2 * dt);
      const maxDisp = 230;
      const maxDisp2 = maxDisp * maxDisp;

      bucketHead.fill(-1);
      const zMin = -1.6;
      const zMax = 1.6;
      const zSpanInv = (DEPTH_BUCKETS - 1) / (zMax - zMin);

      for (let i = 0; i < n; i++) {
        const x0 = px[i];
        const y0 = py[i];
        const z0 = pz[i];

        const x1 = x0 * cosY + z0 * sinY;
        const z1 = -x0 * sinY + z0 * cosY;
        const y2 = y0 * cosX - z1 * sinX;
        const z2 = y0 * sinX + z1 * cosX;

        const nx1 = nx[i] * cosY + nz[i] * sinY;
        const nz1 = -nx[i] * sinY + nz[i] * cosY;
        const ny2 = ny[i] * cosX - nz1 * sinX;
        const nz2 = ny[i] * sinX + nz1 * cosX;

        const k = kind[i];
        const depth = camZ + z2;
        const persp = fov / Math.max(0.65, depth);
        const tx = cx + x1 * persp;
        const ty = cy + y2 * persp;

        const m = mass[i];
        let dx = dispX[i];
        let dy = dispY[i];
        let vx = velX[i];
        let vy = velY[i];

        const springK = k === KIND_PRISM ? 15.0 : 24.0;
        let ax = -springK * dx;
        let ay = -springK * dy;

        if (mActive) {
          const rx = tx + dx - mx;
          const ry = ty + dy - my;
          const d2 = rx * rx + ry * ry;
          if (d2 < influenceR2) {
            const dist = Math.sqrt(d2) + 0.001;
            const normD = dist / influenceR;
            const falloff = (1 - normD) * (1 - normD);
            const ux = rx / dist;
            const uy = ry / dist;
            const invMass = 1 / m;

            // Plummer-softened gravity pull + orbital slingshot swirl + core lensing deflection
            const softPull = (3200 * dist) / (d2 + 1100);
            const swirl = 1150 * falloff * (k === KIND_PRISM ? 1.25 : 0.9);
            const pullStrength = softPull * falloff;
            const coreDeflect = dist < 54 ? ((54 - dist) / 54) * 2600 : 0;

            ax += (-ux * pullStrength - uy * swirl + ux * coreDeflect) * invMass;
            ay += (-uy * pullStrength + ux * swirl + uy * coreDeflect) * invMass;

            ax += mvx * 2.1 * falloff * invMass;
            ay += mvy * 2.1 * falloff * invMass;
          }
        }

        vx = (vx + ax * dt) * damp;
        vy = (vy + ay * dt) * damp;
        dx += vx * dt;
        dy += vy * dt;

        const disp2 = dx * dx + dy * dy;
        if (disp2 > maxDisp2) {
          const s = maxDisp / Math.sqrt(disp2);
          dx *= s;
          dy *= s;
          vx *= 0.6;
          vy *= 0.6;
        }

        dispX[i] = dx;
        dispY[i] = dy;
        velX[i] = vx;
        velY[i] = vy;

        // Back-face cull opaque lantern shells (camera looks along +Z; front-facing normals have nz2 < 0)
        if ((k === KIND_BODY || k === KIND_BRASS || k === KIND_LENS) && nz2 > 0.14) {
          continue;
        }

        projX[i] = tx + dx;
        projY[i] = ty + dy;
        projZ[i] = z2;

        // Key light aligned with front-facing -Z normals so front faces are richly lit
        const ndl = Math.max(0, nx1 * 0.45 + ny2 * -0.45 - nz2 * 0.76);
        const lum =
          k === KIND_GLOW || k === KIND_PRISM
            ? Math.min(1, (0.76 + ndl * 0.24) * boost)
            : Math.min(1, (0.30 + ndl * 0.70) * boost);
        projLum[i] = lum;

        let b = Math.floor((zMax - z2) * zSpanInv);
        if (b < 0) b = 0;
        else if (b >= DEPTH_BUCKETS) b = DEPTH_BUCKETS - 1;
        nextIdx[i] = bucketHead[b];
        bucketHead[b] = i;
      }

      if (mode === "ascii") {
        ctx.textAlign = "center";
        ctx.textBaseline = "middle";
        const step = 5;
        for (let b = 0; b < DEPTH_BUCKETS; b++) {
          for (let i = bucketHead[b]; i !== -1; i = nextIdx[i]) {
            if (i % step !== 0) continue;
            const k = kind[i];
            const z2 = projZ[i];
            const lum = projLum[i];
            const spd = Math.hypot(velX[i], velY[i]);
            const depthAlpha = Math.min(1, Math.max(0.24, 0.82 - z2 * 0.24));
            const charIdx = Math.min(
              ASCII_RAMP.length - 1,
              Math.max(1, Math.floor(lum * (ASCII_RAMP.length - 1)))
            );
            const chGlyph = k === KIND_PRISM ? "*" : ASCII_RAMP[charIdx];
            const size = Math.max(6.5, Math.min(9.5, 8.1 - z2 * 0.95));
            ctx.font = `600 ${size.toFixed(1)}px "Cascadia Mono", "Consolas", ui-monospace, monospace`;
            ctx.globalAlpha = Math.min(1, depthAlpha * (0.48 + 0.52 * lum) + Math.min(0.25, spd / 650));
            ctx.fillStyle = baseRgb[i];
            ctx.fillText(chGlyph, projX[i], projY[i]);
          }
        }
        ctx.globalAlpha = 1;
      } else if (offCtx && imgData && buf8 && buf32) {
        buf32.fill(0);
        const wMax = bufW - 1;
        const hMax = bufH - 1;

        for (let b = 0; b < DEPTH_BUCKETS; b++) {
          for (let i = bucketHead[b]; i !== -1; i = nextIdx[i]) {
            const k = kind[i];
            const ix = Math.round(projX[i] * renderScale);
            const iy = Math.round(projY[i] * renderScale);
            if (ix < 0 || ix > wMax || iy < 0 || iy > hMax) continue;

            const lum = projLum[i];
            const bVal = BAYER4[iy & 3][ix & 3] * 0.0625;
            if (k === KIND_BODY && lum < bVal * 0.62) continue;
            if (k === KIND_BRASS && lum < bVal * 0.22) continue;
            if (k === KIND_PRISM && 0.72 < bVal * 0.45) continue;

            const spd2 = velX[i] * velX[i] + velY[i] * velY[i];
            const speedBoost = spd2 > 1600 ? Math.min(1, Math.sqrt(spd2) / 420) : 0;

            const isLuminous = k === KIND_PRISM || k === KIND_GLOW;
            const alphaF = isLuminous
              ? Math.min(0.98, (k === KIND_GLOW ? 0.88 : 0.76) + speedBoost * 0.20)
              : Math.min(0.98, 0.52 + lum * 0.46 + speedBoost * 0.18);

            // Shade body/brass slightly by key light for sculpted depth
            const shade = isLuminous ? 1.0 : 0.58 + lum * 0.52;
            const sr = Math.min(255, Math.round(colR[i] * shade + speedBoost * 24));
            const sg = Math.min(255, Math.round(colG[i] * shade + speedBoost * 24));
            const sb = Math.min(255, Math.round(colB[i] * shade + speedBoost * 24));
            const invA = 1 - alphaF;
            const a255 = Math.round(alphaF * 255);

            // Crisp 1x1 for fine body/dust, 2x2 for front-lit brass highlights, glow, intense prism & perturbed motes
            const isDouble =
              k === KIND_GLOW ||
              speedBoost > 0.25 ||
              (k === KIND_BRASS && lum > 0.62) ||
              (k === KIND_PRISM && (i & 3) === 0);

            const drawPx = (pxi: number, pyi: number) => {
              if (pxi < 0 || pxi > wMax || pyi < 0 || pyi > hMax) return;
              const o = (pyi * bufW + pxi) << 2;
              const da = buf8![o + 3];
              if (da === 0) {
                buf8![o] = sr;
                buf8![o + 1] = sg;
                buf8![o + 2] = sb;
                buf8![o + 3] = a255;
              } else if (isLuminous) {
                // Luminous additive-tinted blend on unpremultiplied ImageData
                buf8![o] = Math.min(255, buf8![o] + Math.round(sr * alphaF * 0.52));
                buf8![o + 1] = Math.min(255, buf8![o + 1] + Math.round(sg * alphaF * 0.52));
                buf8![o + 2] = Math.min(255, buf8![o + 2] + Math.round(sb * alphaF * 0.52));
                buf8![o + 3] = Math.min(255, da + Math.round((255 - da) * alphaF * 0.85));
              } else {
                buf8![o] = Math.round(buf8![o] * invA + sr * alphaF);
                buf8![o + 1] = Math.round(buf8![o + 1] * invA + sg * alphaF);
                buf8![o + 2] = Math.round(buf8![o + 2] * invA + sb * alphaF);
                buf8![o + 3] = Math.min(255, da + Math.round((255 - da) * alphaF));
              }
            };

            drawPx(ix, iy);
            if (isDouble) {
              drawPx(ix + 1, iy);
              drawPx(ix, iy + 1);
              drawPx(ix + 1, iy + 1);
            }
          }
        }

        offCtx.putImageData(imgData, 0, 0);
        ctx.imageSmoothingEnabled = false;
        ctx.drawImage(offCanvas, 0, 0, cw, ch);
      }

      rafId = requestAnimationFrame(draw);
    };

    rafId = requestAnimationFrame(draw);
    return () => cancelAnimationFrame(rafId);
  }, [model, mode]);

  return (
    <div
      style={{ position: "absolute", inset: 0, width: "100%", height: "100%" }}
      onMouseMove={(e) => {
        const r = e.currentTarget.getBoundingClientRect();
        const nx = e.clientX - r.left;
        const ny = e.clientY - r.top;
        const now = performance.now();
        const cur = cursorRef.current;
        if (cur.active && cur.lastTime > 0) {
          const dtm = Math.max(0.008, (now - cur.lastTime) / 1000);
          const ivx = Math.max(-1400, Math.min(1400, (nx - cur.x) / dtm));
          const ivy = Math.max(-1400, Math.min(1400, (ny - cur.y) / dtm));
          cur.vx = cur.vx * 0.45 + ivx * 0.55;
          cur.vy = cur.vy * 0.45 + ivy * 0.55;
        }
        cur.x = nx;
        cur.y = ny;
        cur.active = true;
        cur.lastTime = now;
      }}
      onMouseLeave={() => {
        cursorRef.current.active = false;
        cursorRef.current.lastTime = 0;
      }}
    >
      <canvas ref={canvasRef} style={{ position: "absolute", inset: 0, width: "100%", height: "100%", display: "block" }} />

      <div className="hero-corner-controls" onClick={(e) => e.stopPropagation()}>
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
