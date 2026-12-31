import { Download, FolderUp, Upload, X } from "lucide-react";
import type { Translator } from "../lib/i18n";
import type { ExportBackend, ExportFormat, StudioRecipe, UiSnapshot, WorkingColorSpace } from "../types";
import { SegmentedBar, SliderRow, ToggleRow } from "./Controls";

const PHOTO_FORMATS: { value: ExportFormat; label: string }[] = [
  { value: "jpeg", label: "JPEG (.jpg)" },
  { value: "png8", label: "PNG 8-Bit (.png)" },
  { value: "png16", label: "PNG 16-Bit (.png)" },
  { value: "tiff8", label: "TIFF 8-Bit (.tif)" },
  { value: "tiff16", label: "TIFF 16-Bit (.tif)" },
  { value: "webp", label: "WebP (.webp)" },
  { value: "webp_lossless", label: "WebP Lossless (.webp)" },
  { value: "avif", label: "AVIF (.avif)" },
  { value: "jxl", label: "JPEG XL (.jxl)" },
  { value: "exr", label: "OpenEXR 32-Bit (.exr)" },
  { value: "bmp", label: "BMP (.bmp)" },
];

const QUICK_PHOTO_FORMATS: { value: ExportFormat; label: string }[] = [
  { value: "jpeg", label: "JPEG" },
  { value: "png16", label: "PNG16" },
  { value: "tiff16", label: "TIFF16" },
  { value: "webp", label: "WebP" },
  { value: "avif", label: "AVIF" },
  { value: "jxl", label: "JXL" },
];

const VIDEO_CODECS: { value: string; label: string }[] = [
  { value: "libx264", label: "H.264 (MP4)" },
  { value: "libx265", label: "H.265 / HEVC (MP4)" },
  { value: "libsvtav1", label: "AV1 (MP4)" },
  { value: "prores_ks", label: "ProRes 422 HQ (MOV)" },
  { value: "prores_4444", label: "ProRes 4444 (MOV)" },
  { value: "dnxhd", label: "DNxHR (MOV)" },
  { value: "libvpx-vp9", label: "VP9 (WebM)" },
  { value: "gif", label: "GIF (Animiert)" },
  { value: "libwebp_anim", label: "WebP (Animiert)" },
];

const ENCODER_PRESETS = ["ultrafast", "veryfast", "fast", "medium", "slow", "slower"];

interface ExportViewProps {
  snapshot: UiSnapshot;
  onRecipeChange: (next: StudioRecipe, commit?: boolean) => void;
  onVideoExportConfig: (patch: {
    codec?: string;
    crf?: number;
    encoderPreset?: string;
    outputMaxDim?: number | null;
    audioCopy?: boolean;
    parallelEncode?: boolean;
    useHardwareEncoder?: boolean;
    overwrite?: boolean;
  }) => void;
  onExportActive: () => void;
  onExportBatch: () => void;
  onCancelExport: () => void;
  onOpenMedia: () => void;
  t: Translator;
}

export function ExportView({
  snapshot,
  onRecipeChange,
  onVideoExportConfig,
  onExportActive,
  onExportBatch,
  onCancelExport,
  onOpenMedia,
  t,
}: ExportViewProps) {
  const recipe = snapshot.recipe;
  const active = snapshot.sessions.find((s) => s.id === snapshot.activeSessionId) ?? null;
  const isVideo = snapshot.mediaMode === "video";
  const v = snapshot.video;
  const fmt = recipe.export.format;
  const showsQuality = fmt === "jpeg" || fmt === "webp" || fmt === "avif" || fmt === "jxl";

  const hwBadge =
    v.codec === "libx264"
      ? snapshot.hwEncoders?.h264
      : v.codec === "libx265"
      ? snapshot.hwEncoders?.h265
      : v.codec === "libsvtav1"
      ? snapshot.hwEncoders?.av1
      : null;

  const updateRecipe = (fn: (r: StudioRecipe) => void) => {
    const next: StudioRecipe = structuredClone(recipe);
    fn(next);
    onRecipeChange(next, true);
  };

  return (
    <div className="export-view">
      <div className="glass-panel" style={{ padding: 24, display: "flex", flexDirection: "column", justifyContent: "center", alignItems: "center", gap: 14, textAlign: "center" }}>
        <div style={{ fontFamily: "var(--font-display)", fontSize: 18, fontWeight: 600 }}>
          {active ? active.displayName : t("export.no_media", "Kein Medium ausgewählt")}
        </div>
        {snapshot.rotatedDims && (
          <div className="tabular" style={{ fontSize: 12.5, color: "var(--text-secondary)" }}>
            {snapshot.rotatedDims[0]} × {snapshot.rotatedDims[1]} px · {snapshot.activeFilmName}
          </div>
        )}
        <div style={{ fontSize: 12, color: "var(--text-muted)", maxWidth: 420 }}>
          {t("export.full_res_note", "Exports erfolgen verlustfrei in 100 % Originalauflösung mit nahtlosem Tiling und eingebettetem ICC-Profil.")}
        </div>

        {snapshot.exporting && (
          <div style={{ width: 280, display: "flex", flexDirection: "column", gap: 6 }}>
            <div style={{ height: 5, borderRadius: 99, background: "rgba(255,255,255,0.1)", overflow: "hidden" }}>
              <div style={{ height: "100%", width: `${Math.round(snapshot.exportProgress * 100)}%`, background: "#e6a94a", transition: "width 120ms linear" }} />
            </div>
            <button type="button" className="mini-chip" onClick={onCancelExport}>
              <X size={11} style={{ marginRight: 4, verticalAlign: -1 }} />
              {t("common.cancel", "Abbrechen")} ({Math.round(snapshot.exportProgress * 100)}%)
            </button>
          </div>
        )}

        {!active && (
          <button type="button" className="glass-export-btn" onClick={onOpenMedia}>
            <Upload size={13} />
            {t("topbar.open_media", "Medien öffnen…")}
          </button>
        )}
      </div>

      <div className="glass-panel thin-scroll" style={{ padding: 18, display: "flex", flexDirection: "column", gap: 14 }}>
        <div style={{ fontFamily: "var(--font-display)", fontSize: 14.5, fontWeight: 600 }}>
          {isVideo ? t("export.video_settings", "Video-Export") : t("export.photo_settings", "Foto-Export")}
        </div>

        {!isVideo ? (
          <>
            <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
              <select
                className="glass-select"
                value={fmt}
                onChange={(e) => updateRecipe((r) => { r.export.format = e.target.value as ExportFormat; })}
              >
                {PHOTO_FORMATS.map((pf) => (
                  <option key={pf.value} value={pf.value}>{pf.label}</option>
                ))}
              </select>
              <div className="chip-row">
                {QUICK_PHOTO_FORMATS.map((qf) => (
                  <button
                    key={qf.value}
                    type="button"
                    className={`mini-chip ${fmt === qf.value ? "is-active" : ""}`}
                    onClick={() => updateRecipe((r) => { r.export.format = qf.value; })}
                  >
                    {qf.label}
                  </button>
                ))}
              </div>
            </div>
            {showsQuality && (
              <SliderRow
                label={t("export.jpeg_quality", "Qualität")}
                value={recipe.export.jpeg_quality}
                min={50}
                max={100}
                step={1}
                defaultValue={95}
                format={(val) => `${Math.round(val)}%`}
                rgb="230, 169, 74"
                onChange={(val) => updateRecipe((r) => { r.export.jpeg_quality = Math.round(val); })}
              />
            )}
            <SegmentedBar<WorkingColorSpace>
              rgb="230, 169, 74"
              value={recipe.export.output_color_space}
              options={[
                { value: "adobe_rgb", label: "Adobe RGB" },
                { value: "display_p3", label: "Display P3" },
                { value: "srgb", label: "sRGB" },
              ]}
              onChange={(cs) => updateRecipe((r) => { r.export.output_color_space = cs; })}
            />
            <SegmentedBar<ExportBackend>
              rgb="230, 169, 74"
              value={recipe.export.backend}
              options={[
                { value: "gpu_f32", label: "GPU (f32)" },
                { value: "cpu_f64", label: "Referenz (f64)" },
              ]}
              onChange={(b) => updateRecipe((r) => { r.export.backend = b; })}
            />
          </>
        ) : (
          <>
            <select
              className="glass-select"
              value={v.codec}
              onChange={(e) => onVideoExportConfig({ codec: e.target.value })}
            >
              {VIDEO_CODECS.map((c) => (
                <option key={c.value} value={c.value}>{c.label}</option>
              ))}
            </select>
            {hwBadge && (
              <ToggleRow
                label={`${t("export.hw_encoder", "Hardware-Encoder")} (${hwBadge})`}
                checked={v.useHardwareEncoder}
                rgb="108, 122, 245"
                onChange={(useHardwareEncoder) => onVideoExportConfig({ useHardwareEncoder })}
              />
            )}
            <SliderRow
              label="CRF"
              value={v.crf}
              min={0}
              max={51}
              step={1}
              defaultValue={18}
              format={(x) => String(Math.round(x))}
              rgb="108, 122, 245"
              onChange={(x) => onVideoExportConfig({ crf: Math.round(x) })}
            />
            <div style={{ display: "flex", flexDirection: "column", gap: 3 }}>
              <span style={{ fontSize: 10.5, color: "var(--text-muted)" }}>{t("export.encoder_preset", "Encoder-Preset")}</span>
              <select
                className="glass-select"
                value={v.encoderPreset}
                onChange={(e) => onVideoExportConfig({ encoderPreset: e.target.value })}
              >
                {ENCODER_PRESETS.map((ep) => (
                  <option key={ep} value={ep}>{ep}</option>
                ))}
              </select>
            </div>
            <SliderRow
              label={t("export.max_res", "Max. Auflösung")}
              value={v.outputMaxDim ?? 0}
              min={0}
              max={4320}
              step={64}
              defaultValue={0}
              format={(x) => (Math.round(x) === 0 ? "Original" : `${Math.round(x)} px`)}
              rgb="108, 122, 245"
              onChange={(x) => onVideoExportConfig({ outputMaxDim: Math.round(x) === 0 ? null : Math.round(x) })}
            />
            <ToggleRow
              label={t("export.audio_copy", "Audio übernehmen")}
              checked={v.audioCopy}
              rgb="108, 122, 245"
              onChange={(audioCopy) => onVideoExportConfig({ audioCopy })}
            />
            <ToggleRow
              label={t("export.parallel_encode", "Paralleles Encoding")}
              checked={v.parallelEncode}
              rgb="108, 122, 245"
              onChange={(parallelEncode) => onVideoExportConfig({ parallelEncode })}
            />
            <ToggleRow
              label={t("export.overwrite", "Datei überschreiben")}
              checked={v.overwrite}
              rgb="108, 122, 245"
              onChange={(overwrite) => onVideoExportConfig({ overwrite })}
            />
          </>
        )}

        <div style={{ marginTop: "auto", display: "flex", flexDirection: "column", gap: 8 }}>
          <button
            type="button"
            className="glass-export-btn"
            style={{ height: 34, width: "100%", justifyContent: "center" }}
            disabled={!active || snapshot.exporting}
            onClick={onExportActive}
          >
            <Download size={13.5} />
            <span>{isVideo ? t("export.save_video", "Video exportieren…") : t("export.save_photo", "Foto exportieren…")}</span>
          </button>

          {snapshot.batchSelectedCount > 0 && (
            <button
              type="button"
              className="glass-chip"
              style={{ height: 32, width: "100%", display: "flex", alignItems: "center", justifyContent: "center", gap: 6, fontSize: 12 }}
              disabled={snapshot.exporting}
              onClick={onExportBatch}
            >
              <FolderUp size={13} />
              <span>{t("export.batch_btn", `Batch (${snapshot.batchSelectedCount}) exportieren…`, { count: snapshot.batchSelectedCount })}</span>
            </button>
          )}
        </div>
      </div>
    </div>
  );
}
