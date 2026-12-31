import { useState } from "react";
import { RefreshCw, Save, Trash2, Upload, WandSparkles } from "lucide-react";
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
  onSavePreset: (name: string) => void;
  onJumpToLut: () => void;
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
  onSavePreset,
  onJumpToLut,
  onReset,
  t,
}: MatchModuleProps) {
  const [presetName, setPresetName] = useState("");
  const grade = snapshot.recipe.reference_grade;
  const ctrl = snapshot.referenceControls;
  const report = snapshot.referenceReport;
  const sig = report?.signature;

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

  const sharpnessLabel = sig
    ? sig.sharpness.sharpness_score < 0.35
      ? t("match.sharp_soft", "Weich")
      : sig.sharpness.sharpness_score < 0.65
      ? t("match.sharp_med", "Mittel")
      : t("match.sharp_sharp", "Scharf")
    : "";

  const grainLabel = sig
    ? sig.grain.grain_rms_luma >= 0.028
      ? t("match.grain_heavy", "Starkes Korn")
      : sig.grain.grain_rms_luma >= 0.012
      ? t("match.grain_med", "Mittleres Korn")
      : t("match.grain_fine", "Feines Korn")
    : "";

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
            <button type="button" className="mini-chip" style={{ width: 28, height: 28, display: "flex", alignItems: "center", justifyContent: "center", padding: 0 }} onClick={onRerun} title={t("match.rerun", "Neu analysieren")}>
              <RefreshCw size={12} />
            </button>
            <button type="button" className="mini-chip" style={{ width: 28, height: 28, display: "flex", alignItems: "center", justifyContent: "center", padding: 0 }} onClick={onClear} title={t("match.remove", "Entfernen")}>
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
              {sig?.reference_name ?? "Referenz"}
            </div>
            {report && (
              <div style={{ fontSize: 10, color: "var(--text-muted)" }}>
                {report.candidates.length} Matches · {report.elapsed_ms} ms
              </div>
            )}
          </div>
        </div>
      )}

      {/* Detected analog signature traits */}
      {sig && (
        <div className="info-badge-row">
          <span className="info-badge is-accent">{sig.color.is_monochrome ? t("film.cat_bw", "S/W") : t("match.color", "Farbe")}</span>
          <span className="info-badge">{t("match.sharpness_prefix", "Schärfe")}: {sharpnessLabel}</span>
          <span className="info-badge">{grainLabel}</span>
          {sig.halation.halation_detected && <span className="info-badge">{t("match.halation_found", "Halation erkannt")}</span>}
          {(sig.color.black_floor ?? 0) > 0.075 && <span className="info-badge">{t("match.lifted_blacks", "Gehobene Schatten")}</span>}
        </div>
      )}

      {/* Top candidates with print paper / direct scan subtitle */}
      {report && report.candidates.length > 0 && (
        <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
          {report.candidates.map((cand, i) => {
            const sel = snapshot.selectedMatchIndex === i;
            const sub = cand.scan_film ? "Direktscan" : cand.print_name ?? "Standard-Papier";
            return (
              <button
                key={`${cand.film_id}-${i}`}
                type="button"
                className={`mini-chip ${sel ? "is-active" : ""}`}
                style={{ display: "flex", justifyContent: "space-between", alignItems: "center", padding: "6px 8px", textAlign: "left", gap: 8 }}
                onClick={() => onApplyCandidate(i)}
              >
                <div style={{ minWidth: 0, flex: 1, display: "flex", flexDirection: "column", gap: 1 }}>
                  <span style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap", fontWeight: 500 }}>
                    #{cand.rank} {cand.film_name}
                  </span>
                  <span style={{ fontSize: 9.5, opacity: 0.65, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                    {sub}
                  </span>
                </div>
                <span className="tabular" style={{ fontSize: 10.5, opacity: 0.9, flexShrink: 0 }}>
                  {Math.round(cand.score_pct)}%
                </span>
              </button>
            );
          })}
        </div>
      )}

      <span className="rgb-group-label">{t("match.transfer_intensity", "Transfer-Intensität")}</span>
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
        label={t("match.apply_softness", "Schärfe / Weichheit")}
        checked={ctrl.apply_softness}
        small
        onChange={(v) => onUpdateControls({ ...ctrl, apply_softness: v })}
      />
      {ctrl.apply_softness && (
        <SliderRow
          label={t("match.softness_amount", "Weichheit-Anteil")}
          value={ctrl.softness_amount * 100}
          min={0}
          max={150}
          step={1}
          defaultValue={100}
          format={(v) => `${Math.round(v)}%`}
          onChange={(v) => onUpdateControls({ ...ctrl, softness_amount: v / 100 })}
        />
      )}

      <ToggleRow
        label={t("match.apply_grain", "Korn & Halation")}
        checked={ctrl.apply_grain_halation}
        small
        onChange={(v) => onUpdateControls({ ...ctrl, apply_grain_halation: v })}
      />
      {ctrl.apply_grain_halation && (
        <SliderRow
          label={t("match.grain_amount", "Korn/Hal.-Anteil")}
          value={ctrl.grain_halation_amount * 100}
          min={0}
          max={150}
          step={1}
          defaultValue={100}
          format={(v) => `${Math.round(v)}%`}
          onChange={(v) => onUpdateControls({ ...ctrl, grain_halation_amount: v / 100 })}
        />
      )}

      {(report || grade.active) && (
        <div style={{ display: "flex", flexDirection: "column", gap: 5, borderTop: "1px solid rgba(255,255,255,0.08)", paddingTop: 6 }}>
          <div style={{ display: "flex", gap: 5 }}>
            <input
              type="text"
              className="search-input"
              style={{ paddingLeft: 8 }}
              placeholder="Look-Preset Name…"
              value={presetName}
              onChange={(e) => setPresetName(e.target.value)}
            />
            <button
              type="button"
              className="mini-chip is-active"
              style={{ display: "flex", alignItems: "center", gap: 4, flexShrink: 0 }}
              onClick={() => {
                onSavePreset(presetName || sig?.reference_name || "Match Look");
                setPresetName("");
              }}
            >
              <Save size={11} /> Preset
            </button>
          </div>
          <div style={{ display: "flex", gap: 5 }}>
            <button type="button" className="mini-chip" style={{ flex: 1 }} onClick={onJumpToLut}>
              {t("match.export_lut", "Als LUT exportieren…")}
            </button>
            {grade.active && (
              <button type="button" className="mini-chip" style={{ flex: 0.7 }} onClick={onToggleGrade}>
                {t("match.grade_off", "Grade aus")}
              </button>
            )}
          </div>
        </div>
      )}
    </ModuleAccordion>
  );
}
