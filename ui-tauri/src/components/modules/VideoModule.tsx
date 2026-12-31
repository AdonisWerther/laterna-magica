import { useEffect, useState } from "react";
import { ChevronLeft, ChevronRight, Clapperboard, Dices } from "lucide-react";
import type { Translator } from "../../lib/i18n";
import type {
  AnalogVideoModel,
  DefectPolarity,
  LightLeakMotionMode,
  StudioRecipe,
  TapePreset,
  TapeSpeed,
  TemporalParams,
  UiSnapshot,
  VhsPhysPreset,
  VhsPhysStandard,
  VhsTubeKind,
} from "../../types";
import { ModuleAccordion, SegmentedBar, SliderRow, SubSection, ToggleRow } from "../Controls";

const RGB = "96, 134, 248";

const VHS_PRESETS: { value: VhsPhysPreset; label: string }[] = [
  { value: "pristine", label: "Pristine" },
  { value: "good", label: "Good" },
  { value: "worn", label: "Worn" },
  { value: "bad", label: "Bad" },
  { value: "ruined", label: "Ruined" },
  { value: "dry-caps", label: "Dry Caps" },
  { value: "dirty-heads", label: "Dirty Heads" },
  { value: "mistracked", label: "Mistracked" },
  { value: "stretched", label: "Stretched" },
  { value: "humid-attic", label: "Humid Attic" },
  { value: "phone-buzz", label: "Phone Buzz" },
  { value: "ham-radio", label: "Ham Radio" },
  { value: "am-station", label: "AM Station" },
  { value: "ground-loop", label: "Ground Loop" },
  { value: "magnet-screen", label: "Magnet Screen" },
  { value: "magnet-head", label: "Magnet Head" },
  { value: "dimmer", label: "Dimmer" },
];

const CAMERA_TUBES: { value: VhsTubeKind; label: string }[] = [
  { value: "off", label: "Off" },
  { value: "plumbicon", label: "Plumbicon" },
  { value: "plumbicon-bias", label: "Plumbicon (light bias)" },
  { value: "plumbicon-act", label: "Plumbicon ACT" },
  { value: "plumbicon-dbc", label: "Plumbicon DBC" },
  { value: "vidicon", label: "Vidicon" },
  { value: "newvicon", label: "Newvicon" },
  { value: "saticon", label: "Saticon" },
  { value: "chalnicon", label: "Chalnicon" },
];

const DYNAMIC_LEAK_MODES: { value: LightLeakMotionMode; label: string }[] = [
  { value: "door_seal_drift", label: "Drift" },
  { value: "reel_pulse", label: "Puls" },
  { value: "film_burn_flash", label: "Burn" },
  { value: "light_piping", label: "Piping" },
];

function randomSeed(): number {
  return Math.floor(Math.random() * 0x7fff_ffff) + 1;
}

interface VideoModuleProps {
  expanded: boolean;
  onToggleExpand: () => void;
  snapshot: UiSnapshot;
  onRecipeChange: (next: StudioRecipe, commit?: boolean) => void;
  onTemporalChange: (next: TemporalParams) => void;
  onUpdateVideoState: (patch: {
    frame?: number;
    trimIn?: number;
    trimOut?: number | null;
    previewMaxDim?: number;
  }) => void;
  onReset: () => void;
  t: Translator;
}

export function VideoModule({
  expanded,
  onToggleExpand,
  snapshot,
  onRecipeChange,
  onTemporalChange,
  onUpdateVideoState,
  onReset,
  t,
}: VideoModuleProps) {
  const recipe = snapshot.recipe;
  const av = recipe.analog_video;
  const v = snapshot.video;
  const temp = v.temporal;
  const ll = recipe.analog_defects.light_leaks;
  const isVideo = snapshot.mediaMode === "video";
  const [tomlDraft, setTomlDraft] = useState(av.vhs_phys.extra_toml ?? "");

  useEffect(() => {
    setTomlDraft(av.vhs_phys.extra_toml ?? "");
  }, [av.vhs_phys.extra_toml]);

  const activeFilmIsBw =
    recipe.film_active &&
    Boolean(snapshot.filmCatalog.find((f) => f.id === recipe.film_profile)?.is_bw);

  const totalFrames = v.info?.frame_count ?? 0;
  const fpsNum = v.info?.fps ? v.info.fps.num / Math.max(1, v.info.fps.den) : 0;

  const updateRecipe = (fn: (r: StudioRecipe) => void, commit = false) => {
    const next: StudioRecipe = structuredClone(recipe);
    fn(next);
    onRecipeChange(next, commit);
  };

  const updateTemp = (fn: (tm: TemporalParams) => void) => {
    const next: TemporalParams = structuredClone(temp);
    fn(next);
    onTemporalChange(next);
  };

  const commitToml = () => {
    if (tomlDraft !== av.vhs_phys.extra_toml) {
      updateRecipe((r) => { r.analog_video.vhs_phys.extra_toml = tomlDraft; }, true);
    }
  };

  return (
    <ModuleAccordion
      rgb={RGB}
      icon={<Clapperboard size={15} strokeWidth={1.9} />}
      label={t("mod.video_title", "Video & VHS")}
      expanded={expanded}
      onToggleExpand={onToggleExpand}
      active={av.enabled}
      onToggleActive={() => updateRecipe((r) => { r.analog_video.enabled = !r.analog_video.enabled; }, true)}
      onReset={onReset}
    >
      <ToggleRow
        label={t("video.enable_analog", "Analog-Video aktiv (Foto & Video)")}
        checked={av.enabled}
        onChange={(on) => updateRecipe((r) => { r.analog_video.enabled = on; }, true)}
      />

      <SegmentedBar<AnalogVideoModel>
        rgb={RGB}
        value={av.model}
        options={[
          { value: "vhs_phys", label: "VHS-Phys" },
          { value: "ntsc_rs", label: "ntsc-rs + CRT" },
        ]}
        onChange={(m) => updateRecipe((r) => { r.analog_video.model = m; r.analog_video.enabled = true; }, true)}
      />

      {av.model === "vhs_phys" ? (
        <>
          <div style={{ display: "flex", flexDirection: "column", gap: 3 }}>
            <span style={{ fontSize: 10.5, color: "var(--text-muted)" }}>{t("video.vhs_preset", "Zustand / Preset (17)")}</span>
            <select
              className="glass-select"
              value={av.vhs_phys.preset}
              onChange={(e) =>
                updateRecipe((r) => {
                  r.analog_video.vhs_phys.preset = e.target.value as VhsPhysPreset;
                  r.analog_video.enabled = true;
                }, true)
              }
            >
              {VHS_PRESETS.map((p) => (
                <option key={p.value} value={p.value}>{p.label}</option>
              ))}
            </select>
          </div>
          <SegmentedBar<VhsPhysStandard>
            rgb={RGB}
            value={av.vhs_phys.standard}
            options={[
              { value: "ntsc", label: "NTSC" },
              { value: "pal", label: "PAL" },
              { value: "pal60", label: "PAL-60" },
            ]}
            onChange={(std) => updateRecipe((r) => { r.analog_video.vhs_phys.standard = std; }, true)}
          />
          <div style={{ display: "flex", flexDirection: "column", gap: 3 }}>
            <span style={{ fontSize: 10.5, color: "var(--text-muted)" }}>{t("video.camera_tube", "Aufnahmeröhre (Camera Tube)")}</span>
            <select
              className="glass-select"
              value={av.vhs_phys.camera_tube}
              onChange={(e) =>
                updateRecipe((r) => {
                  r.analog_video.vhs_phys.camera_tube = e.target.value as VhsTubeKind;
                }, true)
              }
            >
              {CAMERA_TUBES.map((tb) => (
                <option key={tb.value} value={tb.value}>{tb.label}</option>
              ))}
            </select>
          </div>
          <div style={{ display: "flex", gap: 6, alignItems: "center" }}>
            <span style={{ fontSize: 10.5, color: "var(--text-muted)", flexShrink: 0 }}>Seed</span>
            <input
              type="number"
              className="search-input"
              style={{ paddingLeft: 8, width: 120 }}
              min={0}
              value={av.vhs_phys.seed}
              onChange={(e) => {
                const val = Math.max(0, parseInt(e.target.value || "0", 10) || 0);
                updateRecipe((r) => { r.analog_video.vhs_phys.seed = val; }, true);
              }}
            />
            <button
              type="button"
              className="mini-chip"
              title={t("defects.randomize", "Neu würfeln")}
              onClick={() => updateRecipe((r) => { r.analog_video.vhs_phys.seed = randomSeed(); }, true)}
            >
              <Dices size={12} />
            </button>
          </div>
          <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
              <span style={{ fontSize: 10.5, color: "var(--text-muted)" }}>{t("video.toml_overrides", "Experten TOML-Overrides")}</span>
              {tomlDraft !== av.vhs_phys.extra_toml && (
                <button type="button" className="mini-chip is-active" onClick={commitToml}>
                  {t("common.apply", "Anwenden")}
                </button>
              )}
            </div>
            <textarea
              className="code-textarea"
              placeholder={"[tape]\npasses = 2"}
              value={tomlDraft}
              onChange={(e) => setTomlDraft(e.target.value)}
              onBlur={commitToml}
            />
          </div>
        </>
      ) : (
        <>
          <ToggleRow
            label={t("video.ntsc_tape", "Magnetband-Simulation (ntsc-rs)")}
            checked={av.tape.enabled}
            small
            onChange={(on) => updateRecipe((r) => { r.analog_video.tape.enabled = on; r.analog_video.enabled = true; }, true)}
          />
          {av.tape.enabled && (
            <>
              <div className="chip-row">
                {(["clean", "vhs_good", "vhs_worn", "vhs_damaged"] as TapePreset[]).map((p) => (
                  <button
                    key={p}
                    type="button"
                    className={`mini-chip ${av.tape.preset === p ? "is-active" : ""}`}
                    onClick={() => updateRecipe((r) => { r.analog_video.tape.preset = p; r.analog_video.enabled = true; }, true)}
                  >
                    {p.replace("_", " ")}
                  </button>
                ))}
              </div>
              <SegmentedBar<TapeSpeed>
                rgb={RGB}
                value={av.tape.tape_speed}
                options={[
                  { value: "sp", label: "SP" },
                  { value: "lp", label: "LP" },
                  { value: "ep", label: "EP" },
                ]}
                onChange={(sp) => updateRecipe((r) => { r.analog_video.tape.tape_speed = sp; }, true)}
              />
              <SliderRow
                label={t("video.wear", "Verschleiß")}
                value={av.tape.wear}
                min={0}
                max={3.0}
                step={0.05}
                defaultValue={1.0}
                format={(x) => `${x.toFixed(2)}×`}
                onChange={(x) => updateRecipe((r) => { r.analog_video.tape.wear = x; })}
                onCommit={(x) => updateRecipe((r) => { r.analog_video.tape.wear = x; }, true)}
              />
              <div style={{ display: "flex", gap: 6, alignItems: "center" }}>
                <span style={{ fontSize: 10.5, color: "var(--text-muted)", flexShrink: 0 }}>Band-Seed</span>
                <input
                  type="number"
                  className="search-input"
                  style={{ paddingLeft: 8, width: 110 }}
                  min={0}
                  value={av.tape.seed}
                  onChange={(e) => {
                    const val = Math.max(0, parseInt(e.target.value || "0", 10) || 0);
                    updateRecipe((r) => { r.analog_video.tape.seed = val; }, true);
                  }}
                />
                <button
                  type="button"
                  className="mini-chip"
                  title={t("defects.randomize", "Neu würfeln")}
                  onClick={() => updateRecipe((r) => { r.analog_video.tape.seed = randomSeed(); }, true)}
                >
                  <Dices size={12} />
                </button>
              </div>
            </>
          )}

          <SubSection title={t("video.crt", "CRT-Röhre (9 Parameter)")} defaultOpen>
            <ToggleRow
              label={t("video.crt_enabled", "CRT aktiv")}
              checked={av.crt.enabled}
              small
              onChange={(on) => updateRecipe((r) => { r.analog_video.crt.enabled = on; }, true)}
            />
            <SliderRow label={t("video.crt_curvature", "Wölbung")} value={av.crt.curvature * 100} min={0} max={100} step={1} defaultValue={8} format={(x) => `${Math.round(x)}%`} onChange={(x) => updateRecipe((r) => { r.analog_video.crt.curvature = x / 100; })} onCommit={(x) => updateRecipe((r) => { r.analog_video.crt.curvature = x / 100; }, true)} />
            <SliderRow label="Scanlines" value={av.crt.scanline_strength * 100} min={0} max={100} step={1} defaultValue={15} format={(x) => `${Math.round(x)}%`} onChange={(x) => updateRecipe((r) => { r.analog_video.crt.scanline_strength = x / 100; })} onCommit={(x) => updateRecipe((r) => { r.analog_video.crt.scanline_strength = x / 100; }, true)} />
            <SliderRow label="Scanline-Anzahl" value={av.crt.scanline_count} min={60} max={1080} step={2} defaultValue={240} format={(x) => `${Math.round(x)}`} onChange={(x) => updateRecipe((r) => { r.analog_video.crt.scanline_count = x; })} onCommit={(x) => updateRecipe((r) => { r.analog_video.crt.scanline_count = x; }, true)} />
            <SliderRow label="Aperture Grille" value={av.crt.aperture_grille * 100} min={0} max={100} step={1} defaultValue={0} format={(x) => `${Math.round(x)}%`} onChange={(x) => updateRecipe((r) => { r.analog_video.crt.aperture_grille = x / 100; })} onCommit={(x) => updateRecipe((r) => { r.analog_video.crt.aperture_grille = x / 100; }, true)} />
            {av.crt.aperture_grille > 0.001 && (
              <SliderRow label="Triad-Spalten" value={av.crt.triad_columns} min={60} max={1280} step={4} defaultValue={240} format={(x) => `${Math.round(x)}`} onChange={(x) => updateRecipe((r) => { r.analog_video.crt.triad_columns = x; })} onCommit={(x) => updateRecipe((r) => { r.analog_video.crt.triad_columns = x; }, true)} />
            )}
            <SliderRow label="Bloom" value={av.crt.bloom * 100} min={0} max={100} step={1} defaultValue={15} format={(x) => `${Math.round(x)}%`} onChange={(x) => updateRecipe((r) => { r.analog_video.crt.bloom = x / 100; })} onCommit={(x) => updateRecipe((r) => { r.analog_video.crt.bloom = x / 100; }, true)} />
            <SliderRow label="Bloom-Radius" value={av.crt.bloom_radius} min={0.002} max={0.06} step={0.001} defaultValue={0.012} format={(x) => x.toFixed(3)} onChange={(x) => updateRecipe((r) => { r.analog_video.crt.bloom_radius = x; })} onCommit={(x) => updateRecipe((r) => { r.analog_video.crt.bloom_radius = x; }, true)} />
            <SliderRow label="CRT-Vignette" value={av.crt.vignette * 100} min={0} max={100} step={1} defaultValue={12} format={(x) => `${Math.round(x)}%`} onChange={(x) => updateRecipe((r) => { r.analog_video.crt.vignette = x / 100; })} onCommit={(x) => updateRecipe((r) => { r.analog_video.crt.vignette = x / 100; }, true)} />
            <SliderRow label="Phosphor-Nachl." value={av.crt.phosphor_persistence * 100} min={0} max={90} step={1} defaultValue={0} format={(x) => `${Math.round(x)}%`} onChange={(x) => updateRecipe((r) => { r.analog_video.crt.phosphor_persistence = x / 100; })} onCommit={(x) => updateRecipe((r) => { r.analog_video.crt.phosphor_persistence = x / 100; }, true)} />
          </SubSection>
        </>
      )}

      {/* Video-Only: Clip, Trim & Preview Resolution */}
      {isVideo && (
        <SubSection title={t("video.clip_section", "Clip, Trim & Vorschau")}>
          {v.info && (
            <div className="info-badge-row">
              <span className="info-badge">{v.info.width}×{v.info.height}</span>
              <span className="info-badge">{fpsNum.toFixed(2)} fps</span>
              {totalFrames > 0 && <span className="info-badge">{totalFrames} Frames</span>}
              {v.info.has_audio && <span className="info-badge">Audio</span>}
            </div>
          )}
          <div style={{ display: "flex", gap: 4 }}>
            <button type="button" className="mini-chip" title={t("video.prev_frame", "Vorheriges Frame")} onClick={() => onUpdateVideoState({ frame: Math.max(0, v.frame - 1) })}>
              <ChevronLeft size={12} />
            </button>
            <span className="mini-chip tabular" style={{ flex: 1, textAlign: "center" }}>F {v.frame}</span>
            <button type="button" className="mini-chip" title={t("video.next_frame", "Nächstes Frame")} onClick={() => onUpdateVideoState({ frame: totalFrames > 0 ? Math.min(totalFrames - 1, v.frame + 1) : v.frame + 1 })}>
              <ChevronRight size={12} />
            </button>
          </div>
          <div style={{ display: "flex", gap: 4 }}>
            <button type="button" className="mini-chip" style={{ flex: 1 }} onClick={() => onUpdateVideoState({ trimIn: v.frame })}>
              {t("video.set_in", "In setzen")}
            </button>
            <button type="button" className="mini-chip" style={{ flex: 1 }} onClick={() => onUpdateVideoState({ trimOut: Math.max(v.trimIn + 1, v.frame) })}>
              {t("video.set_out", "Out setzen")}
            </button>
            <button type="button" className="mini-chip" onClick={() => onUpdateVideoState({ trimIn: 0, trimOut: null })}>
              Reset
            </button>
          </div>
          {totalFrames > 1 && (
            <>
              <SliderRow label="Trim In" value={v.trimIn} min={0} max={totalFrames - 1} step={1} defaultValue={0} format={(x) => `F ${Math.round(x)}`} onChange={(x) => onUpdateVideoState({ trimIn: Math.round(x) })} />
              <SliderRow label="Trim Out" value={v.trimOut ?? totalFrames} min={1} max={totalFrames} step={1} defaultValue={totalFrames} format={(x) => `F ${Math.round(x)}`} onChange={(x) => onUpdateVideoState({ trimOut: Math.round(x) })} />
            </>
          )}
          <SliderRow
            label="Vorschau max. px"
            value={v.previewMaxDim}
            min={160}
            max={2560}
            step={32}
            defaultValue={960}
            format={(x) => `${Math.round(x)} px`}
            onChange={(x) => onUpdateVideoState({ previewMaxDim: Math.round(x) })}
          />
        </SubSection>
      )}

      {/* Video-Only: Temporal Physics (Dynamic Leaks, Grain Boil, Shutter, Breath, Weave) */}
      {isVideo && temp?.film_shutter && temp?.film_breath && temp?.gate_weave && temp?.film_damage && (
        <>
          <SubSection title={t("video.temporal", "Film-Bewegung, Korn & Dynamik")} defaultOpen>
            <ToggleRow
              label="Dynamische Lichtlecks"
              checked={ll.active && ll.motion_mode !== "static"}
              small
              onChange={(on) =>
                updateRecipe((r) => {
                  if (on) {
                    r.analog_defects.light_leaks.active = true;
                    if (r.analog_defects.light_leaks.motion_mode === "static") {
                      r.analog_defects.light_leaks.motion_mode = "door_seal_drift";
                    }
                  } else {
                    r.analog_defects.light_leaks.motion_mode = "static";
                  }
                }, true)
              }
            />
            {ll.active && ll.motion_mode !== "static" && (
              <>
                <div className="chip-row">
                  {DYNAMIC_LEAK_MODES.map((m) => (
                    <button
                      key={m.value}
                      type="button"
                      className={`mini-chip ${ll.motion_mode === m.value ? "is-active" : ""}`}
                      onClick={() => updateRecipe((r) => { r.analog_defects.light_leaks.motion_mode = m.value; }, true)}
                    >
                      {m.label}
                    </button>
                  ))}
                </div>
                <SliderRow
                  label="Leak-Speed"
                  value={ll.motion_speed}
                  min={0.1}
                  max={4.0}
                  step={0.05}
                  defaultValue={1.0}
                  format={(x) => `${x.toFixed(2)}×`}
                  onChange={(x) => updateRecipe((r) => { r.analog_defects.light_leaks.motion_speed = x; })}
                  onCommit={(x) => updateRecipe((r) => { r.analog_defects.light_leaks.motion_speed = x; }, true)}
                />
              </>
            )}

            <span className="rgb-group-label">Animiertes Korn & Verschluss</span>
            <ToggleRow
              label="Animiertes Korn (Boil)"
              checked={temp.animate_grain}
              small
              onChange={(on) => updateTemp((tm) => { tm.animate_grain = on; })}
            />
            {temp.animate_grain && (
              <SliderRow
                label="Korn-Hold-Frames"
                value={temp.grain_hold_frames}
                min={1}
                max={16}
                step={1}
                defaultValue={1}
                format={(x) => `${Math.round(x)} F`}
                onChange={(x) => updateTemp((tm) => { tm.grain_hold_frames = Math.round(x); })}
              />
            )}
            <ToggleRow
              label={t("video.shutter", "Verschlusswinkel")}
              checked={temp.film_shutter.enabled}
              small
              onChange={(on) => updateTemp((tm) => { tm.film_shutter.enabled = on; })}
            />
            {temp.film_shutter.enabled && (
              <SliderRow
                label="Shutter-Winkel"
                value={temp.film_shutter.angle_deg}
                min={0}
                max={360}
                step={5}
                defaultValue={180}
                format={(x) => `${Math.round(x)}°`}
                onChange={(x) => updateTemp((tm) => { tm.film_shutter.angle_deg = x; })}
              />
            )}

            <span className="rgb-group-label">Film Breath (Pumpen)</span>
            <ToggleRow
              label={t("video.breath", "Film Breath aktiv")}
              checked={temp.film_breath.enabled}
              small
              onChange={(on) => updateTemp((tm) => { tm.film_breath.enabled = on; })}
            />
            {temp.film_breath.enabled && (
              <>
                <SliderRow label="Impact" value={temp.film_breath.impact} min={0} max={100} step={1} defaultValue={100} format={(x) => `${Math.round(x)}%`} onChange={(x) => updateTemp((tm) => { tm.film_breath.impact = x; })} />
                <SliderRow label="Belichtung" value={temp.film_breath.exposure} min={0} max={100} step={1} defaultValue={10} format={(x) => `${Math.round(x)}%`} onChange={(x) => updateTemp((tm) => { tm.film_breath.exposure = x; })} />
                <SliderRow label="Kontrast" value={temp.film_breath.contrast} min={0} max={100} step={1} defaultValue={10} format={(x) => `${Math.round(x)}%`} onChange={(x) => updateTemp((tm) => { tm.film_breath.contrast = x; })} />
                <SliderRow label="Farbe" value={temp.film_breath.color} min={0} max={100} step={1} defaultValue={10} format={(x) => `${Math.round(x)}%`} onChange={(x) => updateTemp((tm) => { tm.film_breath.color = x; })} />
                <SliderRow label="Periode" value={temp.film_breath.period} min={1} max={120} step={1} defaultValue={12} format={(x) => `${Math.round(x)} F`} onChange={(x) => updateTemp((tm) => { tm.film_breath.period = Math.round(x); })} />
                <SliderRow label="Länge" value={temp.film_breath.length} min={1} max={600} step={1} defaultValue={60} format={(x) => `${Math.round(x)} F`} onChange={(x) => updateTemp((tm) => { tm.film_breath.length = Math.round(x); })} />
              </>
            )}

            <span className="rgb-group-label">Gate Weave (Bildstand-Unruhe)</span>
            <ToggleRow
              label={t("video.weave", "Gate Weave aktiv")}
              checked={temp.gate_weave.enabled}
              small
              onChange={(on) => updateTemp((tm) => { tm.gate_weave.enabled = on; })}
            />
            {temp.gate_weave.enabled && (
              <>
                <SliderRow label="Impact" value={temp.gate_weave.impact} min={0} max={100} step={1} defaultValue={100} format={(x) => `${Math.round(x)}%`} onChange={(x) => updateTemp((tm) => { tm.gate_weave.impact = x; })} />
                <ToggleRow label="Auto-Zoom (Ränder)" checked={temp.gate_weave.auto_zoom} small onChange={(on) => updateTemp((tm) => { tm.gate_weave.auto_zoom = on; })} />
                <SliderRow label="Skala" value={temp.gate_weave.scale} min={0} max={5} step={0.1} defaultValue={0} format={(x) => `${x.toFixed(1)}%`} onChange={(x) => updateTemp((tm) => { tm.gate_weave.scale = x; })} />
                <SliderRow label="Versatz X" value={temp.gate_weave.translate_x} min={0} max={5} step={0.1} defaultValue={0.3} format={(x) => `${x.toFixed(1)}%`} onChange={(x) => updateTemp((tm) => { tm.gate_weave.translate_x = x; })} />
                <SliderRow label="Versatz Y" value={temp.gate_weave.translate_y} min={0} max={5} step={0.1} defaultValue={0.3} format={(x) => `${x.toFixed(1)}%`} onChange={(x) => updateTemp((tm) => { tm.gate_weave.translate_y = x; })} />
                <SliderRow label="Rotation" value={temp.gate_weave.rotate_deg} min={0} max={5} step={0.1} defaultValue={0.2} format={(x) => `${x.toFixed(1)}°`} onChange={(x) => updateTemp((tm) => { tm.gate_weave.rotate_deg = x; })} />
                <SliderRow label="Periode" value={temp.gate_weave.period} min={1} max={120} step={1} defaultValue={8} format={(x) => `${Math.round(x)} F`} onChange={(x) => updateTemp((tm) => { tm.gate_weave.period = Math.round(x); })} />
                <SliderRow label="Länge" value={temp.gate_weave.length} min={1} max={600} step={1} defaultValue={60} format={(x) => `${Math.round(x)} F`} onChange={(x) => updateTemp((tm) => { tm.gate_weave.length = Math.round(x); })} />
              </>
            )}
          </SubSection>

          <SubSection title={t("video.damage_section", "Film-Schäden (Staub, Haare, Kratzer)")}>
            <ToggleRow
              label={t("video.damage", "Film-Schäden aktiv")}
              checked={temp.film_damage.enabled}
              small
              onChange={(on) => updateTemp((tm) => { tm.film_damage.enabled = on; })}
            />
            {temp.film_damage.enabled && (
              <>
                <SegmentedBar<DefectPolarity>
                  rgb={RGB}
                  value={temp.film_damage.polarity}
                  options={[
                    { value: "auto", label: t("defects.pol.auto", "Auto") },
                    { value: "bright", label: t("defects.pol.bright", "Hell") },
                    { value: "dark", label: t("defects.pol.dark", "Dunkel") },
                    { value: "mixed", label: t("defects.pol.mixed", "Gemischt") },
                  ]}
                  onChange={(pol) => updateTemp((tm) => { tm.film_damage.polarity = pol; })}
                />
                {activeFilmIsBw && (
                  <div className="info-badge-row">
                    <span className="info-badge">S/W-Film aktiv — Defekte werden monochromsicher gerendert</span>
                  </div>
                )}
                <SliderRow label="Deckkraft" value={temp.film_damage.opacity} min={0} max={100} step={1} defaultValue={100} format={(x) => `${Math.round(x)}%`} onChange={(x) => updateTemp((tm) => { tm.film_damage.opacity = x; })} />
                <SliderRow label="Gesamt-Menge" value={temp.film_damage.total_amount} min={-50} max={50} step={1} defaultValue={0} format={(x) => `${x >= 0 ? "+" : ""}${Math.round(x)}%`} onChange={(x) => updateTemp((tm) => { tm.film_damage.total_amount = x; })} />
                <SliderRow label="Farbigkeit" value={temp.film_damage.chromaticity} min={0} max={100} step={1} defaultValue={100} format={(x) => `${Math.round(x)}%`} onChange={(x) => updateTemp((tm) => { tm.film_damage.chromaticity = x; })} />
                <ToggleRow label="Film-Transport (Lebensdauer)" checked={temp.film_damage.transport.enabled} small onChange={(on) => updateTemp((tm) => { tm.film_damage.transport.enabled = on; })} />
                {temp.film_damage.transport.enabled ? (
                  <>
                    <SliderRow label="Kratzer-Dauer" value={temp.film_damage.transport.scratch_lifetime_frames} min={1} max={240} step={1} defaultValue={48} format={(x) => `${Math.round(x)} F`} onChange={(x) => updateTemp((tm) => { tm.film_damage.transport.scratch_lifetime_frames = Math.round(x); })} />
                    <SliderRow label="Staub-Dauer" value={temp.film_damage.transport.dust_lifetime_frames} min={1} max={24} step={1} defaultValue={2} format={(x) => `${Math.round(x)} F`} onChange={(x) => updateTemp((tm) => { tm.film_damage.transport.dust_lifetime_frames = Math.round(x); })} />
                  </>
                ) : (
                  <>
                    <SliderRow label="Periode" value={temp.film_damage.period} min={1} max={120} step={1} defaultValue={1} format={(x) => `${Math.round(x)} F`} onChange={(x) => updateTemp((tm) => { tm.film_damage.period = Math.round(x); })} />
                    <SliderRow label="Länge" value={temp.film_damage.length} min={1} max={600} step={1} defaultValue={120} format={(x) => `${Math.round(x)} F`} onChange={(x) => updateTemp((tm) => { tm.film_damage.length = Math.round(x); })} />
                    <ToggleRow label="Perioden-Jitter" checked={temp.film_damage.period_jitter} small onChange={(on) => updateTemp((tm) => { tm.film_damage.period_jitter = on; })} />
                    <ToggleRow label="Mengen-Jitter" checked={temp.film_damage.amount_jitter} small onChange={(on) => updateTemp((tm) => { tm.film_damage.amount_jitter = on; })} />
                    <ToggleRow label="Schäden einfrieren" checked={temp.film_damage.freeze} small onChange={(on) => updateTemp((tm) => { tm.film_damage.freeze = on; })} />
                  </>
                )}

                <span className="rgb-group-label">Staub / Haare / Kratzer Ebenen</span>
                {(
                  [
                    ["dust", "Staub"],
                    ["hairs", "Haare & Fussel"],
                    ["scratches", "Längskratzer"],
                  ] as const
                ).map(([key, label]) => {
                  const layer = temp.film_damage[key];
                  return (
                    <div key={key} style={{ display: "flex", flexDirection: "column", gap: 4 }}>
                      <ToggleRow label={label} checked={layer.enabled} small onChange={(on) => updateTemp((tm) => { tm.film_damage[key].enabled = on; })} />
                      {layer.enabled && (
                        <>
                          <SliderRow label={`${label} Menge`} value={layer.amount} min={0} max={100} step={1} defaultValue={35} format={(x) => `${Math.round(x)}%`} onChange={(x) => updateTemp((tm) => { tm.film_damage[key].amount = x; })} />
                          <SliderRow label={`${label} Skala`} value={layer.scale} min={0.2} max={3.0} step={0.05} defaultValue={1.0} format={(x) => `${x.toFixed(2)}×`} onChange={(x) => updateTemp((tm) => { tm.film_damage[key].scale = x; })} />
                          <SliderRow label={`${label} Deckkr.`} value={layer.opacity} min={0} max={100} step={1} defaultValue={100} format={(x) => `${Math.round(x)}%`} onChange={(x) => updateTemp((tm) => { tm.film_damage[key].opacity = x; })} />
                        </>
                      )}
                    </div>
                  );
                })}
              </>
            )}
          </SubSection>
        </>
      )}
    </ModuleAccordion>
  );
}
