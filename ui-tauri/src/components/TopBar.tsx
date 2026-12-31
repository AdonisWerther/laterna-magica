import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  Blend,
  Copy,
  Download,
  FolderOpen,
  Minus,
  Settings,
  SlidersHorizontal,
  Sparkles,
  Square,
  Upload,
  X,
} from "lucide-react";
import { protocolUrl } from "../lib/tauri";
import type { Translator } from "../lib/i18n";
import type { AppTab, UiSnapshot } from "../types";

interface TopBarProps {
  tab: AppTab;
  onTabChange: (t: AppTab) => void;
  snapshot: UiSnapshot;
  t: Translator;
  onExportClick: () => void;
  onSyncBatchClick: () => void;
  onOpenSettings: () => void;
  onOpenUpdate: () => void;
}

const TABS: { id: AppTab; key: string; fb: string; rgb: string }[] = [
  { id: "catalog", key: "ui.nav.catalog", fb: "Katalog", rgb: "228, 232, 240" },
  { id: "develop", key: "ui.nav.develop", fb: "Entwickeln", rgb: "240, 88, 88" },
  { id: "match", key: "ui.nav.match", fb: "Match", rgb: "142, 214, 72" },
  { id: "double", key: "ui.nav.double", fb: "Doppel", rgb: "46, 204, 152" },
  { id: "export", key: "ui.nav.export", fb: "Export", rgb: "238, 94, 162" },
];

export function TopBar({
  tab,
  onTabChange,
  snapshot,
  t,
  onExportClick,
  onSyncBatchClick,
  onOpenSettings,
  onOpenUpdate,
}: TopBarProps) {
  const win = getCurrentWindow();
  const isMac = typeof navigator !== "undefined" && navigator.userAgent.includes("Mac");
  const hasUpdate = snapshot.appUpdate.phase === "available" || snapshot.appUpdate.phase === "ready";
  const batchCount = snapshot.batchSelectedCount;
  const hasMedia = snapshot.activeSessionId !== null;

  const tabIcon = (id: AppTab) => {
    const p = { size: 13.5, strokeWidth: 1.85 };
    switch (id) {
      case "catalog":
        return <FolderOpen {...p} />;
      case "develop":
        return <SlidersHorizontal {...p} />;
      case "match":
        return <Sparkles {...p} />;
      case "double":
        return <Blend {...p} />;
      case "export":
        return <Upload {...p} />;
    }
  };

  return (
    <header
      className="topbar"
      style={isMac ? { paddingLeft: 78 } : undefined}
      data-tauri-drag-region
    >
      <div className="topbar-left" data-tauri-drag-region>
        <img
          src={protocolUrl("/app-icon")}
          alt=""
          className="brand-icon"
          draggable={false}
          data-tauri-drag-region
        />
        <span className="brand-title" data-tauri-drag-region>
          Laterna Magica
        </span>
      </div>

      <nav className="topbar-tabs" aria-label="Primary">
        {TABS.map((item) => (
          <button
            key={item.id}
            type="button"
            className={`nav-tab ${tab === item.id ? "is-active" : ""}`}
            style={{ "--tab-rgb": item.rgb } as React.CSSProperties}
            onClick={() => onTabChange(item.id)}
          >
            <span style={{ opacity: tab === item.id ? 1 : 0.72, display: "flex", color: tab === item.id ? `rgb(${item.rgb})` : undefined }}>
              {tabIcon(item.id)}
            </span>
            <span>{t(item.key, item.fb)}</span>
          </button>
        ))}
      </nav>

      <div className="topbar-right" data-tauri-drag-region>
        {hasUpdate && (
          <button type="button" className="update-pill" onClick={onOpenUpdate}>
            <Download size={11.5} strokeWidth={2} />
            <span>
              {snapshot.appUpdate.phase === "ready"
                ? t("update.ready_badge", "Neustart")
                : snapshot.appUpdate.release?.tag_name ?? "Update"}
            </span>
          </button>
        )}

        {batchCount >= 2 ? (
          <button type="button" className="glass-export-btn" onClick={onSyncBatchClick}>
            <Copy size={12.5} strokeWidth={1.85} />
            <span>{t("batch.sync_n", `${batchCount} Bilder synchronisieren`, { count: batchCount })}</span>
          </button>
        ) : (
          <button
            type="button"
            className="glass-export-btn"
            disabled={!hasMedia || snapshot.exporting}
            onClick={onExportClick}
          >
            <Upload size={12.5} strokeWidth={1.85} />
            <span>
              {snapshot.exporting
                ? `${Math.round(snapshot.exportProgress * 100)}%`
                : t("export.action_short", "Exportieren")}
            </span>
          </button>
        )}

        <button
          type="button"
          className="topbar-icon-btn"
          onClick={onOpenSettings}
          title={t("ui.nav.settings", "Einstellungen")}
        >
          <Settings size={15} strokeWidth={1.75} />
        </button>

        {!isMac && (
          <div className="win-controls">
            <button type="button" className="win-btn" onClick={() => win.minimize()} title={t("ui.win.minimize", "Minimieren")}>
              <Minus size={13.5} strokeWidth={1.75} />
            </button>
            <button type="button" className="win-btn" onClick={() => win.toggleMaximize()} title={t("ui.win.maximize", "Maximieren")}>
              <Square size={10.5} strokeWidth={1.75} />
            </button>
            <button type="button" className="win-btn close" onClick={() => win.close()} title={t("common.close", "Schließen")}>
              <X size={14} strokeWidth={1.75} />
            </button>
          </div>
        )}
      </div>
    </header>
  );
}
