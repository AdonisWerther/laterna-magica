import { Download, ExternalLink, RotateCw, X } from "lucide-react";
import type { Translator } from "../lib/i18n";
import type { AppUpdateStateDto } from "../types";

interface AppUpdateModalProps {
  update: AppUpdateStateDto;
  onDownload: () => void;
  onCancelDownload: () => void;
  onApplyRestart: () => void;
  onOpenRelease: (url: string) => void;
  onClose: () => void;
  t: Translator;
}

export function AppUpdateModal({
  update,
  onDownload,
  onCancelDownload,
  onApplyRestart,
  onOpenRelease,
  onClose,
  t,
}: AppUpdateModalProps) {
  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div className="glass-panel modal-card" style={{ width: 440 }} onClick={(e) => e.stopPropagation()}>
        <div className="modal-header">
          <span className="modal-title">
            {t("update.modal_title", "Laterna Magica Update")} {update.release?.tag_name ?? ""}
          </span>
          <button type="button" className="topbar-icon-btn" onClick={onClose}>
            <X size={15} />
          </button>
        </div>

        <div className="thin-scroll" style={{ fontSize: 12, color: "var(--text-secondary)", maxHeight: 200, whiteSpace: "pre-wrap" }}>
          {update.error ?? update.release?.body ?? t("update.ready_body", "Eine neue Version steht zum Download bereit.")}
        </div>

        {update.phase === "downloading" && (
          <div style={{ height: 5, borderRadius: 99, background: "rgba(255,255,255,0.1)", overflow: "hidden" }}>
            <div style={{ height: "100%", width: `${Math.round(update.progress * 100)}%`, background: "#e6a94a" }} />
          </div>
        )}

        <div style={{ display: "flex", justifyContent: "flex-end", gap: 8 }}>
          {update.release?.html_url && (
            <button type="button" className="glass-chip" style={{ height: 30, padding: "0 10px", fontSize: 11.5, display: "inline-flex", alignItems: "center", gap: 4 }} onClick={() => onOpenRelease(update.release!.html_url!)}>
              <ExternalLink size={12} /> GitHub
            </button>
          )}
          {update.phase === "downloading" && (
            <button type="button" className="glass-chip" style={{ height: 30, padding: "0 12px", fontSize: 12 }} onClick={onCancelDownload}>
              {t("common.cancel", "Abbrechen")}
            </button>
          )}
          {update.phase === "available" && (
            <button type="button" className="glass-export-btn" style={{ height: 30 }} onClick={onDownload}>
              <Download size={12.5} /> {t("update.download", "Herunterladen")}
            </button>
          )}
          {update.phase === "ready" && (
            <button type="button" className="glass-export-btn" style={{ height: 30 }} onClick={onApplyRestart}>
              <RotateCw size={12.5} /> {t("update.restart_now", "Installieren & Neustart")}
            </button>
          )}
        </div>
      </div>
    </div>
  );
}
