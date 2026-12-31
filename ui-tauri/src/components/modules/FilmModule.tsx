import { useEffect, useMemo, useState } from "react";
import { Film, Search } from "lucide-react";
import { protocolUrl } from "../../lib/tauri";
import type { Translator } from "../../lib/i18n";
import {
  profileCategory,
  type FilmFormatPreset,
  type StarterLook,
  type StudioRecipe,
  type ToningPreset,
  type UiSnapshot,
} from "../../types";
import { ModuleAccordion, SliderRow, SubSection, ToggleRow } from "../Controls";

const RGB = "240, 88, 88";

const CATEGORIES: { id: string; label: string; fb: string }[] = [
  { id: "all", label: "film.cat_all", fb: "Alle" },
  { id: "color_negative", label: "film.cat_negative", fb: "Negativ" },
  { id: "slide", label: "film.cat_slide", fb: "Dia" },
  { id: "cinema", label: "film.cat_cinema", fb: "Kino" },
  { id: "bw", label: "film.cat_bw", fb: "S/W" },
];

const METERING_METHODS: { value: string; key: string; fb: string }[] = [
  { value: "center_weighted", key: "film.meter.center", fb: "Mittenbetont" },
  { value: "matrix", key: "film.meter.matrix", fb: "Matrix" },
  { value: "multi_zone", key: "film.meter.multi", fb: "Mehrfeld (Multi-Zone)" },
  { value: "highlight_weighted", key: "film.meter.highlight", fb: "Lichterbetont" },
  { value: "partial", key: "film.meter.partial", fb: "Selektiv (Partial)" },
  { value: "median", key: "film.meter.median", fb: "Median" },
  { value: "average", key: "film.meter.average", fb: "Integral (Average)" },
];

const ENLARGER_ILLUMINANTS: { value: string; key: string; fb: string }[] = [
  { value: "TH-KG3", key: "film.illum.th_kg3", fb: "TH-KG3 (Halogen + Wärmeschutz)" },
  { value: "D50", key: "film.illum.d50", fb: "D50 (Grafik / Tageslicht warm)" },
  { value: "D55", key: "film.illum.d55", fb: "D55 (Tageslicht neutral)" },
  { value: "D65", key: "film.illum.d65", fb: "D65 (Normlicht kühl)" },
];

const DIFFUSION_FAMILIES = [
  { value: "black_pro_mist", label: "Black Pro-Mist" },
  { value: "pro_mist", label: "Pro-Mist" },
  { value: "glimmerglass", label: "Glimmerglass" },
  { value: "cinebloom", label: "CineBloom" },
];

interface FilmModuleProps {
  expanded: boolean;
  onToggleExpand: () => void;
  snapshot: UiSnapshot;
  filmFormats: FilmFormatPreset[];
  starterLooks: StarterLook[];
  toningPresets: ToningPreset[];
  onSelectFilm: (id: string) => void;
  onCategoryPriority: (cat: string) => void;
  onRequestPresetThumbs: (kind: "paper" | "scanner" | "leak" | "scratch" | "texture") => void;
  onRecipeChange: (next: StudioRecipe, commit?: boolean) => void;
  onReset: () => void;
  onApplyStarterLook: (id: string) => void;
  onLoadPreset: (id: string) => void;
  onSavePreset: (name: string) => void;
  onClearRefGrade: () => void;
  t: Translator;
}

export function FilmModule({
  expanded,
  onToggleExpand,
  snapshot,
  filmFormats,
  starterLooks,
  toningPresets,
  onSelectFilm,
  onCategoryPriority,
  onRequestPresetThumbs,
  onRecipeChange,
  onReset,
  onApplyStarterLook,
  onLoadPreset,
  onSavePreset,
  onClearRefGrade,
  t,
}: FilmModuleProps) {
  const [cat, setCat] = useState("all");
  const [query, setQuery] = useState("");
  const [paperQuery, setPaperQuery] = useState("");
  const [darkroomOpen, setDarkroomOpen] = useState(false);
  const [showApprox, setShowApprox] = useState(true);
  const [presetName, setPresetName] = useState("");

  useEffect(() => {
    if (darkroomOpen && snapshot.activeSessionId !== null) {
      onRequestPresetThumbs("paper");
    }
  }, [darkroomOpen, snapshot.activeSessionId, onRequestPresetThumbs]);

  const recipe = snapshot.recipe;
  const activeThumbGen = snapshot.filmThumbGens[recipe.film_profile];

  const activeFilm = useMemo(
    () => snapshot.filmCatalog.find((f) => f.id === recipe.film_profile) ?? null,
    [snapshot.filmCatalog, recipe.film_profile]
  );

  const activePrint = useMemo(
    () => (recipe.print_profile ? snapshot.printCatalog.find((p) => p.id === recipe.print_profile) ?? null : null),
    [snapshot.printCatalog, recipe.print_profile]
  );

  const filteredPapers = useMemo(() => {
    const pq = paperQuery.trim().toLowerCase();
    return snapshot.printCatalog.filter(
      (p) => !pq || p.display_name.toLowerCase().includes(pq) || p.id.toLowerCase().includes(pq)
    );
  }, [snapshot.printCatalog, paperQuery]);

  const FLAGSHIP_ORDER = useMemo(
    () => [
      "kodak_portra_400",
      "fujifilm_reala_100",
      "cinestill_800t",
      "fujifilm_velvia_50",
      "kodak_trix_400",
      "kodak_gold_200",
      "kodak_ektar_100",
      "fujifilm_provia_100f",
      "ilford_hp5_plus",
      "kodak_portra_800",
      "kodak_portra_160",
    ],
    []
  );

  const filteredFilms = useMemo(() => {
    const q = query.trim().toLowerCase();
    const list = snapshot.filmCatalog.filter((f) => {
      if (!showApprox && f.is_approximate) return false;
      if (cat !== "all" && profileCategory(f) !== cat) return false;
      if (q && !f.display_name.toLowerCase().includes(q) && !f.id.toLowerCase().includes(q)) return false;
      return true;
    });
    return [...list].sort((a, b) => {
      const ia = FLAGSHIP_ORDER.indexOf(a.id);
      const ib = FLAGSHIP_ORDER.indexOf(b.id);
      if (ia !== -1 || ib !== -1) {
        return (ia === -1 ? 999 : ia) - (ib === -1 ? 999 : ib);
      }
      return a.display_name.localeCompare(b.display_name);
    });
  }, [snapshot.filmCatalog, cat, query, showApprox, FLAGSHIP_ORDER]);

  const updateRecipe = (fn: (r: StudioRecipe) => void, commit = false) => {
    const next: StudioRecipe = structuredClone(recipe);
    fn(next);
    onRecipeChange(next, commit);
  };

  const enl = recipe.runtime.enlarger;
  const ediff = enl.diffusion_filter ?? {
    active: false,
    filter_family: "black_pro_mist",
    strength: 0.5,
    spatial_scale: 1.0,
    halo_warmth: 0.0,
    core_intensity: 1.0,
    core_size: 1.0,
    halo_intensity: 1.0,
    halo_size: 1.0,
    bloom_intensity: 1.0,
    bloom_size: 1.0,
  };
  const morph = recipe.runtime.print_render.density_curves_morph;
  const dir = recipe.runtime.film_render.dir_couplers;
  const dirSameRgb = dir.gamma_samelayer_rgb ?? [0.341, 0.324, 0.273];

  const collapsedPreview = !expanded && recipe.film_active ? (
    <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
      {activeThumbGen !== undefined && (
        <img
          src={protocolUrl(`/film-thumb/${recipe.film_profile}`, activeThumbGen)}
          alt=""
          style={{ width: 26, height: 18, objectFit: "cover", borderRadius: 3, border: "1px solid rgba(255,255,255,0.2)" }}
        />
      )}
      <span style={{ fontSize: 11, color: "rgba(255,232,188,0.82)", maxWidth: 96, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
        {snapshot.activeFilmName}
      </span>
    </div>
  ) : undefined;

  return (
    <ModuleAccordion
      rgb={RGB}
      icon={<Film size={15} strokeWidth={1.9} />}
      label={t("mod.film_title", "Film & Emulsion")}
      expanded={expanded}
      onToggleExpand={onToggleExpand}
      active={recipe.film_active}
      onToggleActive={() => updateRecipe((r) => { r.film_active = !r.film_active; }, true)}
      onReset={onReset}
      collapsedRight={collapsedPreview}
    >
      {/* Active Reference Grade banner */}
      {recipe.reference_grade.active && (
        <div className="active-banner">
          <span style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
            {t("film.ref_grade", "Referenz-Grade")}: {recipe.reference_grade.reference_name || "Match"}
          </span>
          <button type="button" className="mini-chip" onClick={onClearRefGrade}>
            {t("common.off", "Aus")}
          </button>
        </div>
      )}

      {/* Category underline tabs */}
      <div className="cat-tabs">
        {CATEGORIES.map((c, idx) => (
          <div key={c.id} className="cat-tab-wrap">
            {idx > 0 && <span className="cat-sep" />}
            <button
              type="button"
              className={`cat-tab ${cat === c.id ? "is-active" : ""}`}
              onClick={() => {
                setCat(c.id);
                onCategoryPriority(c.id);
              }}
            >
              {t(c.label, c.fb)}
            </button>
          </div>
        ))}
      </div>

      {/* Compact search + [≈] approximate toggle */}
      <div className="search-row">
        <div className="search-input-wrap">
          <Search size={12.5} className="search-input-icon" />
          <input
            type="search"
            className="search-input"
            placeholder={t("film.search_placeholder", "Film suchen…")}
            value={query}
            onChange={(e) => setQuery(e.target.value)}
          />
        </div>
        <button
          type="button"
          className={`mini-chip ${showApprox ? "is-active" : ""}`}
          style={{ height: 25, padding: "0 7px", fontSize: 11.5 }}
          onClick={() => setShowApprox(!showApprox)}
          title={t("film.show_approx", "Approximierte Profile anzeigen")}
        >
          ≈
        </button>
      </div>

      {/* 3-column live film preview tiles */}
      <div className="film-grid thin-scroll">
        <button
          type="button"
          className={`film-tile ${!recipe.film_active ? "is-active" : ""}`}
          onClick={() => onSelectFilm("none")}
        >
          <div className="film-tile-thumb">
            {snapshot.filmThumbOrigGen > 0 ? (
              <img src={protocolUrl("/film-thumb-orig", snapshot.filmThumbOrigGen)} alt="Original" loading="lazy" />
            ) : (
              <div style={{ width: "100%", height: "100%", background: "rgba(255,255,255,0.04)" }} />
            )}
          </div>
          <span className="film-tile-name">{t("film.original", "Original")}</span>
        </button>

        {filteredFilms.map((film) => {
          const isActive = recipe.film_active && recipe.film_profile === film.id;
          const tg = snapshot.filmThumbGens[film.id];
          return (
            <button
              key={film.id}
              type="button"
              className={`film-tile ${isActive ? "is-active" : ""}`}
              onClick={() => onSelectFilm(film.id)}
              title={film.display_name}
            >
              <div className="film-tile-thumb">
                {tg !== undefined ? (
                  <img src={protocolUrl(`/film-thumb/${film.id}`, tg)} alt={film.display_name} loading="lazy" />
                ) : snapshot.filmThumbOrigGen > 0 ? (
                  <img
                    src={protocolUrl("/film-thumb-orig", snapshot.filmThumbOrigGen)}
                    alt=""
                    style={{ opacity: 0.45, filter: film.is_bw ? "grayscale(1)" : undefined }}
                  />
                ) : null}
                {film.is_approximate && <span className="approx-dot">≈</span>}
              </div>
              <span className="film-tile-name">
                {film.display_name
                  .replace(/^(Kodak|Fujifilm|Fuji|Ilford|Agfa|Lomography|Fomapan)\s+/i, "")
                  .replace(/\s*\([^)]*\)/g, "")
                  .trim()}
              </span>
            </button>
          );
        })}
      </div>

      {/* Active film stock technical badges */}
      {recipe.film_active && activeFilm && (
        <div className="info-badge-row">
          <span className="info-badge is-accent">{activeFilm.display_name}</span>
          {activeFilm.is_positive && <span className="info-badge">{t("film.badge_slide", "Dia / Positiv")}</span>}
          {activeFilm.is_bw && <span className="info-badge">{t("film.badge_bw", "S/W Emulsion")}</span>}
          {activeFilm.antihalation && activeFilm.antihalation !== "unknown" && (
            <span className="info-badge">AH: {activeFilm.antihalation}</span>
          )}
          {activeFilm.is_approximate && <span className="info-badge">≈ {t("film.badge_approx", "Approximiert")}</span>}
        </div>
      )}

      {/* B&W Development Time selector */}
      {recipe.film_active && activeFilm && activeFilm.development_times.length > 0 && (
        <div style={{ display: "flex", flexDirection: "column", gap: 3 }}>
          <span style={{ fontSize: 10.5, color: "var(--text-muted)" }}>
            {t("film.dev_time", "S/W-Entwicklungszeit")}
          </span>
          <select
            className="glass-select"
            value={recipe.runtime.film_render.development_time ?? ""}
            onChange={(e) => {
              const raw = e.target.value;
              updateRecipe((r) => {
                r.runtime.film_render.development_time = raw === "" ? null : parseFloat(raw);
              }, true);
            }}
          >
            <option value="">{t("film.dev_default", "Standard (Mitte)")}</option>
            {activeFilm.development_times.map((dt) => (
              <option key={dt} value={dt}>
                {dt} min
              </option>
            ))}
          </select>
        </div>
      )}

      {/* Full Camera Exposure, Metering & Push/Pull */}
      <div style={{ display: "flex", flexDirection: "column", gap: 6, marginTop: 2 }}>
        <SliderRow
          label={t("film.exposure", "Belichtung (EV)")}
          value={recipe.runtime.camera.exposure_compensation_ev}
          min={-4.0}
          max={4.0}
          step={0.05}
          defaultValue={0}
          format={(v) => `${v >= 0 ? "+" : ""}${v.toFixed(2)} EV`}
          onChange={(v) => updateRecipe((r) => { r.runtime.camera.exposure_compensation_ev = v; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.camera.exposure_compensation_ev = v; }, true)}
        />
        <ToggleRow
          label={t("film.auto_exposure", "Kamera-Belichtungsmesser (Auto-EV)")}
          checked={recipe.runtime.camera.auto_exposure}
          small
          onChange={(v) => updateRecipe((r) => { r.runtime.camera.auto_exposure = v; }, true)}
        />
        {recipe.runtime.camera.auto_exposure && (
          <select
            className="glass-select"
            value={recipe.runtime.camera.auto_exposure_method}
            onChange={(e) =>
              updateRecipe((r) => { r.runtime.camera.auto_exposure_method = e.target.value; }, true)
            }
          >
            {METERING_METHODS.map((m) => (
              <option key={m.value} value={m.value}>{t("film.meter_prefix", "Messmethode")}: {t(m.key, m.fb)}</option>
            ))}
          </select>
        )}
        <SliderRow
          label={t("film.push_pull", "Push / Pull (Gamma)")}
          value={recipe.runtime.film_render.density_curve_gamma}
          min={0.5}
          max={1.8}
          step={0.01}
          defaultValue={1.0}
          format={(v) => `${v.toFixed(2)}×`}
          onChange={(v) => updateRecipe((r) => { r.runtime.film_render.density_curve_gamma = v; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.film_render.density_curve_gamma = v; }, true)}
        />

        {/* Physical Film Formats: quick pills + exact mm slider */}
        <span className="rgb-group-label">{t("film.format", "Filmformat (mm)")}</span>
        {filmFormats.length > 0 && (
          <div className="chip-row">
            {filmFormats.map((p) => {
              const isAct = Math.abs(p.width_mm - recipe.runtime.camera.film_format_mm) < 0.6;
              return (
                <button
                  key={p.id}
                  type="button"
                  className={`mini-chip ${isAct ? "is-active" : ""}`}
                  title={t(`catalog.format.${p.id}.desc`, p.description)}
                  onClick={() =>
                    updateRecipe((r) => {
                      r.runtime.camera.film_format_mm = p.width_mm;
                      if (p.recommended_lens_blur_um > 0) {
                        r.runtime.camera.lens_blur_um = p.recommended_lens_blur_um;
                      }
                      if (p.width_mm <= 18) {
                        r.runtime.scanner.unsharp_mask = [0.55, 0.25];
                      }
                    }, true)
                  }
                >
                  {t(`catalog.format.${p.id}.short`, p.short_label)}
                </button>
              );
            })}
          </div>
        )}
        <SliderRow
          label={t("film.format_mm", "Bildbreite")}
          value={recipe.runtime.camera.film_format_mm}
          min={4.5}
          max={240.0}
          step={0.5}
          defaultValue={35.0}
          format={(v) => `${v.toFixed(1)} mm`}
          onChange={(v) => updateRecipe((r) => { r.runtime.camera.film_format_mm = v; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.camera.film_format_mm = v; }, true)}
        />
      </div>

      {/* 1. Dunkelkammer, Vergrößerer & Fotopapier */}
      <SubSection
        title={t("film.section_darkroom", "Dunkelkammer, Vergrößerer & Fotopapier")}
        onOpenChange={setDarkroomOpen}
      >
        {activeFilm?.is_positive ? (
          <ToggleRow
            label={t("film.force_print_pos", "Dia auf Fotopapier vergrößern")}
            checked={recipe.force_print_positive}
            small
            onChange={(v) => updateRecipe((r) => { r.force_print_positive = v; if (v) r.scan_film = false; }, true)}
          />
        ) : (
          <>
            <ToggleRow
              label={t("film.direct_scan", "Direktscan (Film ohne Papier)")}
              checked={recipe.scan_film}
              small
              onChange={(v) =>
                updateRecipe((r) => {
                  r.scan_film = v;
                  if (v) r.direct_negative_scan = false;
                }, true)
              }
            />
            <ToggleRow
              label={t("film.direct_neg_scan", "Negativ-Scan direkt invertieren")}
              checked={recipe.direct_negative_scan}
              small
              onChange={(v) =>
                updateRecipe((r) => {
                  r.direct_negative_scan = v;
                  if (v) r.scan_film = false;
                }, true)
              }
            />
          </>
        )}

        <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
          <span style={{ fontSize: 10.5, color: "var(--text-muted)" }}>{t("film.paper_profile", "Fotopapier")}</span>
          <div className="search-input-wrap">
            <Search size={12} className="search-input-icon" />
            <input
              type="search"
              className="search-input"
              placeholder={t("film.paper_default", "Automatisch (Empfohlen)")}
              value={paperQuery}
              onChange={(e) => setPaperQuery(e.target.value)}
            />
          </div>
          <div className="film-grid thin-scroll" style={{ maxHeight: 132 }}>
            <button
              type="button"
              className={`film-tile ${!recipe.print_profile ? "is-active" : ""}`}
              onClick={() => updateRecipe((r) => { r.print_profile = null; }, true)}
              title={t("film.paper_default", "Automatisch (Empfohlen)")}
            >
              <div className="film-tile-thumb">
                {snapshot.filmThumbOrigGen > 0 ? (
                  <img src={protocolUrl("/film-thumb-orig", snapshot.filmThumbOrigGen)} alt="Auto" loading="lazy" />
                ) : (
                  <div style={{ width: "100%", height: "100%", background: "rgba(255,255,255,0.05)" }} />
                )}
              </div>
              <span className="film-tile-name">Auto</span>
            </button>
            {filteredPapers.map((p) => {
              const pg = snapshot.presetThumbGens.paper?.[p.id];
              const isAct = recipe.print_profile === p.id;
              return (
                <button
                  key={p.id}
                  type="button"
                  className={`film-tile ${isAct ? "is-active" : ""}`}
                  onClick={() => updateRecipe((r) => { r.print_profile = p.id; r.scan_film = false; }, true)}
                  title={p.display_name}
                >
                  <div className="film-tile-thumb">
                    {pg !== undefined ? (
                      <img src={protocolUrl(`/thumb/preset/paper/${p.id}`, pg)} alt={p.display_name} loading="lazy" />
                    ) : snapshot.filmThumbOrigGen > 0 ? (
                      <img
                        src={protocolUrl("/film-thumb-orig", snapshot.filmThumbOrigGen)}
                        alt=""
                        style={{ opacity: 0.42, filter: p.is_bw ? "grayscale(1)" : undefined }}
                      />
                    ) : null}
                  </div>
                  <span className="film-tile-name">
                    {p.display_name.replace(/^(Kodak|Fujifilm|Fuji|Ilford|Agfa)\s+/i, "").trim()}
                  </span>
                </button>
              );
            })}
          </div>
        </div>

        {activePrint && activePrint.development_times.length > 0 && (
          <select
            className="glass-select"
            value={recipe.runtime.print_render.development_time ?? ""}
            onChange={(e) => {
              const raw = e.target.value;
              updateRecipe((r) => {
                r.runtime.print_render.development_time = raw === "" ? null : parseFloat(raw);
              }, true);
            }}
          >
            <option value="">{t("film.paper_dev_default", "Papier-Entwicklungszeit: Standard")}</option>
            {activePrint.development_times.map((dt) => (
              <option key={dt} value={dt}>{dt} min</option>
            ))}
          </select>
        )}

        <span className="rgb-group-label">{t("film.enlarger_group", "Vergrößerer & Farbmischkopf (Dichroit)")}</span>
        <select
          className="glass-select"
          value={enl.illuminant}
          onChange={(e) => updateRecipe((r) => { r.runtime.enlarger.illuminant = e.target.value; }, true)}
        >
          {ENLARGER_ILLUMINANTS.map((il) => (
            <option key={il.value} value={il.value}>{t("film.lamp_prefix", "Lampe")}: {t(il.key, il.fb)}</option>
          ))}
        </select>
        <SliderRow
          label={t("film.print_exp", "Print-Belichtung")}
          value={enl.print_exposure}
          min={0.3}
          max={2.5}
          step={0.01}
          defaultValue={1.0}
          format={(v) => `${v.toFixed(2)}×`}
          onChange={(v) => updateRecipe((r) => { r.runtime.enlarger.print_exposure = v; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.enlarger.print_exposure = v; }, true)}
        />
        <ToggleRow
          label={t("film.print_exp_comp", "Belichtungskompensation")}
          checked={enl.print_exposure_compensation}
          small
          onChange={(v) => updateRecipe((r) => { r.runtime.enlarger.print_exposure_compensation = v; }, true)}
        />
        <ToggleRow
          label={t("film.normalize_print_exp", "Print-Belichtung normieren")}
          checked={enl.normalize_print_exposure}
          small
          onChange={(v) => updateRecipe((r) => { r.runtime.enlarger.normalize_print_exposure = v; }, true)}
        />
        <SliderRow
          label={t("film.y_filter", "Gelbfilter (Y-Shift)")}
          value={enl.y_filter_shift}
          min={-40}
          max={40}
          step={0.5}
          defaultValue={0}
          format={(v) => `${v >= 0 ? "+" : ""}${v.toFixed(1)} CC`}
          onChange={(v) => updateRecipe((r) => { r.runtime.enlarger.y_filter_shift = v; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.enlarger.y_filter_shift = v; }, true)}
        />
        <SliderRow
          label={t("film.m_filter", "Magentafilter (M-Shift)")}
          value={enl.m_filter_shift}
          min={-40}
          max={40}
          step={0.5}
          defaultValue={0}
          format={(v) => `${v >= 0 ? "+" : ""}${v.toFixed(1)} CC`}
          onChange={(v) => updateRecipe((r) => { r.runtime.enlarger.m_filter_shift = v; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.enlarger.m_filter_shift = v; }, true)}
        />
        <SliderRow
          label="Neutral Y"
          value={enl.y_filter_neutral}
          min={0}
          max={130}
          step={1}
          defaultValue={55}
          format={(v) => `${Math.round(v)}`}
          onChange={(v) => updateRecipe((r) => { r.runtime.enlarger.y_filter_neutral = v; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.enlarger.y_filter_neutral = v; }, true)}
        />
        <SliderRow
          label="Neutral M"
          value={enl.m_filter_neutral}
          min={0}
          max={130}
          step={1}
          defaultValue={65}
          format={(v) => `${Math.round(v)}`}
          onChange={(v) => updateRecipe((r) => { r.runtime.enlarger.m_filter_neutral = v; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.enlarger.m_filter_neutral = v; }, true)}
        />
        <SliderRow
          label="Neutral C"
          value={enl.c_filter_neutral}
          min={0}
          max={130}
          step={1}
          defaultValue={0}
          format={(v) => `${Math.round(v)}`}
          onChange={(v) => updateRecipe((r) => { r.runtime.enlarger.c_filter_neutral = v; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.enlarger.c_filter_neutral = v; }, true)}
        />
        <SliderRow
          label={t("film.enlarger_blur", "Vergrößerer-Optik")}
          value={enl.lens_blur}
          min={0}
          max={3.0}
          step={0.05}
          defaultValue={0}
          format={(v) => `${v.toFixed(2)} px`}
          onChange={(v) => updateRecipe((r) => { r.runtime.enlarger.lens_blur = v; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.enlarger.lens_blur = v; }, true)}
        />

        <span className="rgb-group-label">{t("film.preflash_group", "Vorbelichtung (Pre-Flash) & Diffusion")}</span>
        <SliderRow
          label={t("film.preflash_strength", "Pre-Flash Stärke")}
          value={enl.preflash_exposure}
          min={0}
          max={0.25}
          step={0.002}
          defaultValue={0}
          format={(v) => v.toFixed(3)}
          onChange={(v) => updateRecipe((r) => { r.runtime.enlarger.preflash_exposure = v; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.enlarger.preflash_exposure = v; }, true)}
        />
        {enl.preflash_exposure > 0.001 && (
          <>
            <SliderRow
              label={t("film.preflash_y", "Pre-Flash Y-Shift")}
              value={enl.preflash_y_filter_shift}
              min={-30}
              max={30}
              step={0.5}
              defaultValue={0}
              format={(v) => `${v >= 0 ? "+" : ""}${v.toFixed(1)} CC`}
              onChange={(v) => updateRecipe((r) => { r.runtime.enlarger.preflash_y_filter_shift = v; })}
              onCommit={(v) => updateRecipe((r) => { r.runtime.enlarger.preflash_y_filter_shift = v; }, true)}
            />
            <SliderRow
              label={t("film.preflash_m", "Pre-Flash M-Shift")}
              value={enl.preflash_m_filter_shift}
              min={-30}
              max={30}
              step={0.5}
              defaultValue={0}
              format={(v) => `${v >= 0 ? "+" : ""}${v.toFixed(1)} CC`}
              onChange={(v) => updateRecipe((r) => { r.runtime.enlarger.preflash_m_filter_shift = v; })}
              onCommit={(v) => updateRecipe((r) => { r.runtime.enlarger.preflash_m_filter_shift = v; }, true)}
            />
          </>
        )}
        <ToggleRow
          label={t("film.enlarger_diffusion", "Black-Bloom (Vergrößerer-Diff.)")}
          checked={ediff.active}
          small
          onChange={(v) =>
            updateRecipe((r) => {
              r.runtime.enlarger.diffusion_filter = { ...ediff, active: v };
            }, true)
          }
        />
        {ediff.active && (
          <>
            <select
              className="glass-select"
              value={ediff.filter_family}
              onChange={(e) =>
                updateRecipe((r) => {
                  r.runtime.enlarger.diffusion_filter = { ...ediff, filter_family: e.target.value };
                }, true)
              }
            >
              {DIFFUSION_FAMILIES.map((f) => (
                <option key={f.value} value={f.value}>{f.label}</option>
              ))}
            </select>
            <SliderRow
              label={t("grain.diff_strength", "Filter-Stärke")}
              value={ediff.strength}
              min={0.05}
              max={2.0}
              step={0.05}
              defaultValue={0.5}
              format={(v) => v.toFixed(2)}
              onChange={(v) => updateRecipe((r) => { r.runtime.enlarger.diffusion_filter = { ...ediff, strength: v }; })}
              onCommit={(v) => updateRecipe((r) => { r.runtime.enlarger.diffusion_filter = { ...ediff, strength: v }; }, true)}
            />
            <SliderRow
              label={t("grain.diff_scale", "Räuml. Skala")}
              value={ediff.spatial_scale}
              min={0.3}
              max={2.5}
              step={0.05}
              defaultValue={1.0}
              format={(v) => `${v.toFixed(2)}×`}
              onChange={(v) => updateRecipe((r) => { r.runtime.enlarger.diffusion_filter = { ...ediff, spatial_scale: v }; })}
              onCommit={(v) => updateRecipe((r) => { r.runtime.enlarger.diffusion_filter = { ...ediff, spatial_scale: v }; }, true)}
            />
            <SliderRow
              label={t("grain.diff_warmth", "Halo-Wärme")}
              value={ediff.halo_warmth}
              min={-1.0}
              max={1.5}
              step={0.05}
              defaultValue={0}
              format={(v) => `${v >= 0 ? "+" : ""}${v.toFixed(2)}`}
              onChange={(v) => updateRecipe((r) => { r.runtime.enlarger.diffusion_filter = { ...ediff, halo_warmth: v }; })}
              onCommit={(v) => updateRecipe((r) => { r.runtime.enlarger.diffusion_filter = { ...ediff, halo_warmth: v }; }, true)}
            />
          </>
        )}

        {toningPresets.length > 0 && (
          <div style={{ display: "flex", flexDirection: "column", gap: 5, marginTop: 2 }}>
            <span className="rgb-group-label">{t("film.toning", "Dunkelkammer-Tonung (RGB-Gain)")}</span>
            <div className="chip-row">
              {toningPresets.map((tp) => {
                const active = tp.id === "off"
                  ? !recipe.darkroom_toning.active
                  : recipe.darkroom_toning.active && recipe.darkroom_toning.preset_id === tp.id;
                return (
                  <button
                    key={tp.id}
                    type="button"
                    className={`mini-chip ${active ? "is-active" : ""}`}
                    onClick={() =>
                      updateRecipe((r) => {
                        r.darkroom_toning = {
                          ...tp.params,
                          shadow_tint: [...tp.params.shadow_tint] as [number, number, number],
                          highlight_tint: [...tp.params.highlight_tint] as [number, number, number],
                        };
                      }, true)
                    }
                    title={t(`catalog.toning.${tp.id}.desc`, tp.description)}
                  >
                    {t(`catalog.toning.${tp.id}.label`, tp.label)}
                  </button>
                );
              })}
            </div>
            {recipe.darkroom_toning.active && (
              <>
                <SliderRow
                  label={t("lut.strength", "Stärke")}
                  value={recipe.darkroom_toning.strength * 100}
                  min={0}
                  max={100}
                  step={1}
                  defaultValue={65}
                  format={(v) => `${Math.round(v)}%`}
                  onChange={(v) => updateRecipe((r) => { r.darkroom_toning.strength = v / 100; })}
                  onCommit={(v) => updateRecipe((r) => { r.darkroom_toning.strength = v / 100; }, true)}
                />
                <span style={{ fontSize: 10, color: "var(--text-muted)" }}>{t("film.toning_shadows", "Schatten-Tönung (R / G / B Gain)")}</span>
                {(["R", "G", "B"] as const).map((ch, idx) => (
                  <SliderRow
                    key={`st-${ch}`}
                    label={`${t("film.shadow_ch", "Schatten")} ${ch}`}
                    value={recipe.darkroom_toning.shadow_tint[idx]}
                    min={0.1}
                    max={1.4}
                    step={0.01}
                    defaultValue={1.0}
                    format={(v) => v.toFixed(2)}
                    onChange={(v) => updateRecipe((r) => { r.darkroom_toning.shadow_tint[idx] = v; r.darkroom_toning.preset_id = "custom"; })}
                    onCommit={(v) => updateRecipe((r) => { r.darkroom_toning.shadow_tint[idx] = v; r.darkroom_toning.preset_id = "custom"; }, true)}
                  />
                ))}
                <span style={{ fontSize: 10, color: "var(--text-muted)" }}>{t("film.toning_highlights", "Lichter-Tönung (R / G / B Gain)")}</span>
                {(["R", "G", "B"] as const).map((ch, idx) => (
                  <SliderRow
                    key={`ht-${ch}`}
                    label={`${t("film.highlight_ch", "Lichter")} ${ch}`}
                    value={recipe.darkroom_toning.highlight_tint[idx]}
                    min={0.1}
                    max={1.4}
                    step={0.01}
                    defaultValue={1.0}
                    format={(v) => v.toFixed(2)}
                    onChange={(v) => updateRecipe((r) => { r.darkroom_toning.highlight_tint[idx] = v; r.darkroom_toning.preset_id = "custom"; })}
                    onCommit={(v) => updateRecipe((r) => { r.darkroom_toning.highlight_tint[idx] = v; r.darkroom_toning.preset_id = "custom"; }, true)}
                  />
                ))}
              </>
            )}
          </div>
        )}
      </SubSection>

      {/* 2. Papier-Gradation & Entwickler-Erschöpfung */}
      <SubSection title={t("film.section_morph", "Papier-Gradation & Entwickler-Erschöpfung")}>
        <SliderRow
          label={t("film.paper_gamma", "Papier-Gamma")}
          value={recipe.runtime.print_render.density_curve_gamma}
          min={0.5}
          max={1.8}
          step={0.01}
          defaultValue={1.0}
          format={(v) => `${v.toFixed(2)}×`}
          onChange={(v) => updateRecipe((r) => { r.runtime.print_render.density_curve_gamma = v; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.print_render.density_curve_gamma = v; }, true)}
        />
        <ToggleRow
          label={t("film.morph_active", "Kurven-Morph aktiv")}
          checked={morph.active}
          small
          onChange={(v) => updateRecipe((r) => { r.runtime.print_render.density_curves_morph.active = v; }, true)}
        />
        {morph.active && (
          <>
            <SliderRow
              label={t("film.morph_gamma", "Gesamt-Gradation")}
              value={morph.gamma_factor}
              min={0.5}
              max={1.8}
              step={0.01}
              defaultValue={1.0}
              format={(v) => `${v.toFixed(2)}×`}
              onChange={(v) => updateRecipe((r) => { r.runtime.print_render.density_curves_morph.gamma_factor = v; })}
              onCommit={(v) => updateRecipe((r) => { r.runtime.print_render.density_curves_morph.gamma_factor = v; }, true)}
            />
            <SliderRow
              label={t("film.morph_fast", "Fast-Schicht (Schatten)")}
              value={morph.gamma_factor_fast ?? 1.0}
              min={0.5}
              max={1.8}
              step={0.01}
              defaultValue={1.0}
              format={(v) => `${v.toFixed(2)}×`}
              onChange={(v) => updateRecipe((r) => { r.runtime.print_render.density_curves_morph.gamma_factor_fast = v; })}
              onCommit={(v) => updateRecipe((r) => { r.runtime.print_render.density_curves_morph.gamma_factor_fast = v; }, true)}
            />
            <SliderRow
              label={t("film.morph_slow", "Slow-Schicht (Lichter)")}
              value={morph.gamma_factor_slow ?? 1.0}
              min={0.5}
              max={1.8}
              step={0.01}
              defaultValue={1.0}
              format={(v) => `${v.toFixed(2)}×`}
              onChange={(v) => updateRecipe((r) => { r.runtime.print_render.density_curves_morph.gamma_factor_slow = v; })}
              onCommit={(v) => updateRecipe((r) => { r.runtime.print_render.density_curves_morph.gamma_factor_slow = v; }, true)}
            />
            <SliderRow
              label={t("film.dev_exhaustion", "Entwickler-Erschöpf.")}
              value={morph.developer_exhaustion}
              min={0}
              max={1.0}
              step={0.01}
              defaultValue={0}
              format={(v) => `${Math.round(v * 100)}%`}
              onChange={(v) => updateRecipe((r) => { r.runtime.print_render.density_curves_morph.developer_exhaustion = v; })}
              onCommit={(v) => updateRecipe((r) => { r.runtime.print_render.density_curves_morph.developer_exhaustion = v; }, true)}
            />
            <span className="rgb-group-label">{t("film.rgb_contrast", "RGB-Farbkontrast")}</span>
            <SliderRow label={t("film.gamma_r", "Gamma Rot")} value={morph.gamma_factor_red ?? 1.0} min={0.6} max={1.5} step={0.01} defaultValue={1.0} format={(v) => `${v.toFixed(2)}×`} onChange={(v) => updateRecipe((r) => { r.runtime.print_render.density_curves_morph.gamma_factor_red = v; })} onCommit={(v) => updateRecipe((r) => { r.runtime.print_render.density_curves_morph.gamma_factor_red = v; }, true)} />
            <SliderRow label={t("film.gamma_g", "Gamma Grün")} value={morph.gamma_factor_green ?? 1.0} min={0.6} max={1.5} step={0.01} defaultValue={1.0} format={(v) => `${v.toFixed(2)}×`} onChange={(v) => updateRecipe((r) => { r.runtime.print_render.density_curves_morph.gamma_factor_green = v; })} onCommit={(v) => updateRecipe((r) => { r.runtime.print_render.density_curves_morph.gamma_factor_green = v; }, true)} />
            <SliderRow label={t("film.gamma_b", "Gamma Blau")} value={morph.gamma_factor_blue ?? 1.0} min={0.6} max={1.5} step={0.01} defaultValue={1.0} format={(v) => `${v.toFixed(2)}×`} onChange={(v) => updateRecipe((r) => { r.runtime.print_render.density_curves_morph.gamma_factor_blue = v; })} onCommit={(v) => updateRecipe((r) => { r.runtime.print_render.density_curves_morph.gamma_factor_blue = v; }, true)} />
          </>
        )}
      </SubSection>

      {/* 3. Chemische DIR-Kuppler */}
      <SubSection title={t("film.section_dir", "Chemische DIR-Kuppler")}>
        <ToggleRow
          label={t("film.dir_couplers", "DIR-Kuppler aktiv")}
          checked={dir.active}
          small
          onChange={(v) => updateRecipe((r) => { r.runtime.film_render.dir_couplers.active = v; }, true)}
        />
        <SliderRow
          label={t("film.dir_amount", "Gesamtstärke")}
          value={dir.amount}
          min={0}
          max={2.5}
          step={0.05}
          defaultValue={1.0}
          format={(v) => `${v.toFixed(2)}×`}
          onChange={(v) => updateRecipe((r) => { r.runtime.film_render.dir_couplers.amount = v; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.film_render.dir_couplers.amount = v; }, true)}
        />
        <SliderRow
          label={t("film.dir_interlayer", "Zwischenschicht-Hem.")}
          value={dir.inhibition_interlayer}
          min={0}
          max={2.5}
          step={0.05}
          defaultValue={1.0}
          format={(v) => `${v.toFixed(2)}×`}
          onChange={(v) => updateRecipe((r) => { r.runtime.film_render.dir_couplers.inhibition_interlayer = v; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.film_render.dir_couplers.inhibition_interlayer = v; }, true)}
        />
        <SliderRow
          label={t("film.dir_samelayer", "Eigenschicht-Hem.")}
          value={dir.inhibition_samelayer}
          min={0}
          max={2.5}
          step={0.05}
          defaultValue={1.0}
          format={(v) => `${v.toFixed(2)}×`}
          onChange={(v) => updateRecipe((r) => { r.runtime.film_render.dir_couplers.inhibition_samelayer = v; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.film_render.dir_couplers.inhibition_samelayer = v; }, true)}
        />
        <SliderRow
          label={t("film.dir_radius", "Diffusions-Radius")}
          value={dir.diffusion_size_um ?? 20.0}
          min={2}
          max={80}
          step={1}
          defaultValue={20}
          format={(v) => `${Math.round(v)} µm`}
          onChange={(v) => updateRecipe((r) => { r.runtime.film_render.dir_couplers.diffusion_size_um = v; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.film_render.dir_couplers.diffusion_size_um = v; }, true)}
        />
        <SliderRow
          label={t("film.dir_tail", "Diffusions-Tail")}
          value={dir.diffusion_tail_um ?? 200.0}
          min={20}
          max={400}
          step={5}
          defaultValue={200}
          format={(v) => `${Math.round(v)} µm`}
          onChange={(v) => updateRecipe((r) => { r.runtime.film_render.dir_couplers.diffusion_tail_um = v; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.film_render.dir_couplers.diffusion_tail_um = v; }, true)}
        />
        <SliderRow
          label={t("film.dir_tail_weight", "Tail-Gewichtung")}
          value={dir.diffusion_tail_weight ?? 0.06}
          min={0}
          max={0.5}
          step={0.01}
          defaultValue={0.06}
          format={(v) => v.toFixed(2)}
          onChange={(v) => updateRecipe((r) => { r.runtime.film_render.dir_couplers.diffusion_tail_weight = v; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.film_render.dir_couplers.diffusion_tail_weight = v; }, true)}
        />
        <span className="rgb-group-label">{t("film.dir_same_gamma", "Eigenschicht-Gamma (R / G / B)")}</span>
        <SliderRow label="Same-Layer R" value={dirSameRgb[0]} min={0} max={1.0} step={0.005} defaultValue={0.341} format={(v) => v.toFixed(3)} onChange={(v) => updateRecipe((r) => { r.runtime.film_render.dir_couplers.gamma_samelayer_rgb = [v, dirSameRgb[1], dirSameRgb[2]]; })} onCommit={(v) => updateRecipe((r) => { r.runtime.film_render.dir_couplers.gamma_samelayer_rgb = [v, dirSameRgb[1], dirSameRgb[2]]; }, true)} />
        <SliderRow label="Same-Layer G" value={dirSameRgb[1]} min={0} max={1.0} step={0.005} defaultValue={0.324} format={(v) => v.toFixed(3)} onChange={(v) => updateRecipe((r) => { r.runtime.film_render.dir_couplers.gamma_samelayer_rgb = [dirSameRgb[0], v, dirSameRgb[2]]; })} onCommit={(v) => updateRecipe((r) => { r.runtime.film_render.dir_couplers.gamma_samelayer_rgb = [dirSameRgb[0], v, dirSameRgb[2]]; }, true)} />
        <SliderRow label="Same-Layer B" value={dirSameRgb[2]} min={0} max={1.0} step={0.005} defaultValue={0.273} format={(v) => v.toFixed(3)} onChange={(v) => updateRecipe((r) => { r.runtime.film_render.dir_couplers.gamma_samelayer_rgb = [dirSameRgb[0], dirSameRgb[1], v]; })} onCommit={(v) => updateRecipe((r) => { r.runtime.film_render.dir_couplers.gamma_samelayer_rgb = [dirSameRgb[0], dirSameRgb[1], v]; }, true)} />
      </SubSection>

      {/* 4. Starter-Looks (ALL) & Eigene Presets */}
      <SubSection title={t("film.section_looks", "Starter-Looks & Presets")}>
        <div className="chip-row">
          {starterLooks.map((lk) => (
            <button key={lk.id} type="button" className="mini-chip" title={t(`catalog.starter.${lk.id}.subtitle`, lk.description ?? lk.subtitle ?? "")} onClick={() => onApplyStarterLook(lk.id)}>
              {t(`catalog.starter.${lk.id}.label`, lk.label)}
            </button>
          ))}
        </div>
        {snapshot.presets.length > 0 && (
          <div className="chip-row" style={{ marginTop: 4 }}>
            {snapshot.presets.map((pr) => (
              <button
                key={pr.id}
                type="button"
                className={`mini-chip ${snapshot.selectedPresetId === pr.id ? "is-active" : ""}`}
                onClick={() => onLoadPreset(pr.id)}
              >
                {pr.name}
              </button>
            ))}
          </div>
        )}
        <div style={{ display: "flex", gap: 5, marginTop: 4 }}>
          <input
            type="text"
            className="search-input"
            style={{ paddingLeft: 8 }}
            placeholder={t("preset.name_placeholder", "Preset-Name…")}
            value={presetName}
            onChange={(e) => setPresetName(e.target.value)}
          />
          <button
            type="button"
            className="mini-chip is-active"
            onClick={() => {
              onSavePreset(presetName);
              setPresetName("");
            }}
          >
            {t("common.save", "Speichern")}
          </button>
        </div>
      </SubSection>
    </ModuleAccordion>
  );
}
