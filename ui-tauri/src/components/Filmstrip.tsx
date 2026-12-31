import {
  Check,
  Columns2,
  Copy,
  Crop,
  Eye,
  Film,
  Heart,
  Play,
  Plus,
  Redo2,
  RotateCcw,
  RotateCw,
  Star,
  Undo2,
  X,
} from "lucide-react";
import { protocolUrl } from "../lib/tauri";
import type { Translator } from "../lib/i18n";
import type { UiSnapshot } from "../types";

interface FilmstripProps {
  snapshot: UiSnapshot;
  zoom: number;
  onZoomChange: (z: number) => void;
  splitEnabled: boolean;
  onToggleSplit: () => void;
  holdOriginal: boolean;
  onHoldOriginalChange: (v: boolean) => void;
  onActivateSession: (id: number) => void;
  onCloseSession: (id: number) => void;
  onToggleBatch: (id: number, shift: boolean) => void;
  onClearBatch: () => void;
  onSyncBatch: () => void;
  onSetRating: (id: number, r: number) => void;
  onToggleFlag: (id: number, f: boolean) => void;
  onUndo: () => void;
  onRedo: () => void;
  onRotate: (dir: "ccw" | "cw") => void;
  onToggleCrop: () => void;
  onOpenMedia: () => void;
  t: Translator;
}

export function Filmstrip({
  snapshot,
  zoom,
  onZoomChange,
  splitEnabled,
  onToggleSplit,
  holdOriginal,
  onHoldOriginalChange,
  onActivateSession,
  onCloseSession,
  onToggleBatch,
  onClearBatch,
  onSyncBatch,
  onSetRating,
  onToggleFlag,
  onUndo,
  onRedo,
  onRotate,
  onToggleCrop,
  onOpenMedia,
  t,
}: FilmstripProps) {
  const active = snapshot.sessions.find((s) => s.id === snapshot.activeSessionId) ?? null;
  const batchCount = snapshot.batchSelectedCount;

  const centerText = active
    ? `${active.displayName}${snapshot.sessions.length > 1 ? ` · Batch: ${snapshot.sessions.length} ${t("strip.photos", "Fotos")}` : ""}`
    : t("status.ready", "Bereit");

  return (
    <section className="glass-panel filmstrip-dock" aria-label="Filmstrip">
      <div className="filmstrip-header">
        <div className="strip-meta-left">
          {batchCount > 0 ? (
            <button
              type="button"
              className="mini-chip is-active"
              style={{ "--m-rgb": "230, 169, 74", display: "inline-flex", alignItems: "center", gap: 5 } as React.CSSProperties}
              onClick={onClearBatch}
              title={t("batch.clear_sel", "Auswahl aufheben")}
            >
              <Check size={11} strokeWidth={2.6} />
              <span>{t("batch.active_count", `Batch aktiv · ${batchCount} Fotos ausgewählt`, { count: batchCount })}</span>
            </button>
          ) : (
            <>
              <button
                type="button"
                className={`strip-icon-btn ${active?.flagged ? "is-active" : ""}`}
                disabled={!active}
                onClick={() => active && onToggleFlag(active.id, !active.flagged)}
                title={t("strip.favorite", "Favorit")}
              >
                <Heart size={13} fill={active?.flagged ? "currentColor" : "none"} />
              </button>
              <div style={{ display: "flex", alignItems: "center", gap: 1, marginLeft: 4 }}>
                {[1, 2, 3, 4, 5].map((star) => {
                  const filled = (active?.rating ?? 0) >= star;
                  return (
                    <button
                      key={star}
                      type="button"
                      className="strip-icon-btn"
                      style={{ width: 17, height: 18, color: filled ? "#f4c26c" : "rgba(232,236,243,0.34)" }}
                      disabled={!active}
                      onClick={() => active && onSetRating(active.id, active.rating === star ? 0 : star)}
                    >
                      <Star size={11.5} fill={filled ? "currentColor" : "none"} />
                    </button>
                  );
                })}
              </div>
            </>
          )}
        </div>

        <div className="strip-meta-center tabular">{centerText}</div>

        <div className="strip-meta-right">
          {batchCount >= 2 && (
            <button
              type="button"
              className="mini-chip is-active"
              style={{ "--m-rgb": "230, 169, 74", display: "inline-flex", alignItems: "center", gap: 4 } as React.CSSProperties}
              onClick={onSyncBatch}
            >
              <Copy size={11} />
              <span>{t("batch.apply_look", "Look übertragen")}</span>
            </button>
          )}
          <button type="button" className="strip-icon-btn" disabled={!snapshot.canUndo} onClick={onUndo} title={t("strip.undo", "Rückgängig (Ctrl+Z)")}>
            <Undo2 size={13} />
          </button>
          <button type="button" className="strip-icon-btn" disabled={!snapshot.canRedo} onClick={onRedo} title={t("strip.redo", "Wiederholen (Ctrl+Y)")}>
            <Redo2 size={13} />
          </button>
          <button type="button" className="strip-icon-btn" disabled={!active} onClick={() => onRotate("ccw")} title={t("strip.rot_ccw", "90° links")}>
            <RotateCcw size={12.5} />
          </button>
          <button type="button" className="strip-icon-btn" disabled={!active} onClick={() => onRotate("cw")} title={t("strip.rot_cw", "90° rechts")}>
            <RotateCw size={12.5} />
          </button>
          <button
            type="button"
            className={`strip-icon-btn ${snapshot.cropMode ? "is-active" : ""}`}
            disabled={!active}
            onClick={onToggleCrop}
            title={t("strip.crop", "Zuschneiden")}
          >
            <Crop size={13} />
          </button>

          <select
            className="strip-zoom-select tabular"
            value={zoom === 0 ? "0" : String(zoom)}
            onChange={(e) => onZoomChange(parseFloat(e.target.value))}
          >
            <option value="0">Fit</option>
            <option value="0.5">50%</option>
            <option value="1">100%</option>
            <option value="2">200%</option>
          </select>

          <button
            type="button"
            className={`strip-icon-btn ${splitEnabled ? "is-active" : ""}`}
            disabled={!active}
            onClick={onToggleSplit}
            title={t("strip.split", "Vorher / Nachher")}
          >
            <Columns2 size={13.5} />
          </button>
          <button
            type="button"
            className={`strip-icon-btn ${holdOriginal ? "is-active" : ""}`}
            disabled={!active}
            onMouseDown={() => onHoldOriginalChange(true)}
            onMouseUp={() => onHoldOriginalChange(false)}
            onMouseLeave={() => onHoldOriginalChange(false)}
            title={t("strip.hold_original", "Original halten (Leertaste)")}
          >
            <Eye size={13.5} />
          </button>
          <button type="button" className="strip-icon-btn" onClick={onOpenMedia} title={t("strip.add_media", "Medien hinzufügen")}>
            <Plus size={14} />
          </button>
        </div>
      </div>

      <div className="filmstrip-scroll thin-scroll">
        {snapshot.sessions.map((s) => {
          const isActive = s.id === snapshot.activeSessionId;
          return (
            <div
              key={s.id}
              className={`strip-tile ${isActive ? "is-active" : ""} ${s.batchSelected ? "is-batch" : ""}`}
              title={`${s.displayName} (${t("strip.batch_hint", "Strg/Umschalt für Batch")})`}
              onClick={(e) => {
                if (e.ctrlKey || e.metaKey || e.shiftKey) {
                  onToggleBatch(s.id, e.shiftKey);
                } else {
                  onActivateSession(s.id);
                }
              }}
            >
              {(isActive || s.batchSelected) && (
                <>
                  <div className="sprockets top" />
                  <div className="sprockets bottom" />
                </>
              )}
              {s.hasThumb ? (
                <img src={protocolUrl(`/strip-thumb/${s.id}`, s.thumbGen)} alt={s.displayName} draggable={false} />
              ) : (
                <div style={{ width: "100%", height: "100%", display: "flex", alignItems: "center", justifyContent: "center", color: "rgba(255,255,255,0.28)" }}>
                  <Film size={16} />
                </div>
              )}
              {s.batchSelected && (
                <span className="strip-check">
                  <Check size={10} strokeWidth={3} />
                </span>
              )}
              {s.mediaKind === "video" && (
                <span className="strip-video-badge">
                  <Play size={8.5} fill="currentColor" />
                </span>
              )}
              {s.isDirty && <span className="strip-dirty-dot" />}
              <button
                type="button"
                className="strip-close"
                onClick={(e) => {
                  e.stopPropagation();
                  onCloseSession(s.id);
                }}
                title={t("common.close", "Schließen")}
              >
                <X size={10} strokeWidth={2.5} />
              </button>
            </div>
          );
        })}

        {snapshot.sessions.length === 0 && (
          <button
            type="button"
            className="glass-chip"
            style={{ height: 54, padding: "0 18px", display: "flex", alignItems: "center", gap: 7, fontSize: 11.5 }}
            onClick={onOpenMedia}
          >
            <Plus size={14} />
            <span>{t("topbar.open_media", "Fotos oder Videos hinzufügen…")}</span>
          </button>
        )}
      </div>
    </section>
  );
}
