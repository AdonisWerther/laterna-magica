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
  [236, 38, 86],   // Crimson
  [244, 96, 70],   // Coral
  [248, 148, 56],  // Orange
  [248, 222, 102], // Yellow
  [234, 168, 198], // Rose
  [72, 102, 232],  // Cobalt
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

  // 1) Stepped cast-iron base plinth + brushed-brass bevel molding
  const plinthSteps = [
    { w: 0.90, d: 0.78, y0: bottomY, y1: bottomY + 0.06, n: 340, brassRim: true },
    { w: 0.98, d: 0.86, y0: bottomY + 0.06, y1: bottomY + 0.115, n: 380, brassRim: false },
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
      const isBrass = st.brassRim && (v < 0.35 || Math.abs(u) > 0.45);
      push(
        ox + x, y, z, nx, ny, nz,
        isBrass ? 222 : 112,
        isBrass ? 182 : 120,
        isBrass ? 116 : 138,
        isBrass ? KIND_BRASS : KIND_BODY,
        1.15
      );
    }
  }

  // 4 turned brass ball feet
  const feet: [number, number][] = [
    [-0.41, -0.35],
    [0.41, -0.35],
    [-0.41, 0.35],
    [0.41, 0.35],
  ];
  for (const [fx, fz] of feet) {
    for (let i = 0; i < 42; i++) {
      const th = rand() * Math.PI * 2;
      const ph = Math.acos(2 * rand() - 1);
      const rad = 0.055;
      const nx = Math.sin(ph) * Math.cos(th);
      const ny = Math.cos(ph);
      const nz = Math.sin(ph) * Math.sin(th);
      push(ox + fx + nx * rad, bottomY + 0.145 + ny * rad * 0.85, fz + nz * rad, nx, ny, nz, 232, 188, 114, KIND_BRASS, 1.2);
    }
  }

  // 2) Main lantern iron housing with cornice rails, corner pillars & louvers
  for (let i = 0; i < 1520; i++) {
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

    // Leave arched mica window cutout on ±Z sides for glowing internal flame
    const isSide = face === 4 || face === 5;
    if (isSide) {
      const winX = u * bw;
      const winY = v * bh + 0.04;
      const inArch =
        Math.abs(winX) < 0.13 &&
        ((winY > -0.10 && winY < 0.10) || (winY <= -0.10 && winX * winX + (winY + 0.10) * (winY + 0.10) < 0.13 * 0.13));
      if (inArch) {
        // Glowing warm mica window
        push(ox + x, bodyCenterY + y, z, nx, ny, nz, 255, 206, 128, KIND_GLOW, 0.72);
        continue;
      }
      // Subtle lower horizontal ventilation louver bands
      if (v > 0.25 && v < 0.42 && Math.abs(u) < 0.34 && Math.abs(((v * 34) % 1) - 0.5) < 0.18) {
        push(ox + x, bodyCenterY + y, z + nz * 0.012, nx, -0.35, nz, 188, 160, 118, KIND_BRASS, 1.05);
        continue;
      }
    }

    const edge = Math.abs(u) > 0.445 || Math.abs(v) > 0.445;
    push(
      ox + x, bodyCenterY + y, z, nx, ny, nz,
      edge ? 228 : 138,
      edge ? 188 : 148,
      edge ? 122 : 168,
      edge ? KIND_BRASS : KIND_BODY,
      edge ? 1.1 : 1.0
    );
  }

  // Dense brass corner pillars & top/bottom cornice beads
  for (let cxIdx = -1; cxIdx <= 1; cxIdx += 2) {
    for (let czIdx = -1; czIdx <= 1; czIdx += 2) {
      const px = ox + cxIdx * (bw * 0.5 + 0.008);
      const pz = czIdx * (bd * 0.5 + 0.008);
      for (let i = 0; i < 48; i++) {
        const t = i / 47;
        const y = topY + t * bh;
        push(px, y, pz, cxIdx * 0.7, 0, czIdx * 0.7, 236, 194, 122, KIND_BRASS, 1.1);
      }
    }
  }
  for (let side = -1; side <= 1; side += 2) {
    const zDoor = side * (bd * 0.5 + 0.014);
    // Arched brass door trim
    for (let i = 0; i < 72; i++) {
      const t = i / 71;
      let ax = 0, ay = 0;
      if (t < 0.30) {
        ax = -0.145;
        ay = bodyCenterY + 0.08 - (t / 0.30) * 0.22;
      } else if (t < 0.70) {
        const a = Math.PI + ((t - 0.30) / 0.40) * Math.PI;
        ax = Math.cos(a) * 0.145;
        ay = bodyCenterY - 0.14 + Math.sin(a) * 0.145;
      } else {
        ax = 0.145;
        ay = bodyCenterY - 0.14 + ((t - 0.70) / 0.30) * 0.22;
      }
      push(ox + ax, ay, zDoor, 0, 0, side, 240, 198, 126, KIND_BRASS, 1.05);
    }
  }

  // Internal glowing amber flame core visible from side windows
  for (let i = 0; i < 150; i++) {
    const ang = rand() * Math.PI * 2;
    const t = rand();
    const r = (1 - t * 0.65) * 0.10 * Math.sqrt(rand());
    push(
      ox + Math.cos(ang) * r,
      bodyCenterY + 0.03 - t * 0.20,
      Math.sin(ang) * r,
      Math.cos(ang), -0.2, Math.sin(ang),
      255, Math.round(232 - t * 44), Math.round(166 - t * 65),
      KIND_GLOW,
      0.55
    );
  }

  // 3) Sculpted chimney stack: fluted collar, tapered flue, vent slots, domed hood & brass finial
  for (let i = 0; i < 180; i++) {
    const ang = rand() * Math.PI * 2;
    const t = rand();
    const flute = Math.sin(ang * 10) * 0.014;
    const r = 0.265 - t * 0.045 + flute;
    const y = topY - t * 0.10;
    push(ox + Math.cos(ang) * r, y, Math.sin(ang) * r, Math.cos(ang), -0.2, Math.sin(ang), 232, 188, 118, KIND_BRASS, 1.05);
  }
  for (let i = 0; i < 420; i++) {
    const ang = rand() * Math.PI * 2;
    const t = rand();
    const rib = Math.abs(t - 0.55) < 0.04 ? 0.025 : 0;
    const r = 0.215 - t * 0.048 + rib;
    const y = topY - 0.10 - t * 0.29;
    const isBand = rib > 0 || t > 0.88;
    push(
      ox + Math.cos(ang) * r, y, Math.sin(ang) * r,
      Math.cos(ang), -0.1, Math.sin(ang),
      isBand ? 236 : 162, isBand ? 194 : 168, isBand ? 124 : 184,
      isBand ? KIND_BRASS : KIND_BODY,
      0.95
    );
  }
  // Flared domed heat-baffle hood
  for (let i = 0; i < 290; i++) {
    const ang = rand() * Math.PI * 2;
    const t = rand();
    const r = t < 0.55
      ? 0.175 + Math.sin((t / 0.55) * Math.PI * 0.5) * 0.145
      : 0.32 * Math.cos(((t - 0.55) / 0.45) * Math.PI * 0.46);
    const y = topY - 0.37 - (t < 0.55 ? t * 0.05 : 0.028 + (t - 0.55) * 0.24);
    const isRim = t > 0.45 && t < 0.62;
    push(
      ox + Math.cos(ang) * r, y, Math.sin(ang) * r,
      Math.cos(ang) * 0.7, t > 0.55 ? -0.7 : 0.3, Math.sin(ang) * 0.7,
      isRim ? 242 : 206, isRim ? 198 : 178, isRim ? 124 : 134,
      KIND_BRASS,
      0.9
    );
  }
  // Top brass finial ball
  for (let i = 0; i < 55; i++) {
    const th = rand() * Math.PI * 2;
    const ph = Math.acos(2 * rand() - 1);
    const rad = 0.048;
    const nx = Math.sin(ph) * Math.cos(th);
    const ny = Math.cos(ph);
    const nz = Math.sin(ph) * Math.sin(th);
    push(ox + nx * rad, topY - 0.525 + ny * rad, nz * rad, nx, ny, nz, 250, 212, 142, KIND_BRASS, 0.85);
  }

  // 4) Rear curved C-scroll brass handle
  for (let i = 0; i < 165; i++) {
    const t = i / 164;
    const a = (t - 0.5) * Math.PI * 1.15;
    const ring = (rand() - 0.5) * 0.032;
    const rMain = 0.19;
    const x = ox - bw * 0.5 - rMain * Math.cos(a);
    const y = bodyCenterY - 0.02 + 0.30 * Math.sin(a);
    const z = ring;
    push(x, y, z, -Math.cos(a), Math.sin(a), rand() - 0.5, 232, 188, 118, KIND_BRASS, 0.95);
  }

  // 5) Brass slide carrier (Bildbühne) between housing and projection lens
  const carrierX = ox + bw * 0.5 + 0.085;
  for (let i = 0; i < 240; i++) {
    const u = rand() - 0.5;
    const v = rand() - 0.5;
    const frameEdge = Math.abs(u) > 0.32 || Math.abs(v) > 0.36;
    const x = carrierX + (rand() - 0.5) * 0.055;
    const y = bodyCenterY - 0.02 + v * 0.52;
    const z = u * 0.54;
    push(
      x, y, z,
      0.2, v > 0.36 ? -0.8 : 0.0, u > 0 ? 0.6 : -0.6,
      frameEdge ? 236 : 252,
      frameEdge ? 194 : 230,
      frameEdge ? 122 : 184,
      frameEdge ? KIND_BRASS : KIND_GLOW,
      frameEdge ? 1.0 : 0.8
    );
  }

  // 6) 3-stage telescoping brass projection lens barrel + knurled rings + side focus knob
  const barrelStart = ox + bw * 0.5 + 0.11;
  const barrelLen = 0.56;
  for (let i = 0; i < 720; i++) {
    const ang = rand() * Math.PI * 2;
    const t = rand();
    let r = 0.28;
    let isKnurl = false;
    if (t < 0.34) {
      r = 0.295;
      isKnurl = t > 0.26;
    } else if (t < 0.72) {
      r = 0.228;
      isKnurl = t > 0.50 && t < 0.57;
    } else {
      r = 0.242 + (t - 0.72) * 0.14; // Flared front bezel
      isKnurl = t > 0.86;
    }
    if (isKnurl) {
      r += Math.sin(ang * 24) * 0.011;
    }
    const x = barrelStart + t * barrelLen;
    push(
      x, bodyCenterY - 0.02 + Math.cos(ang) * r, Math.sin(ang) * r,
      isKnurl ? 0.3 : 0.2, Math.cos(ang), Math.sin(ang),
      t > 0.84 ? 250 : isKnurl ? 242 : 226,
      t > 0.84 ? 216 : isKnurl ? 202 : 182,
      t > 0.84 ? 148 : isKnurl ? 132 : 110,
      KIND_BRASS,
      0.95
    );
  }

  // Side rack-and-pinion brass focus knob on +Z side of barrel
  const knobX = barrelStart + 0.29;
  for (let i = 0; i < 85; i++) {
    const ang = rand() * Math.PI * 2;
    const t = rand();
    const r = t < 0.55 ? 0.024 : 0.068;
    push(
      knobX + Math.cos(ang) * r,
      bodyCenterY - 0.02 + Math.sin(ang) * r,
      0.225 + t * 0.12,
      Math.cos(ang) * 0.6, Math.sin(ang) * 0.6, 0.8,
      244, 204, 134, KIND_BRASS, 0.9
    );
  }

  // Bright convex glass objective disc
  const lensX = barrelStart + barrelLen + 0.01;
  for (let i = 0; i < 290; i++) {
    const ang = rand() * Math.PI * 2;
    const rr = Math.sqrt(rand());
    const r = rr * 0.215;
    const bulge = (1 - rr * rr) * 0.05;
    push(
      lensX + bulge,
      bodyCenterY - 0.02 + Math.cos(ang) * r,
      Math.sin(ang) * r,
      0.9, Math.cos(ang) * rr * 0.4, Math.sin(ang) * rr * 0.4,
      255, Math.round(244 - rr * 14), Math.round(216 - rr * 28),
      KIND_GLOW,
      0.7
    );
  }

  // 7) Volumetric 6-band Prism Rainbow Light Fan emerging from objective lens
  for (let i = 0; i < 1260; i++) {
    const bandIdx = i % PRISM_BANDS.length;
    const bandCenter = (bandIdx - 2.5) / 2.65;
    // Denser near the objective, airy spectral motes farther out
    const u = rand();
    const dist = 0.05 + Math.pow(u, 0.82) * 1.48;
    const spreadY = bandCenter * (0.09 + dist * 0.50) + (rand() - 0.5) * (0.032 + dist * 0.048);
    const spreadZ = (rand() - 0.5) * (0.05 + dist * 0.34);
    const [br, bg, bb] = PRISM_BANDS[bandIdx];
    const fade = Math.max(0.76, 1.0 - dist * 0.14);
    push(
      lensX + 0.03 + dist,
      bodyCenterY - 0.02 + spreadY,
      spreadZ,
      0.55, 0.15, 0.8,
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
  for (let i = 0; i < 1900; i++) {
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
      chrome ? 224 : 118, chrome ? 230 : 124, chrome ? 242 : 140,
      chrome ? KIND_BRASS : KIND_BODY, chrome ? 1.1 : 1.0
    );
  }

  // Open waist-level finder hood
  const hw = 0.68, hh = 0.36, hd = 0.60;
  for (let i = 0; i < 560; i++) {
    const face = Math.floor(rand() * 4);
    const u = rand() - 0.5;
    const v = rand() - 0.5;
    let x = 0, z = 0, nx = 0, nz = 0;
    if (face === 0) { x = hw * 0.5; z = u * hd; nx = 1; }
    else if (face === 1) { x = -hw * 0.5; z = u * hd; nx = -1; }
    else if (face === 2) { x = u * hw; z = hd * 0.5; nz = 1; }
    else { x = u * hw; z = -hd * 0.5; nz = -1; }
    push(x, -0.38 - (v + 0.5) * hh, z, nx, -0.2, nz, 210, 218, 232, KIND_BRASS, 1.0);
  }

  // Twin stacked lenses pointing +Z
  const lensCenters = [-0.08, 0.36];
  for (let li = 0; li < lensCenters.length; li++) {
    const ly = lensCenters[li];
    const rad = li === 0 ? 0.195 : 0.215;
    for (let i = 0; i < 420; i++) {
      const ang = rand() * Math.PI * 2;
      const t = rand();
      push(
        Math.cos(ang) * rad, ly + Math.sin(ang) * rad, bd * 0.5 + t * 0.26,
        Math.cos(ang), Math.sin(ang), 0.25,
        t > 0.72 ? 242 : 188, t > 0.72 ? 246 : 196, t > 0.72 ? 252 : 210,
        KIND_LENS, 0.95
      );
    }
    for (let i = 0; i < 180; i++) {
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

  // Side focus knob
  for (let i = 0; i < 180; i++) {
    const ang = rand() * Math.PI * 2;
    const t = rand();
    push(bw * 0.5 + t * 0.16, 0.16 + Math.cos(ang) * 0.19, Math.sin(ang) * 0.19, 0.5, Math.cos(ang), Math.sin(ang), 232, 198, 146, KIND_BRASS, 1.0);
  }

  // Diagonal prism flare emerging from lower taking lens
  for (let i = 0; i < 820; i++) {
    const bIdx = i % PRISM_BANDS.length;
    const bOff = (bIdx - 2.5) / 2.8;
    const dist = 0.08 + Math.pow(rand(), 0.85) * 1.05;
    const [br, bg, bb] = PRISM_BANDS[bIdx];
    push(
      dist * 0.55 + bOff * 0.22 + (rand() - 0.5) * 0.05,
      0.36 + bOff * (0.12 + dist * 0.34),
      bd * 0.5 + 0.28 + dist * 0.74,
      0.4, 0.2, 0.8,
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

    // Pre-allocated typed arrays for zero-GC physics + O(N) bucket depth sort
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

    // Pre-compute static RGB string lookup for speed (no per-particle template allocations unless brightened)
    const baseRgb = new Array<string>(n);
    for (let i = 0; i < n; i++) {
      baseRgb[i] = `rgb(${colR[i]},${colG[i]},${colB[i]})`;
    }

    let rafId = 0;
    let angle = -0.35;
    let last = performance.now();

    const draw = (now: number) => {
      const dt = Math.min(0.033, Math.max(0.001, (now - last) / 1000));
      last = now;
      // Autonomous continuous rotation — completely independent of mouse movement
      angle += dt * 0.42;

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

      // Ambient prism glow behind the giant Laterna Magica
      const radGrad = ctx.createRadialGradient(
        cx,
        cy,
        Math.min(cw, ch) * 0.03,
        cx,
        cy,
        Math.min(cw, ch) * 0.52
      );
      radGrad.addColorStop(0, "rgba(245, 168, 92, 0.11)");
      radGrad.addColorStop(0.5, "rgba(86, 106, 224, 0.05)");
      radGrad.addColorStop(1, "rgba(0, 0, 0, 0)");
      ctx.fillStyle = radGrad;
      ctx.fillRect(0, 0, cw, ch);

      // Decay cursor velocity smoothly so sweeping gives an organic gravitational wake
      const cur = cursorRef.current;
      const velDecay = Math.exp(-9.0 * dt);
      cur.vx *= velDecay;
      cur.vy *= velDecay;
      const mx = cur.x;
      const my = cur.y;
      const mActive = cur.active;
      const mvx = cur.vx;
      const mvy = cur.vy;
      const influenceR = Math.max(125, Math.min(cw, ch) * 0.24);
      const influenceR2 = influenceR * influenceR;
      const damp = Math.exp(-4.4 * dt);
      const maxDisp = 220;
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

        const depth = camZ + z2;
        const persp = fov / Math.max(0.65, depth);
        const tx = cx + x1 * persp;
        const ty = cy + y2 * persp;

        // Per-particle spring + cursor mass/gravity lensing perturbation
        const k = kind[i];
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
            const softPull = (2100 * dist) / (d2 + 1250);
            const swirl = 720 * falloff * (k === KIND_PRISM ? 1.25 : 0.85);
            const pullStrength = softPull * falloff;

            // Gently bend particles around the cursor core (< 48 px) instead of collapsing to a dot
            const coreDeflect = dist < 48 ? ((48 - dist) / 48) * 1850 : 0;

            ax += (-ux * pullStrength - uy * swirl + ux * coreDeflect) * invMass;
            ay += (-uy * pullStrength + ux * swirl + uy * coreDeflect) * invMass;

            // Cursor momentum wake scatters particles as you sweep across the lantern
            ax += mvx * 1.45 * falloff * invMass;
            ay += mvy * 1.45 * falloff * invMass;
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

        const sx = tx + dx;
        const sy = ty + dy;
        projX[i] = sx;
        projY[i] = sy;
        projZ[i] = z2;

        const ndl = Math.max(0, nx1 * 0.52 + ny2 * -0.44 + nz2 * 0.72);
        const lum =
          k === KIND_GLOW || k === KIND_PRISM
            ? Math.min(1, (0.74 + ndl * 0.26) * boost)
            : Math.min(1, (0.28 + ndl * 0.72) * boost);
        projLum[i] = lum;

        // O(1) linked-list depth bucket insertion (far -> near)
        let b = Math.floor((zMax - z2) * zSpanInv);
        if (b < 0) b = 0;
        else if (b >= DEPTH_BUCKETS) b = DEPTH_BUCKETS - 1;
        nextIdx[i] = bucketHead[b];
        bucketHead[b] = i;
      }

      if (mode === "ascii") {
        ctx.textAlign = "center";
        ctx.textBaseline = "middle";
        for (let b = 0; b < DEPTH_BUCKETS; b++) {
          for (let i = bucketHead[b]; i !== -1; i = nextIdx[i]) {
            const k = kind[i];
            const z2 = projZ[i];
            const lum = projLum[i];
            const spd = Math.hypot(velX[i], velY[i]);
            const depthAlpha = Math.min(1, Math.max(0.24, 0.80 - z2 * 0.24));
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
      } else {
        for (let b = 0; b < DEPTH_BUCKETS; b++) {
          for (let i = bucketHead[b]; i !== -1; i = nextIdx[i]) {
            const k = kind[i];
            const sx = projX[i];
            const sy = projY[i];
            const z2 = projZ[i];
            const lum = projLum[i];

            if (k === KIND_BODY) {
              const bx = Math.abs(Math.floor(sx / 1.5)) & 3;
              const by = Math.abs(Math.floor(sy / 1.5)) & 3;
              const bVal = BAYER4[by][bx] * 0.0625;
              if (lum < bVal * 0.68) continue;
            }

            const speedBoost = Math.min(1, Math.hypot(velX[i], velY[i]) / 420);
            const depthScale = Math.max(0.78, Math.min(1.22, 1.02 - z2 * 0.16));
            const baseSz =
              k === KIND_GLOW
                ? 1.70
                : k === KIND_BRASS
                ? 1.45
                : k === KIND_PRISM
                ? 1.40
                : k === KIND_LENS
                ? 1.40
                : 1.30;
            const sz = (baseSz + speedBoost * 0.25) * depthScale;
            const alphaBase = k === KIND_PRISM ? 0.68 : k === KIND_GLOW ? 0.86 : 0.44 + lum * 0.50;
            ctx.globalAlpha = Math.min(0.98, alphaBase + speedBoost * 0.22);
            ctx.fillStyle = baseRgb[i];
            ctx.fillRect(sx - sz * 0.5, sy - sz * 0.5, sz, sz);
          }
        }
        ctx.globalAlpha = 1;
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
