import { RefreshCw, Trash2, Upload, WandSparkles } from "lucide-react";
import { protocolUrl } from "../../lib/tauri";
import type { Translator } from "../../lib/i18n";
import type { ReferenceTransferControls, UiSnapshot } from "../../types";
import { ModuleAccordion, SliderRow, ToggleRow } from "../Controls";

const RGB = "142, 214, 72";

interface MatchModuleProps {
  expanded: boolean;
  onToggleExpand: () => void;
  snapshot: UiSnapshot;
  onLoadRef: () => void;
  onRerun: () => void;
  onClear: () => void;
  onApplyCandidate: (idx: number) => void;
  onUpdateControls: (c: ReferenceTransferControls) => void;
  onToggleGrade: () => void;
  onReset: () => void;
  t: Translator;
}

export function MatchModule({
  expanded,
  onToggleExpand,
  snapshot,
  onLoadRef,
  onRerun,
  onClear,
  onApplyCandidate,
  onUpdateControls,
  onToggleGrade,
  onReset,
  t,
}: MatchModuleProps) {
  const grade = snapshot.recipe.reference_grade;
  const ctrl = snapshot.referenceControls;

  // sheet3: collapsed Analog Match row displays mini ref thumb + "{name} aktiv"
  const collapsedSub =
    !expanded && (grade.active || snapshot.selectedMatchIndex !== null)
      ? `${snapshot.activeFilmName} ${t("match.active_short", "aktiv")}`
      : undefined;

  const collapsedRight =
    !expanded && snapshot.refThumbGen > 0 ? (
      <img
        src={protocolUrl("/ref-thumb", snapshot.refThumbGen)}
        alt=""
        style={{
          width: 28,
          height: 22,
          objectFit: "cover",
          borderRadius: 4,
          border: "1px solid rgba(255,255,255,0.22)",
        }}
      />
    ) : undefined;

  return (
    <ModuleAccordion
      rgb={RGB}
      icon={<WandSparkles size={15} strokeWidth={1.9} />}
      label={t("mod.match_title", "Analog Match")}
      expanded={expanded}
      onToggleExpand={onToggleExpand}
      active={grade.active}
      onToggleActive={onToggleGrade}
      onReset={onReset}
      collapsedSub={collapsedSub}
      collapsedRight={collapsedRight}
    >
      <div style={{ display: "flex", gap: 6 }}>
        <button type="button" className="mini-chip is-active" style={{ flex: 1, display: "flex", alignItems: "center", justifyContent: "center", gap: 5, height: 28 }} onClick={onLoadRef}>
          <Upload size={12} />
          <span>{snapshot.referenceBusy ? t("match.analyzing", "Analysiere…") : t("match.load_ref", "Referenzfoto laden…")}</span>
        </button>
        {snapshot.referencePath && (
          <>
            <button type="button" className="mini-chip" style={{ width: 28, height: 28, display: "flex", alignItems: "center", justifyContent: "center", padding: 0 }} onClick={onRerun} title="Neu analysieren">
              <RefreshCw size={12} />
            </button>
            <button type="button" className="mini-chip" style={{ width: 28, height: 28, display: "flex", alignItems: "center", justifyContent: "center", padding: 0 }} onClick={onClear} title="Entfernen">
              <Trash2 size={12} />
            </button>
          </>
        )}
      </div>

      {snapshot.refThumbGen > 0 && (
        <div style={{ display: "flex", gap: 8, alignItems: "center", padding: 6, borderRadius: 7, background: "rgba(0,0,0,0.25)", border: "1px solid rgba(255,255,255,0.08)" }}>
          <img
            src={protocolUrl("/ref-thumb", snapshot.refThumbGen)}
            alt="Reference"
            style={{ width: 54, height: 36, objectFit: "cover", borderRadius: 4 }}
          />
          <div style={{ minWidth: 0, flex: 1 }}>
            <div style={{ fontSize: 11, fontWeight: 500, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
              {snapshot.referenceReport?.signature.reference_name ?? "Referenz"}
            </div>
            {snapshot.referenceReport && (
              <div style={{ fontSize: 10, color: "var(--text-muted)" }}>
                {snapshot.referenceReport.candidates.length} Matches · {snapshot.referenceReport.elapsed_ms} ms
              </div>
            )}
          </div>
        </div>
      )}

      {snapshot.referenceReport && snapshot.referenceReport.candidates.length > 0 && (
        <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
          {snapshot.referenceReport.candidates.map((cand, i) => {
            const sel = snapshot.selectedMatchIndex === i;
            return (
              <button
                key={`${cand.film_id}-${i}`}
                type="button"
                className={`mini-chip ${sel ? "is-active" : ""}`}
                style={{ display: "flex", justifyContent: "space-between", alignItems: "center", padding: "6px 8px", textAlign: "left" }}
                onClick={() => onApplyCandidate(i)}
              >
                <span style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                  #{cand.rank} {cand.film_name}
                </span>
                <span className="tabular" style={{ fontSize: 10.5, opacity: 0.88 }}>
                  {Math.round(cand.score_pct)}%
                </span>
              </button>
            );
          })}
        </div>
      )}

      <SliderRow
        label={t("match.color_fidelity", "Farbtreue")}
        value={ctrl.color_fidelity * 100}
        min={0}
        max={100}
        step={1}
        defaultValue={45}
        format={(v) => `${Math.round(v)}%`}
        onChange={(v) => onUpdateControls({ ...ctrl, color_fidelity: v / 100 })}
      />
      <ToggleRow
        label={t("match.apply_softness", "Schärfe übernehmen")}
        checked={ctrl.apply_softness}
        small
        onChange={(v) => onUpdateControls({ ...ctrl, apply_softness: v })}
      />
      <ToggleRow
        label={t("match.apply_grain", "Korn & Halation")}
        checked={ctrl.apply_grain_halation}
        small
        onChange={(v) => onUpdateControls({ ...ctrl, apply_grain_halation: v })}
      />
    </ModuleAccordion>
  );
}
