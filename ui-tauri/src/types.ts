export type MediaKind = "photo" | "video";
export type WorkflowMode = "spektrafilm" | "spektrafilm_plus_lut" | "lut_plus_analog_optics";
export type WorkingColorSpace = "adobe_rgb" | "srgb" | "display_p3";
export type LutPlacement = "pre_film" | "post_film";
export type LutColorSpace =
  | "srgb"
  | "adobe_rgb"
  | "display_p3"
  | "v_log"
  | "s_log3"
  | "c_log3"
  | "n_log"
  | "f_log2"
  | "apple_log";
export type LutFileFormat = "cube" | "vlt" | "dl3" | "csp" | "look" | "clf";
export type ExportFormat =
  | "jpeg"
  | "png8"
  | "png16"
  | "tiff8"
  | "tiff16"
  | "webp"
  | "webp_lossless"
  | "avif"
  | "jxl"
  | "exr"
  | "bmp";
export type ExportBackend = "gpu_f32" | "cpu_f64";
export type GpuBackendPref = "auto" | "vulkan" | "dx12" | "metal" | "cpu_only";
export type AppLanguage = "auto" | "de" | "en" | "fr" | "es" | "it";
export type Rotation90 = "deg0" | "deg90" | "deg180" | "deg270";
export type CropOrientation = "landscape" | "portrait";
export type CropAspectPreset =
  | "free"
  | "original"
  | "ratio1x1"
  | "ratio5x4"
  | "ratio7x6"
  | "ratio4x3"
  | "ratio3x2"
  | "din_a"
  | "ratio16x9"
  | "ratio6x12"
  | "x_pan"
  | "ratio6x17"
  | "cinema_academy"
  | "cinema_flat"
  | "cinema_scope";

export type FrameAspectRatio =
  | "original"
  | "ratio1x1"
  | "ratio4x5"
  | "ratio5x4"
  | "ratio3x2"
  | "ratio2x3"
  | "ratio4x3"
  | "ratio3x4"
  | "ratio16x9"
  | "ratio9x16"
  | "ratio7x6"
  | "ratio6x7"
  | "x_pan"
  | "ratio6x12"
  | "ratio6x17"
  | "din_a"
  | "din_a_portrait"
  | "cinema_academy"
  | "cinema_flat"
  | "cinema_scope"
  | "polaroid600"
  | "instax_mini"
  | "instax_square"
  | "instax_wide";

export type BokehStyle = "helios_swirl" | "petzval" | "soap_bubble" | "anamorphic" | "soft_vintage";
export type DepthSource = "radial_zone" | "external_map" | "auto_ai";
export type LightLeakEdge =
  | "right"
  | "left"
  | "top"
  | "bottom"
  | "corner_top_left"
  | "corner_bottom_right"
  | "vertical_hinge_band"
  | "sprocket_edge";
export type LightLeakMotionMode = "static" | "door_seal_drift" | "reel_pulse" | "film_burn_flash" | "light_piping";
export type LightLeakStyle =
  | "classic_warm"
  | "white_overexposure"
  | "sprocket_holes"
  | "prism_spectrum"
  | "soft_haze";
export type DefectPolarity = "auto" | "bright" | "dark" | "mixed";
export type PaperFrameStyle = "classic" | "negative_carrier" | "film_strip35mm" | "slide_mount";
export type DoubleExposureMode = "in_camera_emulsion" | "negative_sandwich" | "paper_split_print";
export type OpticalColorFilter =
  | "none"
  | "red25"
  | "orange21"
  | "yellow8"
  | "green11"
  | "cyan"
  | "blue80_a"
  | "magenta"
  | "warm85_b"
  | "cool82_c";
export type DoubleExposureFitMode = "cover" | "contain" | "stretch";
export type SplitzerMode = "off" | "left_right" | "top_bottom" | "diagonal" | "radial_center";
export type FrameFitMode = "contain" | "cover";
export type FrameColorMode = "selected_paper" | "custom_color" | "paper_tinted";
export type PaperSurfaceFinish = "baryta_fiber" | "rc_pearl" | "instant_gloss" | "matte_cotton";
export type AnalogVideoModel = "ntsc_rs" | "vhs_phys";
export type TapePreset = "clean" | "vhs_good" | "vhs_worn" | "vhs_damaged";
export type TapeSpeed = "sp" | "lp" | "ep";
export type VhsPhysPreset =
  | "pristine"
  | "good"
  | "worn"
  | "bad"
  | "ruined"
  | "dry-caps"
  | "dirty-heads"
  | "mistracked"
  | "stretched"
  | "humid-attic"
  | "phone-buzz"
  | "ham-radio"
  | "am-station"
  | "ground-loop"
  | "magnet-screen"
  | "magnet-head"
  | "dimmer";
export type VhsPhysStandard = "ntsc" | "pal" | "pal60";
export type VhsTubeKind =
  | "off"
  | "plumbicon"
  | "plumbicon-bias"
  | "plumbicon-act"
  | "plumbicon-dbc"
  | "vidicon"
  | "newvicon"
  | "saticon"
  | "chalnicon";

export interface DiffusionFilterParams {
  active: boolean;
  filter_family: "black_pro_mist" | "pro_mist" | "glimmerglass" | "cinebloom" | string;
  strength: number;
  spatial_scale: number;
  halo_warmth: number;
  core_intensity: number;
  core_size: number;
  halo_intensity: number;
  halo_size: number;
  bloom_intensity: number;
  bloom_size: number;
}

export interface CropParams {
  active: boolean;
  x0: number;
  y0: number;
  x1: number;
  y1: number;
  aspect: CropAspectPreset;
  orientation: CropOrientation;
}

export interface StudioRecipe {
  schema_version: number;
  name: string;
  mode: WorkflowMode;
  film_active: boolean;
  input_color_space_override: WorkingColorSpace | null;
  film_profile: string;
  print_profile: string | null;
  scan_film: boolean;
  direct_negative_scan: boolean;
  force_print_positive: boolean;
  runtime: {
    camera: {
      exposure_compensation_ev: number;
      auto_exposure: boolean;
      auto_exposure_method: string;
      lens_blur_um: number;
      film_format_mm: number;
      filter_uv: [number, number, number];
      filter_ir: [number, number, number];
      diffusion_filter: DiffusionFilterParams;
    };
    enlarger: {
      illuminant: string;
      print_exposure: number;
      print_exposure_compensation: boolean;
      normalize_print_exposure: boolean;
      y_filter_shift: number;
      m_filter_shift: number;
      y_filter_neutral: number;
      m_filter_neutral: number;
      c_filter_neutral: number;
      lens_blur: number;
      diffusion_filter: DiffusionFilterParams;
      preflash_exposure: number;
      preflash_y_filter_shift: number;
      preflash_m_filter_shift: number;
    };
    scanner: {
      lens_blur: number;
      white_correction: boolean;
      black_correction: boolean;
      white_level: number;
      black_level: number;
      unsharp_mask: [number, number];
    };
    film_render: {
      density_curve_gamma: number;
      development_time: number | null;
      grain: {
        active: boolean;
        sublayers_active: boolean;
        seed: number;
        agx_particle_area_um2: number;
        agx_particle_scale: [number, number, number];
        agx_particle_scale_layers: [number, number, number];
        density_min: [number, number, number];
        uniformity: [number, number, number];
        blur: number;
        blur_dye_clouds_um: number;
        micro_structure: [number, number];
        mult_usm: [number, number];
        n_sub_layers: number;
        monochrome: boolean;
      };
      halation: {
        active: boolean;
        scatter_amount: number;
        scatter_spatial_scale: number;
        halation_amount: number;
        halation_spatial_scale: number;
        scatter_core_um: [number, number, number];
        scatter_tail_um: [number, number, number];
        scatter_tail_weight: [number, number, number];
        boost_ev: number;
        boost_range: number;
        protect_ev: number;
        halation_strength: [number, number, number];
        halation_first_sigma_um: [number, number, number];
        halation_n_bounces: number;
        halation_bounce_decay: number;
        halation_renormalize: boolean;
        [k: string]: unknown;
      };
      dir_couplers: {
        active: boolean;
        amount: number;
        inhibition_samelayer: number;
        inhibition_interlayer: number;
        gamma_samelayer_rgb: [number, number, number];
        gamma_interlayer_r_to_gb: [number, number];
        gamma_interlayer_g_to_rb: [number, number];
        gamma_interlayer_b_to_rg: [number, number];
        diffusion_size_um: number;
        diffusion_tail_um: number;
        diffusion_tail_weight: number;
        [k: string]: unknown;
      };
      glare: { active: boolean; percent: number; roughness: number; blur: number };
    };
    print_render: {
      density_curve_gamma: number;
      development_time: number | null;
      glare: { active: boolean; percent: number; roughness: number; blur: number };
      density_curves_morph: {
        active: boolean;
        gamma_factor: number;
        gamma_factor_fast: number;
        gamma_factor_slow: number;
        gamma_factor_red: number;
        gamma_factor_green: number;
        gamma_factor_blue: number;
        developer_exhaustion: number;
        [k: string]: unknown;
      };
    };
    io: Record<string, unknown>;
    settings: Record<string, unknown>;
  };
  rotation: Rotation90;
  crop: CropParams;
  preconditioning: {
    softening_sigma: number;
    highlight_headroom: number;
  };
  vintage_bokeh: {
    active: boolean;
    style: BokehStyle;
    depth_source: DepthSource;
    focus_x: number;
    focus_y: number;
    focus_depth: number;
    invert_depth: boolean;
    focus_radius: number;
    falloff: number;
    zone_aspect: number;
    zone_angle_deg: number;
    blur_strength: number;
    swirl_amount: number;
    ring_strength: number;
    highlight_boost: number;
    anamorphic_squeeze: number;
    optical_vignette: number;
  };
  creative_optics: {
    active: boolean;
    vignette_amount: number;
    vignette_midpoint: number;
    vignette_feather: number;
    vignette_center_x: number;
    vignette_center_y: number;
    soft_focus_amount: number;
    soft_focus_radius: number;
    blur_vignette_amount: number;
  };
  chromatic_aberration: {
    active: boolean;
    preset_id: string;
    lateral_strength: number;
    red_cyan: number;
    blue_yellow: number;
    radial_power: number;
    axial_strength: number;
    axial_threshold: number;
    axial_purple_green: number;
    center_x: number;
    center_y: number;
  };
  analog_defects: {
    light_leaks: {
      active: boolean;
      preset_id: string;
      style: LightLeakStyle;
      edge: LightLeakEdge;
      intensity: number;
      position: number;
      width: number;
      warmth: number;
      flare_spread: number;
      organic_roughness: number;
      seed: number;
      auto_randomize_seed: boolean;
      motion_mode: LightLeakMotionMode;
      motion_speed: number;
      motion_amount: number;
      motion_phase_sec: number;
      drift_offset: [number, number];
    };
    scratches: {
      active: boolean;
      preset_id: string;
      polarity: DefectPolarity;
      scratch_density: number;
      scratch_intensity: number;
      scratch_width: number;
      emulsion_color_scratches: number;
      dust_density: number;
      hair_fibers: number;
      seed: number;
      auto_randomize_seed: boolean;
    };
    textures: {
      active: boolean;
      preset_id: string;
      water_stains: number;
      chemical_stains: number;
      paper_creases: number;
      paper_grain: number;
      seed: number;
      auto_randomize_seed: boolean;
    };
  };
  analog_video: AnalogVideoParams;
  darkroom_toning: {
    active: boolean;
    preset_id: string;
    strength: number;
    shadow_tint: [number, number, number];
    highlight_tint: [number, number, number];
  };
  paper_frame: {
    active: boolean;
    preset_id: string;
    style: PaperFrameStyle;
    aspect_ratio: FrameAspectRatio;
    fit_mode: FrameFitMode;
    border_thickness: number;
    bottom_chin_extra: number;
    color_mode: FrameColorMode;
    custom_color_srgb: [number, number, number];
    paper_texture: number;
    inner_bevel: number;
    surface_finish: PaperSurfaceFinish;
    seed: number;
  };
  grain_style: { color_saturation: number };
  scanner_fx: {
    preset_id: string;
    light_noise_amount: number;
    shadow_noise_amount: number;
    chroma_noise_ratio: number;
    seed: number;
  };
  lut: {
    lut_id: string | null;
    lut_name: string | null;
    strength: number;
    placement: LutPlacement;
    input_space: LutColorSpace;
  };
  reference_grade: {
    active: boolean;
    strength: number;
    reference_name: string;
    [k: string]: unknown;
  };
  double_exposure: {
    active: boolean;
    preset_id: string;
    mode: DoubleExposureMode;
    swap_exposures: boolean;
    exp1_ev: number;
    exp2_ev: number;
    auto_balance_ev: boolean;
    sdr_highlight_expand: number;
    intermittency_decay: number;
    reciprocity_p: number;
    clayden_desensitize: number;
    pre_flash_fog: number;
    redscale_exp2: number;
    exp1_filter: OpticalColorFilter;
    exp1_filter_strength: number;
    exp2_filter: OpticalColorFilter;
    exp2_filter_strength: number;
    filter_factor_comp: boolean;
    second_film_profile: string | null;
    exp2_density_gamma: number;
    sandwich_density_balance: number;
    sandwich_base_layers: number;
    darkroom_enlarger_comp_ev: number;
    paper_split_ratio: number;
    fit_mode: DoubleExposureFitMode;
    offset_x: number;
    offset_y: number;
    scale: number;
    rotation_deg: number;
    flip_horizontal: boolean;
    flip_vertical: boolean;
    exp2_softness_sigma: number;
    splitzer_mode: SplitzerMode;
    splitzer_position: number;
    splitzer_feather: number;
    splitzer_swap: boolean;
  };
  export: {
    format: ExportFormat;
    jpeg_quality: number;
    output_color_space: WorkingColorSpace;
    backend: ExportBackend;
  };
}

export interface AnalogVideoParams {
  enabled: boolean;
  model: AnalogVideoModel;
  tape: {
    enabled: boolean;
    preset: TapePreset;
    seed: number;
    tape_speed: TapeSpeed;
    wear: number;
  };
  crt: {
    enabled: boolean;
    curvature: number;
    scanline_strength: number;
    scanline_count: number;
    aperture_grille: number;
    triad_columns: number;
    bloom: number;
    bloom_radius: number;
    vignette: number;
    phosphor_persistence: number;
  };
  vhs_phys: {
    preset: VhsPhysPreset;
    standard: VhsPhysStandard;
    seed: number;
    camera_tube: VhsTubeKind;
    extra_toml: string;
  };
}

export interface DamageLayerParams {
  enabled: boolean;
  amount: number;
  scale: number;
  size_balance: number;
  chromaticity: number;
  opacity: number;
}

export interface TemporalParams {
  seed: number;
  animate_grain: boolean;
  grain_hold_frames: number;
  film_shutter: { enabled: boolean; angle_deg: number };
  analog_video: AnalogVideoParams;
  film_breath: {
    enabled: boolean;
    period: number;
    length: number;
    exposure: number;
    contrast: number;
    color: number;
    impact: number;
  };
  gate_weave: {
    enabled: boolean;
    auto_zoom: boolean;
    period: number;
    length: number;
    scale: number;
    translate_x: number;
    translate_y: number;
    rotate_deg: number;
    translate_curve_x: number;
    translate_curve_y: number;
    rotate_curve: number;
    impact: number;
  };
  film_damage: {
    enabled: boolean;
    opacity: number;
    chromaticity: number;
    total_amount: number;
    period: number;
    length: number;
    period_jitter: boolean;
    amount_jitter: boolean;
    freeze: boolean;
    polarity: DefectPolarity;
    transport: { enabled: boolean; scratch_lifetime_frames: number; dust_lifetime_frames: number };
    dust: DamageLayerParams;
    hairs: DamageLayerParams;
    scratches: DamageLayerParams;
  };
}

export interface VideoInfo {
  width: number;
  height: number;
  fps: { num: number; den: number };
  frame_count?: number | null;
  duration_secs?: number | null;
  codec_name?: string | null;
  has_audio?: boolean;
  [k: string]: unknown;
}

export interface VideoSessionState {
  info: VideoInfo | null;
  loading: boolean;
  error: string | null;
  frame: number;
  trimIn: number;
  trimOut: number | null;
  temporal: TemporalParams;
  previewMaxDim: number;
  outputMaxDim: number | null;
  codec: string;
  crf: number;
  encoderPreset: string;
  audioCopy: boolean;
  parallelEncode: boolean;
  useHardwareEncoder: boolean;
  overwrite: boolean;
  loopEnabled: boolean;
  playing: boolean;
  lastPreviewFrame: number | null;
  lastPreviewMs: number | null;
  lastPreviewBackend: string | null;
}

export interface ProfileSummary {
  id: string;
  display_name: string;
  film_type: string;
  channel_model: string;
  usage: string;
  support: string;
  stage: string;
  target_print: string | null;
  development_times: number[];
  is_positive: boolean;
  is_bw: boolean;
  is_paper_or_print: boolean;
  is_user_override: boolean;
  is_approximate: boolean;
  antihalation: string;
}

export interface PresetSummary {
  id: string;
  name: string;
  path: string;
}

export interface LutEntry {
  id: string;
  display_name: string;
  filename: string;
  path: string;
  size: number;
  detected_space: LutColorSpace;
}

export interface SessionSummaryDto {
  id: number;
  path: string;
  displayName: string;
  mediaKind: MediaKind;
  rating: number;
  flagged: boolean;
  batchSelected: boolean;
  isDirty: boolean;
  hasThumb: boolean;
  thumbGen: number;
  imageDims: [number, number] | null;
}

export interface HistogramData {
  r: number[];
  g: number[];
  b: number[];
  luma: number[];
}

export interface ReferenceTransferControls {
  color_fidelity: number;
  apply_softness: boolean;
  softness_amount: number;
  apply_grain_halation: boolean;
  grain_halation_amount: number;
}

export interface ReferenceMatchCandidate {
  rank: number;
  film_id: string;
  film_name: string;
  print_profile: string | null;
  print_name: string | null;
  scan_film: boolean;
  score_pct: number;
  is_bw: boolean;
  is_positive: boolean;
  softness_delta: number;
  bloom_strength: number;
  estimated_grain_rms: number;
  estimated_halation_strength: number;
}

export interface ReferenceMatchReport {
  signature: {
    reference_name: string;
    source_width: number;
    source_height: number;
    color: {
      is_monochrome: boolean;
      black_floor?: number;
      white_ceiling?: number;
      contrast_spread?: number;
    };
    sharpness: { sharpness_score: number; bloom_strength: number };
    grain: { grain_rms_luma: number };
    halation: { halation_detected: boolean; halation_strength: number };
  };
  target_sharpness_score: number | null;
  candidates: ReferenceMatchCandidate[];
  elapsed_ms: number;
}

export interface UiPrefs {
  preset_name: string;
  language: AppLanguage;
  glass_opacity: number;
  ambient_bg_opacity: number;
  show_filmstrip: boolean;
  auto_check_app_updates: boolean;
  auto_download_app_updates: boolean;
  glass_ui: boolean;
  tactile_shadows: boolean;
  canvas_card_shadow: boolean;
  gpu_backend_pref: GpuBackendPref;
}

export interface HwEncodersDto {
  h264: string | null;
  h265: string | null;
  av1: string | null;
}

export interface AppUpdateStateDto {
  phase: "idle" | "checking" | "available" | "uptodate" | "downloading" | "ready" | "error" | string;
  progress: number;
  error: string | null;
  release: {
    tag_name: string;
    version: string;
    body?: string;
    html_url?: string;
    [k: string]: unknown;
  } | null;
  staged: { version?: string; tag_name?: string; [k: string]: unknown } | null;
  portableInstall: boolean;
}

export interface OverlayManifest {
  source_label?: string;
  updated_at?: string;
  profiles_count?: number;
  [k: string]: unknown;
}

export interface UiSnapshot {
  activeSessionId: number | null;
  mediaMode: MediaKind;
  sessions: SessionSummaryDto[];
  batchSelectedCount: number;
  recipe: StudioRecipe;
  activeFilmName: string;
  imageDims: [number, number] | null;
  rotatedDims: [number, number] | null;
  detectedIcc: WorkingColorSpace | null;
  video: VideoSessionState;
  canUndo: boolean;
  canRedo: boolean;
  undoCount: number;
  redoCount: number;
  hasUnsavedChanges: boolean;
  cropMode: boolean;
  cropDraft: CropParams;
  depthMapName: string | null;
  depthPreviewGen: number;
  depthEstimating: boolean;
  depthProvider: string | null;
  selectedPresetId: string | null;
  presets: PresetSummary[];
  luts: LutEntry[];
  filmCatalog: ProfileSummary[];
  printCatalog: ProfileSummary[];
  filmThumbGens: Record<string, number>;
  filmThumbOrigGen: number;
  presetThumbGens: Record<string, Record<string, number>>;
  hwEncoders: HwEncodersDto;
  referencePath: string | null;
  referenceBusy: boolean;
  referenceReport: ReferenceMatchReport | null;
  selectedMatchIndex: number | null;
  referenceControls: ReferenceTransferControls;
  refThumbGen: number;
  secondExposurePath: string | null;
  secondExposureDims: [number, number] | null;
  exp2ThumbGen: number;
  ambientGen: number;
  originalGen: number;
  processedGen: number;
  lastHistogram: HistogramData | null;
  lastRenderMs: number | null;
  lastBackend: string;
  activeGpuAdapter: string;
  exporting: boolean;
  exportProgress: number;
  statusMessage: string;
  errorMessage: string | null;
  prefs: UiPrefs;
  resolvedLang: string;
  overlayManifest: OverlayManifest | null;
  updaterRepo: string;
  updaterRemote: { tag_name: string; name: string; [k: string]: unknown } | null;
  updaterBusy: boolean;
  updaterStatus: string | null;
  appUpdate: AppUpdateStateDto;
  s9ExportSpace: LutColorSpace;
  s9ExportSize: number;
}

export interface FilmFormatPreset {
  id: string;
  label: string;
  short_label: string;
  width_mm: number;
  recommended_lens_blur_um: number;
  aspect_hint: string;
  description: string;
}

export interface BokehPreset {
  id: string;
  label: string;
  description: string;
  params: StudioRecipe["vintage_bokeh"];
}

export interface CaPreset {
  id: string;
  label: string;
  description: string;
  params: StudioRecipe["chromatic_aberration"];
}

export interface HalationPreset {
  id: string;
  label: string;
  description: string;
  active: boolean;
  halation_amount: number;
  halation_spatial_scale: number;
  scatter_amount: number;
  scatter_spatial_scale: number;
  halation_strength: [number, number, number];
  boost_ev: number;
  protect_ev: number;
}

export interface ScannerPreset {
  id: string;
  label: string;
  description: string;
  lens_blur: number;
  unsharp_mask: [number, number];
  white_correction: boolean;
  black_correction: boolean;
  white_level: number;
  black_level: number;
  glare_active: boolean;
  glare_percent: number;
  glare_roughness: number;
  glare_blur: number;
  scanner_fx: StudioRecipe["scanner_fx"];
}

export interface LightLeakPreset {
  id: string;
  label: string;
  description: string;
  params: StudioRecipe["analog_defects"]["light_leaks"];
}

export interface ScratchPreset {
  id: string;
  label: string;
  description: string;
  params: StudioRecipe["analog_defects"]["scratches"];
}

export interface TexturePreset {
  id: string;
  label: string;
  description: string;
  params: StudioRecipe["analog_defects"]["textures"];
}

export interface ToningPreset {
  id: string;
  label: string;
  description: string;
  params: StudioRecipe["darkroom_toning"];
}

export interface PaperFramePreset {
  id: string;
  label: string;
  description: string;
  params: StudioRecipe["paper_frame"];
}

export interface CropAspectInfo {
  preset: CropAspectPreset;
  id: string;
  i18n_key: string;
  ratio: number | null;
}

export interface StarterLook {
  id: string;
  label: string;
  subtitle?: string;
  description?: string;
  [k: string]: unknown;
}

export interface DoubleExposurePreset {
  id: string;
  label: string;
  description: string;
  mode: DoubleExposureMode;
  exp1_ev: number;
  exp2_ev: number;
  sdr_highlight_expand: number;
  intermittency_decay: number;
  reciprocity_p: number;
  clayden_desensitize: number;
  pre_flash_fog: number;
  redscale_exp2: number;
  exp1_filter: OpticalColorFilter;
  exp1_filter_strength: number;
  exp2_filter: OpticalColorFilter;
  exp2_filter_strength: number;
  filter_factor_comp: boolean;
  sandwich_density_balance: number;
  sandwich_base_layers: number;
  darkroom_enlarger_comp_ev: number;
  paper_split_ratio: number;
}

export interface BootstrapPayload {
  version: string;
  snapshot: UiSnapshot;
  translations: Record<string, string>;
  filmFormats: FilmFormatPreset[];
  bokehPresets: BokehPreset[];
  caPresets: CaPreset[];
  halationPresets: HalationPreset[];
  scannerPresets: ScannerPreset[];
  lightLeakPresets: LightLeakPreset[];
  scratchPresets: ScratchPreset[];
  texturePresets: TexturePreset[];
  toningPresets: ToningPreset[];
  framePresets: PaperFramePreset[];
  cropAspects: CropAspectInfo[];
  starterLooks: StarterLook[];
  doubleExposurePresets: DoubleExposurePreset[];
}

export type AppTab = "catalog" | "develop" | "match" | "double" | "export";
export type ModuleId =
  | "film"
  | "optics"
  | "grain"
  | "match"
  | "double"
  | "frame"
  | "video"
  | "scan_defects"
  | "lut";

export interface FrameRgba {
  width: number;
  height: number;
  data: Uint8ClampedArray;
}

export function profileCategory(p: ProfileSummary): "color_negative" | "slide" | "cinema" | "bw" | "paper_print" {
  if (p.is_paper_or_print) return "paper_print";
  if (p.is_bw) return "bw";
  if (p.is_positive) return "slide";
  const u = (p.usage || "").toLowerCase();
  if (
    u === "cinema" ||
    u === "cine" ||
    p.id.includes("vision3") ||
    p.id.includes("verita") ||
    p.id.includes("eterna") ||
    p.id.includes("exr_") ||
    p.id.includes("f64d") ||
    p.id.includes("reala_500d")
  ) {
    return "cinema";
  }
  return "color_negative";
}
