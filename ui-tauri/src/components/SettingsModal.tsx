import { Download, RefreshCw, RotateCcw, Upload, X } from "lucide-react";
import type { Translator } from "../lib/i18n";
import type { AppLanguage, GpuBackendPref, UiPrefs, UiSnapshot } from "../types";
import { SliderRow, ToggleRow } from "./Controls";

interface SettingsModalProps {
  version: string;
  snapshot: UiSnapshot;
  onClose: () => void;
  onLanguageChange: (l: AppLanguage) => void;
  onPrefsChange: (p: UiPrefs) => void;
  onCheckAppUpdate: () => void;
  onOpenUpdateModal: () => void;
  onCheckProfileUpdate: () => void;
  onInstallProfileUpdate: () => void;
  onRollbackProfiles: () => void;
  onResetProfiles: () => void;
  onImportProfile: (kind: "json" | "zip" | "dir") => void;
  t: Translator;
}

export function SettingsModal({
  version,
  snapshot,
  onClose,
  onLanguageChange,
  onPrefsChange,
  onCheckAppUpdate,
  onOpenUpdateModal,
  onCheckProfileUpdate,
  onInstallProfileUpdate,
  onRollbackProfiles,
  onResetProfiles,
  onImportProfile,
  t,
}: SettingsModalProps) {
  const prefs = snapshot.prefs;

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div className="glass-panel modal-card thin-scroll" onClick={(e) => e.stopPropagation()}>
        <div className="modal-header">
          <span className="modal-title">{t("ui.nav.settings", "Einstellungen")} · v{version}</span>
          <button type="button" className="topbar-icon-btn" onClick={onClose}>
            <X size={15} />
          </button>
        </div>

        <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
          <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
            <span style={{ fontSize: 11, color: "var(--text-muted)" }}>{t("settings.language", "Sprache")}</span>
            <select
              className="glass-select"
              value={prefs.language}
              onChange={(e) => onLanguageChange(e.target.value as AppLanguage)}
            >
              <option value="auto">System (Auto)</option>
              <option value="de">Deutsch</option>
              <option value="en">English</option>
              <option value="fr">Français</option>
              <option value="es">Español</option>
              <option value="it">Italiano</option>
            </select>
          </div>

          <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
            <span style={{ fontSize: 11, color: "var(--text-muted)" }}>
              {t("settings.gpu_backend", "GPU-Backend")} · <span style={{ color: "var(--text-secondary)" }}>{snapshot.activeGpuAdapter}</span>
            </span>
            <select
              className="glass-select"
              value={prefs.gpu_backend_pref ?? "auto"}
              onChange={(e) => onPrefsChange({ ...prefs, gpu_backend_pref: e.target.value as GpuBackendPref })}
            >
              <option value="auto">Auto</option>
              <option value="vulkan">Vulkan</option>
              <option value="dx12">DirectX 12</option>
              <option value="metal">Metal</option>
              <option value="cpu_only">CPU</option>
            </select>
          </div>

          <SliderRow
            label={t("settings.glass_opacity", "Glas-Deckkraft")}
            value={prefs.glass_opacity * 100}
            min={35}
            max={96}
            step={1}
            defaultValue={62}
            format={(v) => `${Math.round(v)}%`}
            rgb="230, 169, 74"
            onChange={(v) => onPrefsChange({ ...prefs, glass_opacity: v / 100 })}
          />

          <SliderRow
            label={t("settings.ambient", "Ambient-Hintergrund")}
            value={prefs.ambient_bg_opacity * 100}
            min={0}
            max={25}
            step={1}
            defaultValue={14}
            format={(v) => `${Math.round(v)}%`}
            rgb="230, 169, 74"
            onChange={(v) => onPrefsChange({ ...prefs, ambient_bg_opacity: v / 100 })}
          />
          <ToggleRow
            label={t("settings.auto_update", "Automatisch auf Updates prüfen")}
            checked={prefs.auto_check_app_updates}
            small
            rgb="230, 169, 74"
            onChange={(v) => onPrefsChange({ ...prefs, auto_check_app_updates: v })}
          />
        </div>

        <div style={{ borderTop: "1px solid rgba(255,255,255,0.08)", paddingTop: 12, display: "flex", flexDirection: "column", gap: 8 }}>
          <span style={{ fontSize: 12, fontWeight: 500 }}>{t("settings.app_update", "App-Updates (GitHub)")}</span>
          <div style={{ display: "flex", gap: 6, alignItems: "center" }}>
            <button type="button" className="glass-chip" style={{ height: 28, padding: "0 10px", fontSize: 11.5, display: "inline-flex", alignItems: "center", gap: 5 }} onClick={onCheckAppUpdate}>
              <RefreshCw size={12} /> {t("update.check", "Auf Updates prüfen")}
            </button>
            {(snapshot.appUpdate.phase === "available" || snapshot.appUpdate.phase === "ready") && (
              <button type="button" className="glass-export-btn" onClick={onOpenUpdateModal}>
                <Download size={12} /> {snapshot.appUpdate.phase === "ready" ? "Neustart" : "Herunterladen"}
              </button>
            )}
            <span style={{ fontSize: 11, color: "var(--text-muted)" }}>{snapshot.appUpdate.phase}</span>
          </div>
        </div>

        <div style={{ borderTop: "1px solid rgba(255,255,255,0.08)", paddingTop: 12, display: "flex", flexDirection: "column", gap: 8 }}>
          <span style={{ fontSize: 12, fontWeight: 500 }}>{t("settings.profiles", "Spektrafilm-Profile")}</span>
          <div className="chip-row">
            <button type="button" className="mini-chip" disabled={snapshot.updaterBusy} onClick={onCheckProfileUpdate}>
              <RefreshCw size={11} style={{ marginRight: 4, verticalAlign: -1 }} />
              {t("profiles.check", "Prüfen")}
            </button>
            {snapshot.updaterRemote && (
              <button type="button" className="mini-chip is-active" disabled={snapshot.updaterBusy} onClick={onInstallProfileUpdate}>
                <Download size={11} style={{ marginRight: 4, verticalAlign: -1 }} />
                {t("profiles.install", "Installieren")}
              </button>
            )}
            <button type="button" className="mini-chip" onClick={() => onImportProfile("json")}>
              <Upload size={11} style={{ marginRight: 3, verticalAlign: -1 }} /> JSON
            </button>
            <button type="button" className="mini-chip" onClick={() => onImportProfile("zip")}>
              ZIP
            </button>
            <button type="button" className="mini-chip" onClick={onRollbackProfiles}>
              <RotateCcw size={11} style={{ marginRight: 3, verticalAlign: -1 }} /> Rollback
            </button>
            <button type="button" className="mini-chip" onClick={onResetProfiles}>
              Reset
            </button>
          </div>
          {snapshot.updaterStatus && (
            <div style={{ fontSize: 11, color: "var(--text-secondary)" }}>{snapshot.updaterStatus}</div>
          )}
        </div>
      </div>
    </div>
  );
}
