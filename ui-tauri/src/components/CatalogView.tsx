import { Check, FolderOpen, Play, Plus, Star, Trash2 } from "lucide-react";
import { protocolUrl } from "../lib/tauri";
import type { Translator } from "../lib/i18n";
import type { UiSnapshot } from "../types";

interface CatalogViewProps {
  snapshot: UiSnapshot;
  onActivate: (id: number) => void;
  onClose: (id: number) => void;
  onToggleBatch: (id: number, shift: boolean) => void;
  onSelectAll: () => void;
  onClearBatch: () => void;
  onOpenMedia: () => void;
  onOpenFolder: () => void;
  t: Translator;
}

export function CatalogView({
  snapshot,
  onActivate,
  onClose,
  onToggleBatch,
  onSelectAll,
  onClearBatch,
  onOpenMedia,
  onOpenFolder,
  t,
}: CatalogViewProps) {
  return (
    <div className="catalog-view">
      <div className="glass-panel" style={{ padding: "10px 14px", display: "flex", alignItems: "center", justifyContent: "space-between", gap: 10 }}>
        <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
          <span style={{ fontFamily: "var(--font-display)", fontSize: 14, fontWeight: 600 }}>
            {t("catalog.title", "Medien-Katalog")}
          </span>
          <span style={{ fontSize: 11.5, color: "var(--text-muted)" }}>
            {snapshot.sessions.length} {t("catalog.items", "Dateien")}
            {snapshot.batchSelectedCount > 0 ? ` · ${snapshot.batchSelectedCount} ${t("catalog.selected", "ausgewählt")}` : ""}
          </span>
        </div>

        <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
          {snapshot.sessions.length > 0 && (
            <>
              <button type="button" className="glass-chip" style={{ height: 27, padding: "0 10px", fontSize: 11.5 }} onClick={onSelectAll}>
                {t("catalog.select_all", "Alle auswählen")}
              </button>
              {snapshot.batchSelectedCount > 0 && (
                <button type="button" className="glass-chip" style={{ height: 27, padding: "0 10px", fontSize: 11.5 }} onClick={onClearBatch}>
                  {t("catalog.clear_sel", "Auswahl leeren")}
                </button>
              )}
            </>
          )}
          <button type="button" className="glass-chip" style={{ height: 27, padding: "0 10px", fontSize: 11.5, display: "inline-flex", alignItems: "center", gap: 5 }} onClick={onOpenFolder}>
            <FolderOpen size={12.5} />
            {t("catalog.open_folder", "Ordner…")}
          </button>
          <button type="button" className="glass-export-btn" onClick={onOpenMedia}>
            <Plus size={12.5} />
            {t("topbar.open_media", "Öffnen…")}
          </button>
        </div>
      </div>

      <div className="catalog-grid thin-scroll">
        {snapshot.sessions.map((s) => {
          const isActive = s.id === snapshot.activeSessionId;
          return (
            <div
              key={s.id}
              className={`catalog-card ${isActive ? "is-active" : ""}`}
              onClick={(e) => {
                if (e.ctrlKey || e.metaKey || e.shiftKey) {
                  onToggleBatch(s.id, e.shiftKey);
                } else {
                  onActivate(s.id);
                }
              }}
            >
              <div className="catalog-thumb">
                {s.hasThumb && (
                  <img src={protocolUrl(`/strip-thumb/${s.id}`, s.thumbGen)} alt={s.displayName} />
                )}
                <button
                  type="button"
                  onClick={(e) => {
                    e.stopPropagation();
                    onToggleBatch(s.id, e.shiftKey);
                  }}
                  style={{
                    position: "absolute",
                    top: 6,
                    right: 6,
                    width: 20,
                    height: 20,
                    borderRadius: "50%",
                    border: "1px solid rgba(255,255,255,0.45)",
                    background: s.batchSelected ? "#f2c06b" : "rgba(12,14,18,0.6)",
                    color: s.batchSelected ? "#14120c" : "transparent",
                    display: "flex",
                    alignItems: "center",
                    justifyContent: "center",
                    padding: 0,
                  }}
                >
                  <Check size={11} strokeWidth={3} />
                </button>
                {s.mediaKind === "video" && (
                  <span className="strip-video-badge" style={{ top: 6, left: 6, bottom: "auto" }}>
                    <Play size={8.5} fill="currentColor" />
                  </span>
                )}
              </div>

              <div style={{ padding: "8px 10px", display: "flex", alignItems: "center", justifyContent: "space-between", gap: 6 }}>
                <div style={{ minWidth: 0 }}>
                  <div style={{ fontSize: 11.5, fontWeight: 500, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                    {s.displayName}
                  </div>
                  <div style={{ display: "flex", alignItems: "center", gap: 4, fontSize: 10, color: "var(--text-muted)", marginTop: 2 }}>
                    {s.imageDims && <span>{s.imageDims[0]}×{s.imageDims[1]}</span>}
                    {s.rating > 0 && (
                      <span style={{ color: "#f4c26c", display: "inline-flex", alignItems: "center", gap: 1 }}>
                        <Star size={9.5} fill="currentColor" /> {s.rating}
                      </span>
                    )}
                  </div>
                </div>
                <button
                  type="button"
                  className="strip-icon-btn"
                  onClick={(e) => {
                    e.stopPropagation();
                    onClose(s.id);
                  }}
                >
                  <Trash2 size={12.5} />
                </button>
              </div>
            </div>
          );
        })}

        {snapshot.sessions.length === 0 && (
          <div
            className="glass-panel"
            style={{
              gridColumn: "1 / -1",
              padding: "48px 24px",
              textAlign: "center",
              display: "flex",
              flexDirection: "column",
              alignItems: "center",
              gap: 10,
            }}
          >
            <div style={{ fontSize: 14.5, fontWeight: 600 }}>{t("catalog.empty", "Noch keine Medien geöffnet")}</div>
            <div style={{ fontSize: 12, color: "var(--text-secondary)" }}>
              {t("catalog.empty_hint", "Öffne einzelne Dateien oder einen ganzen Ordner für Batch-Bearbeitung.")}
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
