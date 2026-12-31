import { useEffect, useRef, useState } from "react";
import { Check, ChevronLeft, ChevronRight, RotateCcw, X } from "lucide-react";
import { protocolUrl } from "../lib/tauri";
import type { Translator } from "../lib/i18n";
import type { CropParams, FrameRgba, UiSnapshot } from "../types";
import { LaternaHero3D } from "./LaternaHero3D";

interface CanvasStageProps {
  snapshot: UiSnapshot;
  processedFrame: FrameRgba | null;
  originalFrame: FrameRgba | null;
  splitEnabled: boolean;
  splitPos: number;
  onSplitPosChange: (p: number) => void;
  holdOriginal: boolean;
  zoom: number; // 0 = fit, otherwise multiplier (e.g. 1.0 = 100%)
  onZoomChange: (z: number) => void;
  showFocusOverlay: boolean;
  showDepthOverlay: boolean;
  onFocusPick: (x: number, y: number) => void;
  cropDraft: CropParams;
  onCropDraftChange: (c: CropParams) => void;
  onApplyCrop: (c: CropParams) => void;
  onCancelCrop: () => void;
  onResetCrop: () => void;
  onOpenMedia: () => void;
  t: Translator;
}

function makeOffscreen(frame: FrameRgba | null): HTMLCanvasElement | null {
  if (!frame || frame.width === 0 || frame.height === 0) return null;
  const c = document.createElement("canvas");
  c.width = frame.width;
  c.height = frame.height;
  const ctx = c.getContext("2d");
  if (!ctx) return null;
  const copy = new Uint8ClampedArray(frame.data.length);
  copy.set(frame.data);
  ctx.putImageData(new ImageData(copy, frame.width, frame.height), 0, 0);
  return c;
}

type DragHandle = "new" | "move" | "nw" | "n" | "ne" | "e" | "se" | "s" | "sw" | "w";

export function CanvasStage({
  snapshot,
  processedFrame,
  originalFrame,
  splitEnabled,
  splitPos,
  onSplitPosChange,
  holdOriginal,
  zoom,
  onZoomChange,
  showFocusOverlay,
  showDepthOverlay,
  onFocusPick,
  cropDraft,
  onCropDraftChange,
  onApplyCrop,
  onCancelCrop,
  onResetCrop,
  onOpenMedia,
  t,
}: CanvasStageProps) {
  const stageRef = useRef<HTMLDivElement>(null);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const procOffRef = useRef<HTMLCanvasElement | null>(null);
  const origOffRef = useRef<HTMLCanvasElement | null>(null);

  const [stageSize, setStageSize] = useState({ w: 900, h: 600 });
  const [pan, setPan] = useState({ x: 0, y: 0 });
  const [heroHovered, setHeroHovered] = useState(false);
  const panDragRef = useRef<{ sx: number; sy: number; ox: number; oy: number } | null>(null);
  const splitDragRef = useRef(false);
  const cropDragRef = useRef<{
    handle: DragHandle;
    startX: number;
    startY: number;
    orig: CropParams;
  } | null>(null);

  useEffect(() => {
    procOffRef.current = makeOffscreen(processedFrame);
  }, [processedFrame]);

  useEffect(() => {
    origOffRef.current = makeOffscreen(originalFrame);
  }, [originalFrame]);

  useEffect(() => {
    const el = stageRef.current;
    if (!el) return;
    const ro = new ResizeObserver((entries) => {
      for (const e of entries) {
        setStageSize({ w: e.contentRect.width, h: e.contentRect.height });
      }
    });
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  useEffect(() => {
    if (zoom === 0) setPan({ x: 0, y: 0 });
  }, [zoom, snapshot.activeSessionId]);

  const activeFrame = processedFrame ?? originalFrame;
  const imgW = activeFrame?.width ?? 0;
  const imgH = activeFrame?.height ?? 0;

  // Compute crisp fitted display size with generous breathing room around the photo
  const padX = 48;
  const padY = splitEnabled ? 54 : 34;
  const availW = Math.max(120, stageSize.w - padX * 2);
  const availH = Math.max(120, stageSize.h - padY * 2);
  const fitScale = imgW > 0 && imgH > 0 ? Math.min(availW / imgW, availH / imgH, 2.2) : 1;
  const effectiveScale = zoom === 0 ? fitScale : zoom;
  const drawW = Math.max(1, Math.round(imgW * effectiveScale));
  const drawH = Math.max(1, Math.round(imgH * effectiveScale));

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas || drawW <= 0 || drawH <= 0 || imgW <= 0) return;
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    canvas.width = Math.round(drawW * dpr);
    canvas.height = Math.round(drawH * dpr);
    canvas.style.width = `${drawW}px`;
    canvas.style.height = `${drawH}px`;

    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.imageSmoothingEnabled = true;
    ctx.imageSmoothingQuality = "high";
    ctx.clearRect(0, 0, drawW, drawH);

    const proc = procOffRef.current;
    const orig = origOffRef.current;
    const showSplit = splitEnabled && !snapshot.cropMode && orig && proc && !holdOriginal;

    if (holdOriginal && orig) {
      ctx.drawImage(orig, 0, 0, drawW, drawH);
    } else if (showSplit && orig && proc) {
      const splitX = drawW * splitPos;
      // Right side: Processed
      ctx.save();
      ctx.beginPath();
      ctx.rect(splitX, 0, drawW - splitX, drawH);
      ctx.clip();
      ctx.drawImage(proc, 0, 0, drawW, drawH);
      ctx.restore();
      // Left side: Original
      ctx.save();
      ctx.beginPath();
      ctx.rect(0, 0, splitX, drawH);
      ctx.clip();
      ctx.drawImage(orig, 0, 0, drawW, drawH);
      ctx.restore();
    } else if (proc) {
      ctx.drawImage(proc, 0, 0, drawW, drawH);
    } else if (orig) {
      ctx.drawImage(orig, 0, 0, drawW, drawH);
    }
  }, [processedFrame, originalFrame, drawW, drawH, imgW, splitEnabled, splitPos, holdOriginal, snapshot.cropMode]);

  const handleWheel = (e: React.WheelEvent) => {
    if (!activeFrame) return;
    e.preventDefault();
    const factor = e.deltaY < 0 ? 1.14 : 1 / 1.14;
    const cur = zoom === 0 ? fitScale : zoom;
    const next = Math.min(4, Math.max(0.15, cur * factor));
    if (Math.abs(next - fitScale) < 0.03) {
      onZoomChange(0);
      setPan({ x: 0, y: 0 });
    } else {
      onZoomChange(next);
    }
  };

  const handleStageMouseDown = (e: React.MouseEvent) => {
    if (snapshot.cropMode || splitDragRef.current || e.button !== 0 || zoom === 0) return;
    panDragRef.current = { sx: e.clientX, sy: e.clientY, ox: pan.x, oy: pan.y };
  };

  const handleGlobalMouseMove = (e: React.MouseEvent) => {
    if (splitDragRef.current && canvasRef.current) {
      const r = canvasRef.current.getBoundingClientRect();
      const p = Math.min(0.98, Math.max(0.02, (e.clientX - r.left) / Math.max(1, r.width)));
      onSplitPosChange(p);
      return;
    }
    if (cropDragRef.current && canvasRef.current) {
      const d = cropDragRef.current;
      const r = canvasRef.current.getBoundingClientRect();
      const nx = Math.min(1, Math.max(0, (e.clientX - r.left) / Math.max(1, r.width)));
      const ny = Math.min(1, Math.max(0, (e.clientY - r.top) / Math.max(1, r.height)));
      const dx = nx - d.startX;
      const dy = ny - d.startY;
      let { x0, y0, x1, y1 } = d.orig;
      const minE = 0.04;
      if (d.handle === "new") {
        x0 = Math.min(d.startX, nx);
        x1 = Math.max(d.startX, nx);
        y0 = Math.min(d.startY, ny);
        y1 = Math.max(d.startY, ny);
      } else if (d.handle === "move") {
        const w = d.orig.x1 - d.orig.x0;
        const h = d.orig.y1 - d.orig.y0;
        x0 = Math.min(1 - w, Math.max(0, d.orig.x0 + dx));
        y0 = Math.min(1 - h, Math.max(0, d.orig.y0 + dy));
        x1 = x0 + w;
        y1 = y0 + h;
      } else {
        if (d.handle.includes("w")) x0 = Math.min(x1 - minE, Math.max(0, d.orig.x0 + dx));
        if (d.handle.includes("e")) x1 = Math.max(x0 + minE, Math.min(1, d.orig.x1 + dx));
        if (d.handle.includes("n")) y0 = Math.min(y1 - minE, Math.max(0, d.orig.y0 + dy));
        if (d.handle.includes("s")) y1 = Math.max(y0 + minE, Math.min(1, d.orig.y1 + dy));
      }
      onCropDraftChange({ ...d.orig, active: true, x0, y0, x1, y1 });
      return;
    }
    if (panDragRef.current) {
      const d = panDragRef.current;
      setPan({ x: d.ox + (e.clientX - d.sx), y: d.oy + (e.clientY - d.sy) });
    }
  };

  const handleGlobalMouseUp = () => {
    splitDragRef.current = false;
    panDragRef.current = null;
    cropDragRef.current = null;
  };

  const startCropDrag = (handle: DragHandle, e: React.MouseEvent) => {
    e.stopPropagation();
    e.preventDefault();
    if (!canvasRef.current) return;
    const r = canvasRef.current.getBoundingClientRect();
    const nx = Math.min(1, Math.max(0, (e.clientX - r.left) / Math.max(1, r.width)));
    const ny = Math.min(1, Math.max(0, (e.clientY - r.top) / Math.max(1, r.height)));
    cropDragRef.current = { handle, startX: nx, startY: ny, orig: cropDraft };
  };

  const handleCanvasClick = (e: React.MouseEvent) => {
    if (!showFocusOverlay || snapshot.cropMode || !canvasRef.current) return;
    const r = canvasRef.current.getBoundingClientRect();
    const nx = Math.min(1, Math.max(0, (e.clientX - r.left) / Math.max(1, r.width)));
    const ny = Math.min(1, Math.max(0, (e.clientY - r.top) / Math.max(1, r.height)));
    onFocusPick(nx, ny);
  };

  if (snapshot.activeSessionId === null) {
    return (
      <div className="canvas-stage" ref={stageRef}>
        <div
          className="glass-panel empty-hero-stage"
          onMouseEnter={() => setHeroHovered(true)}
          onMouseLeave={() => setHeroHovered(false)}
          onDragOver={(e) => {
            e.preventDefault();
            setHeroHovered(true);
          }}
          onDragLeave={() => setHeroHovered(false)}
        >
          <LaternaHero3D hovered={heroHovered} t={t} />
          <div className="empty-hero-cta" onClick={onOpenMedia}>
            <div className="empty-drop-title" style={{ fontSize: 14.5 }}>
              {t("canvas.empty_title", "Foto oder Video öffnen")}
            </div>
            <div className="empty-drop-sub" style={{ fontSize: 11.5, maxWidth: 420 }}>
              {t("canvas.empty_sub", "RAW · HEIC · AVIF · JXL · EXR · JPG · PNG · TIFF · Video · bis 100 MP")}
            </div>
            <button type="button" className="glass-export-btn" style={{ marginTop: 4, height: 28, fontSize: 12 }}>
              {t("topbar.open_media", "Medien öffnen…")}
            </button>
          </div>
        </div>
      </div>
    );
  }

  const bokeh = snapshot.recipe.vintage_bokeh;
  const hasPaperFrame = snapshot.recipe.paper_frame.active;
  const showSplitUi = splitEnabled && !snapshot.cropMode && Boolean(originalFrame && processedFrame) && !holdOriginal;
  const cropHandles: { h: DragHandle; x: number; y: number; cur: string }[] = [
    { h: "nw", x: cropDraft.x0, y: cropDraft.y0, cur: "nwse-resize" },
    { h: "n", x: (cropDraft.x0 + cropDraft.x1) / 2, y: cropDraft.y0, cur: "ns-resize" },
    { h: "ne", x: cropDraft.x1, y: cropDraft.y0, cur: "nesw-resize" },
    { h: "e", x: cropDraft.x1, y: (cropDraft.y0 + cropDraft.y1) / 2, cur: "ew-resize" },
    { h: "se", x: cropDraft.x1, y: cropDraft.y1, cur: "nwse-resize" },
    { h: "s", x: (cropDraft.x0 + cropDraft.x1) / 2, y: cropDraft.y1, cur: "ns-resize" },
    { h: "sw", x: cropDraft.x0, y: cropDraft.y1, cur: "nesw-resize" },
    { h: "w", x: cropDraft.x0, y: (cropDraft.y0 + cropDraft.y1) / 2, cur: "ew-resize" },
  ];

  return (
    <div
      ref={stageRef}
      className={`canvas-stage ${panDragRef.current ? "is-grabbing" : ""} ${showFocusOverlay && !snapshot.cropMode ? "is-crosshair" : ""}`}
      onWheel={handleWheel}
      onMouseDown={handleStageMouseDown}
      onMouseMove={handleGlobalMouseMove}
      onMouseUp={handleGlobalMouseUp}
      onMouseLeave={handleGlobalMouseUp}
      onDoubleClick={() => {
        if (!snapshot.cropMode) {
          onZoomChange(0);
          setPan({ x: 0, y: 0 });
        }
      }}
    >
      {!activeFrame && (
        <div className="glass-panel" style={{ padding: "18px 26px", textAlign: "center", display: "flex", flexDirection: "column", gap: 6, maxWidth: 420 }}>
          {snapshot.errorMessage || snapshot.video.error ? (
            <>
              <div style={{ fontSize: 13.5, fontWeight: 600, color: "#ff9d9d" }}>
                {t("canvas.load_error", "Fehler beim Laden")}
              </div>
              <div style={{ fontSize: 11.5, color: "var(--text-secondary)", userSelect: "text" }}>
                {snapshot.video.error ?? snapshot.errorMessage}
              </div>
            </>
          ) : (
            <div style={{ fontSize: 12.5, color: "var(--text-secondary)" }}>
              {snapshot.mediaMode === "video"
                ? t("canvas.loading_video", "Lade Video…")
                : t("canvas.loading_photo", "Lade Foto…")}
            </div>
          )}
        </div>
      )}

      {activeFrame && (
        <div
          className="canvas-photo-wrap"
          style={{ transform: `translate(${pan.x}px, ${pan.y}px)` }}
        >
          {showSplitUi && (
            <div className="wipe-labels">
              <span className="wipe-label-left" style={{ left: `${splitPos * 100}%` }}>
                {t("canvas.before", "Vorher")}
              </span>
              <span className="wipe-label-right" style={{ left: `${splitPos * 100}%` }}>
                {t("canvas.after", "Nachher")}
              </span>
            </div>
          )}

          <div className={`canvas-frame ${hasPaperFrame ? "has-paper-frame" : ""}`}>
            <canvas ref={canvasRef} className="canvas-el" onClick={handleCanvasClick} />

            {/* Optional translucent AI / External Depth Map overlay */}
            {showDepthOverlay && snapshot.depthPreviewGen > 0 && !snapshot.cropMode && (
              <img
                src={protocolUrl("/depth/preview", snapshot.depthPreviewGen)}
                alt=""
                draggable={false}
                style={{
                  position: "absolute",
                  inset: 0,
                  width: "100%",
                  height: "100%",
                  objectFit: "fill",
                  opacity: 0.52,
                  mixBlendMode: "screen",
                  pointerEvents: "none",
                }}
              />
            )}

            {/* Cyan Bokeh Focus Reticle when Optics module is expanded */}
            {showFocusOverlay && bokeh.active && !snapshot.cropMode && (
              <svg
                style={{
                  position: "absolute",
                  inset: 0,
                  width: "100%",
                  height: "100%",
                  pointerEvents: "none",
                }}
                viewBox="0 0 1000 1000"
                preserveAspectRatio="none"
              >
                <line x1={bokeh.focus_x * 1000} y1={0} x2={bokeh.focus_x * 1000} y2={1000} stroke="rgba(56,182,255,0.45)" strokeDasharray="8 6" strokeWidth="1.5" />
                <line x1={0} y1={bokeh.focus_y * 1000} x2={1000} y2={bokeh.focus_y * 1000} stroke="rgba(56,182,255,0.45)" strokeDasharray="8 6" strokeWidth="1.5" />
                <circle
                  cx={bokeh.focus_x * 1000}
                  cy={bokeh.focus_y * 1000}
                  r={Math.max(24, bokeh.focus_radius * 420)}
                  fill="rgba(56,182,255,0.08)"
                  stroke="rgba(56,182,255,0.88)"
                  strokeWidth="2.5"
                />
              </svg>
            )}

            {/* Split-Wipe Divider Line & White Circular Handle */}
            {showSplitUi && (
              <>
                <div className="wipe-line" style={{ left: `${splitPos * 100}%` }} />
                <button
                  type="button"
                  className="wipe-handle"
                  style={{ left: `${splitPos * 100}%`, border: "none", padding: 0 }}
                  onMouseDown={(e) => {
                    e.stopPropagation();
                    splitDragRef.current = true;
                  }}
                  aria-label="Compare split"
                >
                  <ChevronLeft size={11} strokeWidth={2.6} style={{ marginRight: -2 }} />
                  <ChevronRight size={11} strokeWidth={2.6} style={{ marginLeft: -2 }} />
                </button>
              </>
            )}

            {/* Interactive Drag-Box Crop Overlay */}
            {snapshot.cropMode && (
              <div className="crop-overlay" onMouseDown={(e) => startCropDrag("new", e)}>
                <div
                  className="crop-box"
                  style={{
                    left: `${cropDraft.x0 * 100}%`,
                    top: `${cropDraft.y0 * 100}%`,
                    width: `${(cropDraft.x1 - cropDraft.x0) * 100}%`,
                    height: `${(cropDraft.y1 - cropDraft.y0) * 100}%`,
                  }}
                  onMouseDown={(e) => startCropDrag("move", e)}
                >
                  <div className="crop-grid-v" style={{ left: "33.333%" }} />
                  <div className="crop-grid-v" style={{ left: "66.666%" }} />
                  <div className="crop-grid-h" style={{ top: "33.333%" }} />
                  <div className="crop-grid-h" style={{ top: "66.666%" }} />
                </div>
                {cropHandles.map((hd) => (
                  <div
                    key={hd.h}
                    className="crop-handle"
                    style={{ left: `${hd.x * 100}%`, top: `${hd.y * 100}%`, cursor: hd.cur }}
                    onMouseDown={(e) => startCropDrag(hd.h, e)}
                  />
                ))}
              </div>
            )}
          </div>
        </div>
      )}

      {snapshot.cropMode && (
        <div className="glass-panel crop-floating-bar">
          <button
            type="button"
            className="glass-export-btn"
            style={{ height: 26, borderColor: "rgba(46,204,158,0.65)", background: "rgba(46,204,158,0.28)" }}
            onClick={() => onApplyCrop(cropDraft)}
          >
            <Check size={13} />
            <span>{t("crop.apply", "Zuschneiden")}</span>
          </button>
          <button type="button" className="glass-chip" style={{ height: 26, padding: "0 10px", fontSize: 11.5 }} onClick={onResetCrop}>
            <RotateCcw size={12} style={{ marginRight: 4, verticalAlign: -2 }} />
            {t("crop.reset", "Zurücksetzen")}
          </button>
          <button type="button" className="glass-chip" style={{ height: 26, padding: "0 10px", fontSize: 11.5 }} onClick={onCancelCrop}>
            <X size={12} style={{ marginRight: 3, verticalAlign: -2 }} />
            {t("common.cancel", "Abbrechen")}
          </button>
        </div>
      )}
    </div>
  );
}
