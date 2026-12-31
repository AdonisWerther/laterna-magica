import type { Translator } from "../lib/i18n";

interface CloseConfirmModalProps {
  exporting: boolean;
  onSaveAndQuit: () => void;
  onDiscardAndQuit: () => void;
  onCancel: () => void;
  t: Translator;
}

export function CloseConfirmModal({
  exporting,
  onSaveAndQuit,
  onDiscardAndQuit,
  onCancel,
  t,
}: CloseConfirmModalProps) {
  return (
    <div className="modal-backdrop" onClick={onCancel}>
      <div className="glass-panel modal-card" style={{ width: 410 }} onClick={(e) => e.stopPropagation()}>
        <div className="modal-header">
          <span className="modal-title">
            {exporting ? t("close.exporting_title", "Export läuft noch") : t("close.unsaved_title", "Ungespeicherte Änderungen")}
          </span>
        </div>
        <div style={{ fontSize: 12.5, color: "var(--text-secondary)" }}>
          {exporting
            ? t("close.exporting_body", "Ein Export läuft gerade. Möchtest du wirklich beenden und den Vorgang abbrechen?")
            : t("close.unsaved_body", "Du hast ungespeicherte Änderungen. Möchtest du den aktuellen Look vor dem Schließen speichern?")}
        </div>
        <div style={{ display: "flex", justifyContent: "flex-end", gap: 8, marginTop: 6 }}>
          <button type="button" className="glass-chip" style={{ height: 30, padding: "0 12px", fontSize: 12 }} onClick={onCancel}>
            {t("common.cancel", "Abbrechen")}
          </button>
          <button
            type="button"
            className="glass-chip"
            style={{ height: 30, padding: "0 12px", fontSize: 12, borderColor: "rgba(228,92,92,0.55)", color: "#ffb8b8" }}
            onClick={onDiscardAndQuit}
          >
            {t("close.discard", "Verwerfen")}
          </button>
          {!exporting && (
            <button type="button" className="glass-export-btn" style={{ height: 30 }} onClick={onSaveAndQuit}>
              {t("close.save_quit", "Speichern & Beenden")}
            </button>
          )}
        </div>
      </div>
    </div>
  );
}
