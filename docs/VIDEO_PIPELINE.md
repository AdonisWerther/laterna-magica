# Video-Pipeline (`spektrafilm-video`)

Stand: 30.12.2026 · **Laterna Magica v1.0.3**

> **Integriert & vereinheitlicht in Laterna Magica (v1.0.3):** Der frühere
> eigenständige Prototyp *Video Magica* wurde vollständig in **Laterna Magica**
> (`LaternaMagica.exe`) überführt und entfernt. Zusätzlich wurden
> `analog_video` (`ntsc-rs` + CRT) und `vhs_phys` (`vhsphys-core`) nach
> `spektrafilm-studio` / `StudioRecipe.analog_video` verschoben, sodass sie
> einheitlich für **Fotos und Videos** funktionieren (inkl. 100 %-Export,
> Tiled-Export post-stitch, Presets & Undo/Redo). Dynamische Pre-Film-
> Lichtlecks (`Static`, `DoorSealDrift`, `ReelPulse`, `FilmBurnFlash`,
> `LightPiping`), Polaritätswahl (`Auto`/`Bright`/`Dark`/`Mixed`) sowie
> echte S/W-Monochromie für Film Damage & Film Breath, `paper_frame`-Support
> mit geraden `yuv420p`-Dimensionen, Doppelbelichtung und Live-Histogramm
> stehen ebenfalls nahtlos im Video-Modus bereit.

Diese neue Workspace-Crate ergänzt Laterna Magica um eine **clip-basierte
Video-Verarbeitung**: Video dekodieren → pro Frame die bestehende
Spektrafilm-/LUT-/Optik-Pipeline rendern → temporale Filmeffekte anwenden →
mit Audio als Video encodieren.

## Wichtige Einordnung

Die installierte **Dehancer Desktop**-App ist ein Foto-Editor. In ihrer
ausführbaren Datei gibt es **keinen Video-Import, keinen Video-Export, keine
Timeline, kein Trimming und keine Audiospur**; FFmpeg/QtMultimedia werden dort
nur für den Tutorial-Player (`QuickGuide.mp4`) verwendet. Die eigentliche
Dehancer-Video-Verarbeitung steckt in den separaten NLE-Plugins (DaVinci,
Premiere/AE usw.), die nicht mitinstalliert sind.

Aus Dehancer Desktop übernehmbar sind daher nur die **geteilten temporalen
Effektideen und Parameterfelder** aus den Presets bzw. dem eingebetteten
OpenCL-Kernelsatz:

- Film Breath (`period`, `length`, Exposure-/Contrast-/Color-Impact)
- Gate Weave (`period`, `length`, `auto_zoom`, `scale`, Translation, Rotation,
  Kurven-Impacts)
- Film Damage (`period`, `length`, Jitter, Freeze, Dust/Hairs/Scratches)
- Korn mit Zeitparameter (`timer` in den Grain-Kerneln)
- Overscan-/Gate-Masken als eigene spätere Ausbaustufe

Die Video-I/O-Schicht, Frame-Clock, Trim-Logik, Temporal-Kurven, Audio-Copy und
der Encoder sind in dieser Crate **neu in Rust** entworfen. Die Effektkurven
sind eine saubere, deterministische Interpretation der Parameter; die
Original-Hostformeln für `period`/`length`/`impact` waren aus der installierten
Foto-App nicht ableitbar.

## Architektur

```
FFmpeg (ffmpeg/ffprobe CLI)
  │  rgb48le-Rohframes, 16 Bit
  ▼
FfmpegFrameSource ──► rgb48le_to_linear_rec2020 (ImageBuf, linear BT.2020)
  │
  ▼
StudioEngine::render_image_cancellable
  │  bestehendes StudioRecipe: Film, LUT, Optik, Grain, Halation, Scans …
  │  + pro Frame: Grain-Seed aus TemporalParams
  ▼
FrameMotion::apply
  │  1. Film Breath  (lineare Belichtungs-/Farb-/Kontrastmodulation)
  │  2. Gate Weave   (inverse bilineare Warp-Transformation, Auto-Zoom)
  │  3. Film Damage  (deterministische Scratch/Dust/Hair-Overlays je Event)
  │  (optional: Film-Shutter-Integration vor dem Look, siehe Phase B)
  ▼
AnalogVideoProcessor (optional, Phase D)
  │  ntsc-rs + CRT-Optik (schnell) ODER vhs-phys (physikalisches FM-/Band-/Deck-/CRT-Modell, Streaming)
  ▼
linear_rec2020_to_rgb48le (Anzeige-sRGB/BT.709, 16 Bit)
  │
  ▼
FfmpegFrameEncoder ──► H.264/HEVC/ProRes/NVENC + optionale Audio-Kopie
  (optional: begrenzte Encoder-Queue im Worker-Thread, Phase C)
```

### Crate-Aufbau

| Datei | Inhalt |
|---|---|
| `src/timeline.rs` | `ClipRange`, `FrameTime`, `TimelinePlan`, `scaled_dimensions` |
| `src/color.rs` | 16-Bit-RGB-Video ↔ lineares BT.2020, Quantisierung |
| `src/ffmpeg.rs` | Tool-Discovery, `ffprobe`-Parsing, Decoder-/Encoder-Pipes |
| `src/motion.rs` | `TemporalParams`, Film Breath, Gate Weave, Film Damage, Grain-Seed |
| `src/shutter.rs` | `ShutterParams`, lineare Shutter-/Belichtungsintegration (`angle_deg`) |
| `src/process.rs` | `render_video_file`-Wrapper, `render_video_frame_linear`, Konfiguration/Summary |
| `src/session.rs` | `PreparedVideoSession`, `PreparedVideoFrame`, Clip-AE-Vermessung, Session-Cache, asynchroner Frame-Sink (`parallel_encode`) |
| `src/analog_video.rs` | Phase D: `AnalogVideoParams`/`AnalogVideoProcessor`, VHS/NTSC-Presets (via `ntsc-rs`) und CRT-Optik |
| `src/vhs_phys.rs` | Phase D: physikalischer `vhsphys-core`-Wrapper (Streaming, TV-Normen, Presets, Röhren, Raster-Resampling) |
| `third_party/ntsc-rs/` | Lizenztexte der gepinnten `ntsc-rs`-Abhängigkeit (MIT/ISC/Apache-2.0) |
| `tests/ffmpeg_pipeline.rs` | End-to-End-Tests mit FFmpeg (skippen automatisch, wenn FFmpeg fehlt) |
| `tests/grain_seed.rs` | Prüft, dass der neue Korn-Seed das physikalische Korn wirklich ändert |
| `tests/session.rs` | Session-Wiederverwendung, Wrapper-Parität, Clip-AE-Lock und Preview-Rahmenprüfung |
| `crates/spektrafilm-gui/src/tabs/video.rs` | Phase C: Video-Tab (Clip, Timeline/Trim, temporale Effekte, Analog-Video, Export) |

Zusätzlich wurde in `GrainParams` (`spektrafilm-core`) ein rückwärtskompatibles
Feld `seed: u32` ergänzt (Default `0` = bisheriges statisches Korn). Die
Pipeline, der CPU-Kornpfad und die bereits vorhandenen `base_seed`-Uniforms von
WGSL/CUDA nutzen es jetzt gemeinsam. Damit kann die Video-Schicht pro Frame
einen neuen Seed setzen, ohne die Korn-Physik zu duplizieren.

## Funktionsumfang

- **Decoding:** SDR-Video über `ffmpeg`, 16-Bit-`rgb48le`, automatische
  Rotation über FFmpeg, konstante Bildrate (CFR). HDR (PQ/HLG) wird mit klarer
  Fehlermeldung abgelehnt; VFR ist kein eigener Modus und wird nur über die von
  `ffprobe` gemeldete Durchschnittsbildrate behandelt.
- **Trimming:** exakte Frame-Grenzen (`ClipRange { start_frame, frame_count }`),
  inklusive Audio-Seek und Audio-/Video-Längenabgleich.
- **Look:** vollständiges bestehendes `StudioRecipe` pro Frame über
  `StudioEngine` (GPU `wgpu` oder CPU-Referenz).
- **Temporale Effekte:** Film Breath, Gate Weave, animierter Film Damage sowie
  animiertes physikalisches Spektralkorn.
- **Kinofilm (Phase B):** opt-in Shutter-Integration in linearem Licht,
  transportgerechte Defekt-Lebensdauern (persistente Kratzer, kurzlebiger
  Gate-Staub) sowie digitaler DI-Direktscan für Negative
  (`direct_negative_scan`) neben dem bestehenden Kino-Printpfad (z. B.
  Vision3/Eterna → 2383/2393/2302).
- **Audio:** standardmäßig Stream-Copy der ersten Audiospur (`AudioMode::Copy`),
  abschaltbar.
- **Encoder:** FFmpeg-CLI mit `libx264` als Default, optional `libx265`,
  `prores_ks`, beliebige weitere FFmpeg-Encoder über `video_codec` und
  `extra_args`; `yuv420p` als Default für maximale Player-Kompatibilität.
- **Hardware-Encoder (Phase C):** `h264_nvenc`, `hevc_nvenc`, `av1_nvenc`
  werden mit NVENC-Presets (`p1…p7`), `-tune hq` und VBR-CQ (`-rc vbr -cq <crf> -b:v 0`)
  angesprochen; CLI `--hardware-encode` mappt `libx264`/`libx265` auf die
  NVENC-Varianten. Die tatsächliche Verfügbarkeit hängt von FFmpeg-Build,
  GPU-Treiber und Hardware ab (in dieser Umgebung mit RTX 3090 verifiziert).
- **Overlappender Encoder (Phase C):** Standardmäßig schreibt ein eigener
  Thread (`spektrafilm-video-encode`) die Farbkonvertierung und FFmpeg-stdin
  mit einer begrenzten Queue (2 Frames), während der nächste Frame bereits
  dekodiert/gerendert wird. `parallel_encode = false` bzw. CLI
  `--sequential-encode` stellt den synchronen Pfad wieder her.
- **GUI (Phase C):** `Video`-Tab mit Datei öffnen/Drop, Metadaten, Scrub-Slider,
  In/Out-Trim, temporalen Reglern, Analog-Video-Reglern und Export-Dialog;
  Vorschau läuft über einen dedizierten Session-Worker mit 70-ms-Debounce und
  nutzt `PreparedVideoSession::render_source_frame` (kein Echtzeit-Playback).
- **Analoges Video (Phase D):** Opt-in `TemporalParams.analog_video` mit zwei
  Backends: `ntsc_rs` (schnelle `ntsc-rs`-Bandkette + eigene CRT-Stufe) und
  `vhs_phys` (physikalisches `vhsphys-core`-Modell für NTSC/PAL/PAL-60 mit
  Streaming-Lookahead und optionalen Kamera-Röhren). Siehe Abschnitt „Phase D“.
- **Auto-Exposure:** Bei aktivem Film-Stage und `camera.auto_exposure = true`
  wird die Belichtung einmal am ersten Frame des Ausschnitts auf derselben
  Arbeitsauflösung und Vorverarbeitung wie im Engine gemessen. Der EV wird für
  alle Frames über `StudioEngine::render_image_with_locked_ae` direkt als
  linearer `2^EV`-Faktor auf die vorverarbeitete Szene angewendet;
  `camera.exposure_compensation_ev` bleibt unangetastet, damit die
  Print-Exposure-Kompensation den Lock nicht neutralisiert. Abschaltbar über
  `stabilize_auto_exposure = false` bzw. CLI `--per-frame-auto-exposure`.
- **Abbruch:** `AtomicBool`-Cancellation stoppt Decoder/Encoder und entfernt
  unvollständige Ausgabedateien.

## Verwendung als Bibliothek

```rust
use std::sync::atomic::AtomicBool;
use spektrafilm_studio::{StudioEngine, StudioRecipe, UserStore};
use spektrafilm_video::{
    render_video_file, AudioMode, ClipRange, EncodeConfig, TemporalParams, VideoRenderConfig,
};

let engine = StudioEngine::new("data")?;
let store = UserStore::default_portable_near_exe();
let look: StudioRecipe = /* StudioRecipe::from_json_str(...) */;
let cancel = AtomicBool::new(false);

let config = VideoRenderConfig {
    temporal: TemporalParams {
        seed: 20261229,
        animate_grain: true,
        grain_hold_frames: 1,
        ..TemporalParams::default()
    },
    range: ClipRange::new(0, None),        // ganzer Clip
    max_dim: None,                         // 100 % Auflösung; Some(960) für Vorschau
    backend: None,                         // Backend aus dem Recipe
    encode: EncodeConfig::default(),       // libx264, CRF 18, yuv420p
    audio: AudioMode::Copy,
    overwrite: false,
    stabilize_auto_exposure: true,
    parallel_encode: true,
    ffmpeg_dir: None,                      // oder Some(PathBuf) zum FFmpeg-bin-Ordner
};

let summary = render_video_file(
    "input.mp4".as_ref(),
    "output.mp4".as_ref(),
    &look,
    &config,
    &engine,
    &store,
    Some(&cancel),
    |progress| {
        // progress.output_frame, progress.total_frames, progress.source_frame, progress.fps
    },
)?;
```

Für Scrubbing/Preview einzelner Frames gibt es außerdem
`render_video_frame_linear(input, source_frame, &recipe, &temporal, max_dim,
backend, &engine, &store, ffmpeg_dir)`. Sie liefert ein lineares
Rec.2020-`ImageBuf` zurück.

## Prepared Video Session (Phase A)

`PreparedVideoSession::prepare(input, &recipe, &config, &engine, &store)`
erledigt alle clipweiten Vorarbeiten **einmal**:

- FFmpeg-Tool-Discovery, `ffprobe`, Timeline-/Trim-Plan, Ausgabegröße und
  Audio-/Backend-Entscheidung,
- einmalige Messung des Clip-Auto-Exposure-Locks auf dem ersten Frame des
  Ausschnitts (gleiche Arbeitsauflösung/Vorverarbeitung wie im Engine),
- Anlegen eines `PreparedStudioRender`-Sessionscaches der `StudioEngine`.

Der Sessionscache hält geparste Film-/Print-Profile (inkl. Papierbasis bei
aktivem Papierrahmen), geladene User-LUTs und die kalibrierte Spektral-
`Pipeline` (TC-LUT, Spektral-/Print-Kalibrierung, Neutralfilter). Pro Frame
werden nur noch Grain-Seed und ggf. der Mono-Override aktualisiert sowie die
temporalen Kurven (`Film Breath → Gate Weave → Film Damage`) ausgewertet.
Ändert sich ein kalibrierungsrelevanter Rezeptwert, wird die Pipeline über den
Cache-Key neu gebaut; `PreparedStudioRender::clear_cache()` leert den Cache
z. B. nach Overlay-/Dateiänderungen.

```rust
use spektrafilm_video::{PreparedVideoSession, ClipRange, VideoRenderConfig};

let config = VideoRenderConfig {
    range: ClipRange::new(24, Some(240)),
    ..VideoRenderConfig::default()
};
let mut session = PreparedVideoSession::prepare(
    "input.mp4".as_ref(),
    &look,
    &config,
    &engine,
    &store,
)?;

// Vorschau/Scrubbing mit demselben Clip-Look und AE-Lock:
let preview = session.render_source_frame(48, None)?;

// Kompletter Export; Session ist wiederverwendbar:
let summary = session.render_to_file(
    "out.mp4".as_ref(),
    None,
    |progress| { /* ... */ },
)?;
```

`render_video_file(...)` ist nur noch ein dünner Wrapper um
`PreparedVideoSession::prepare` + `render_to_file`. `render_video_frame_linear`
bleibt als kompatibler, sessionloser Einzelframe-Helfer erhalten; für
GUI-Scrubbing sollte die Session direkt verwendet werden.

### Benchmarks

`scripts/benchmark_video.ps1` erzeugt synthetische Testclips und misst die
Matrix Auflösung × Bildrate × Backend über die `render-video --json`-Ausgabe:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\benchmark_video.ps1 `
  -Recipe C:\path\to\film-recipe.json `
  -Resolutions 640x360,1280x720,1920x1080 `
  -Fps 24,30,60 -Backends gpu,cpu-f64 -Frames 6 -Repeats 3 `
  -FfmpegDir C:\tools\ffmpeg\bin -OutDir .\benchmark-results -Label after
```

Das Skript schreibt `benchmark-<Label>.csv`/`.jsonl` unter `logs/` und
berechnet Median/Min/Max pro Fall; es benötigt FFmpeg/FFprobe. Die
Benchmark-Ergebnisse stehen in `docs/VIDEO_PIPELINE.md` im Abschnitt
„Messwerte Phase A".

### Messwerte Phase A (2026-12-29)

Messaufbau: synthetischer `testsrc2`-Clip, 6 Frames pro Lauf, `libx264`
`veryfast`/CRF 18, `yuv420p`, ohne Audio; Film-Rezept `kodak_portra_400`
(Standard-Print, Korn aktiv, Auto-Exposure gelockt); 3 Wiederholungen pro Fall,
Median; Windows-Host mit NVIDIA RTX 3090 (`wgpu`), `cpu-f64` = CPU-Referenz.
Baseline = Commit `a88462d` (Pipeline-/Profil-Neubau pro Frame), Nachher =
Prepared Session mit Session-Cache. Ausgegeben sind ms/Frame (kleiner ist
besser); alle Zwischenlösungen waren untereinander byte-identisch
(SHA-256 der 24-fps-MP4s für GPU/CPU und alle drei Auflösungen gleich).

| Auflösung | Backend | 24 fps | 30 fps | 60 fps | Änderung ggü. Baseline (24 fps) |
|---|---|---:|---:|---:|---:|
| 640×360 | GPU `wgpu` | 43,50 ms | 43,50 ms | 43,33 ms | 64,50 → 43,50 ms (−32,6 %) |
| 640×360 | CPU `f64` | 250,67 ms | 249,33 ms | 249,00 ms | 298,83 → 250,67 ms (−16,1 %) |
| 1280×720 | GPU `wgpu` | 107,00 ms | 106,33 ms | 105,67 ms | 125,83 → 107,00 ms (−15,0 %) |
| 1280×720 | CPU `f64` | 837,33 ms | 851,50 ms | 890,17 ms | 857,67 → 837,33 ms (−2,4 %) |
| 1920×1080 | GPU `wgpu` | 214,67 ms | 209,17 ms | 207,00 ms | 223,83 → 214,67 ms (−4,1 %) |
| 1920×1080 | CPU `f64` | 1895,50 ms | 1850,50 ms | 1858,67 ms | 1840,50 → 1895,50 ms (+3,0 %, Messrauschen) |

Einordnung: Der Cache entfernt die konstante Kalibrierungs-/Profil-Last pro
Frame. Das bringt bei kleiner Auflösung auf GPU 30–35 % und bei 720p rund
14 %; bei 1080p dominiert die eigentliche Spektralentwicklung pro Frame, dort
sind es 4–7 %. Der CPU-Referenzpfad ist ab 720p praktisch unverändert, weil
dort die Stufenberechnung pro Frame dominiert. Die Werte sind **keine**
4K/60-Echtzeit-Zusage: dafür bleiben persistente GPU-Puffer/Tabellen und ein
asynchroner Frame-Graph nötig (nächste Ausbaustufe).

## Verwendung über die CLI

FFmpeg/FFprobe müssen entweder im `PATH` liegen, über
`SPEKTRAFILM_FFMPEG_DIR` gesetzt sein oder per `--ffmpeg-dir` übergeben werden.
Alternativ können `SPEKTRAFILM_FFMPEG` und `SPEKTRAFILM_FFPROBE` auf die beiden
Binaries zeigen.

```powershell
# Clip inspectieren
spektrafilm video-probe --input clip.mp4 --ffmpeg-dir C:\tools\ffmpeg\bin --json

# Clip rendern (Beispiel: 240 Frames ab Frame 24, 1080p-H.264, Audio kopieren)
spektrafilm render-video `
  --input clip.mp4 `
  --output clip-grade.mp4 `
  --preset mein-look `
  --motion motion.json `
  --start-frame 24 --frame-count 240 `
  --video-codec libx264 --crf 18 --encoder-preset medium --pixel-format yuv420p `
  --ffmpeg-dir C:\tools\ffmpeg\bin `
  --overwrite --json
```

`--recipe <datei.sfrecipe.json>` kann wie bei `render` statt `--preset` genutzt
werden. Mit `--max-dim 960` entsteht schnell eine Vorschau; `--no-audio`
unterdrückt die Audiospur; `--per-frame-auto-exposure` schaltet den
Auto-Exposure-Lock ab. `--hardware-encode` mappt `libx264`/`libx265` auf
`h264_nvenc`/`hevc_nvenc` (bzw. lässt einen explizit gesetzten NVENC-Codec
unverändert); `--sequential-encode` deaktiviert die Encoder-Thread-Queue.

### Motion-JSON

Alle Felder sind optional (`#[serde(default)]`), unbekannte Effekte bleiben aus.
Ein vollständiges Beispiel:

```json
{
  "seed": 20261229,
  "animate_grain": true,
  "grain_hold_frames": 1,
  "film_shutter": {
    "enabled": false,
    "angle_deg": 180.0
  },
  "film_breath": {
    "enabled": true,
    "period": 3,
    "length": 24,
    "exposure": 10.0,
    "contrast": 10.0,
    "color": 10.0,
    "impact": 100.0
  },
  "gate_weave": {
    "enabled": true,
    "auto_zoom": true,
    "period": 3,
    "length": 24,
    "scale": 1.0,
    "translate_x": 0.0,
    "translate_y": 0.0,
    "rotate_deg": 0.0,
    "translate_curve_x": 10.0,
    "translate_curve_y": 10.0,
    "rotate_curve": 5.0,
    "impact": 100.0
  },
  "film_damage": {
    "enabled": false,
    "opacity": 100.0,
    "chromaticity": 100.0,
    "total_amount": 0.0,
    "period": 1,
    "length": 120,
    "period_jitter": true,
    "amount_jitter": true,
    "freeze": true,
    "transport": {
      "enabled": false,
      "scratch_lifetime_frames": 48,
      "dust_lifetime_frames": 2
    },
    "dust":    { "enabled": true, "amount": 4.0, "opacity": 100.0, "scale": 50.0, "chromaticity": 100.0 },
    "hairs":   { "enabled": true, "amount": 4.0, "opacity": 100.0, "scale": 50.0, "chromaticity": 100.0 },
    "scratches": { "enabled": true, "amount": 2.0, "opacity": 100.0, "scale": 20.0, "chromaticity": 100.0 }
  },
  "analog_video": {
    "enabled": false,
    "model": "ntsc_rs",
    "tape": {
      "enabled": true,
      "preset": "vhs_good",
      "seed": 0,
      "tape_speed": "sp",
      "wear": 1.0
    },
    "crt": {
      "enabled": true,
      "curvature": 0.08,
      "scanline_strength": 0.15,
      "scanline_count": 240.0,
      "aperture_grille": 0.0,
      "triad_columns": 240.0,
      "bloom": 0.15,
      "bloom_radius": 0.012,
      "vignette": 0.12,
      "phosphor_persistence": 0.0
    },
    "vhs_phys": {
      "preset": "worn",
      "standard": "ntsc",
      "seed": 1,
      "camera_tube": "off",
      "extra_toml": ""
    }
  }
}
```

### Semantik der temporalen Parameter

- `period`: Anzahl Frames bis zum nächsten neuen Zufallsknoten (>= 1).
- `length`: gewünschte Schleifenlänge in Frames; die effektive Schleife ist
  `floor(max(length, period) / period) * period` Frames. Alle Kurven sind
  periodisch und deterministisch aus `seed` und `source_index` abgeleitet.
  Dadurch stimmen Vorschaubild und finaler Export eines Frames überein, auch
  wenn der Clip vorne getrimmt wurde.
- `impact`: Gesamtstärke in Prozent (0 = aus, 100 = volle Stärke).
- **Film Breath:** Exposure in EV, Contrast als Potenz um 18 % lineares Grau,
  Color als mittelwertfreie RGB-Verstärkung. Es findet nach dem Studio-Look
  statt. Maximalwerte bei 100 %: ca. ±0,45 EV, ±30 % Kontrast, ±18 % relative
  Farbkanalverstärkung.
- **Gate Weave:** Positive `translate_x`/`translate_y` verschieben das Bild
  nach rechts/unten; positive Rotation dreht im Uhrzeigersinn. `auto_zoom`
  berechnet exakt den Zoom, der alle vier Bildecken im Quellbild hält (inkl.
  Pixelzentren-Toleranz). Ohne Auto-Zoom werden außerhalb des Quellbilds
  schwarze Pixel geschrieben. Die Transformation entspricht der Mathematik des
  `kernel_gate_weave`-Resamplings (saubere Rust-Neuimplementierung).
- **Film Damage:** Nutzt den bestehenden deterministischen Scratch/Dust/Hair-
  Generator von Laterna Magica. Die Dehancer-artigen Layer-Parameter werden
  darauf abgebildet: Dust/Hairs-Dichte ≈ `amount/16`, Scratch-Dichte ≈
  `amount/8`, Scratch-Breite aus `scale`, Farbanteil aus `chromaticity`,
  globale Opacity/`total_amount`/`amount_jitter` als Dichtemultiplikator.
  `period_jitter` variiert die Event-Grenzen; `freeze` hält ein Event für den
  ganzen Clip. Für Dust/Hairs ist `scale` derzeit ohne Wirkung. Ist aktives Film Damage eingeschaltet, wird die statische
  Foto-Scratch-Stufe des Recipes automatisch deaktiviert, damit keine doppelten
  Defekte entstehen. `size_balance`/`negative_balance` sind reserved.
- **Transport-Defekte (`film_damage.transport.enabled`):** Schaltet den
  Dehancer-artigen gemeinsamen Event-Scheduler für Defekte ab und verwendet
  getrennte, deterministische Lebensdauern aus `source_index`: Kratzer bleiben
  für `scratch_lifetime_frames` an derselben lateralen Filmposition (Seed pro
  Event, optionaler Amount-Jitter), während Gate-Staub/Haare unabhängig nach
  `dust_lifetime_frames` wechseln. Kratzer werden zuerst, danach Dust/Hairs
  gerendert. Ohne Aktivierung bleibt das bisherige Verhalten unverändert.
- **Film Shutter (`film_shutter`):** Opt-in-Integration der Belichtung über
  benachbarte Quellframes in linearem BT.2020. Bei gleicher Bildrate entspricht
  die Verschlusszeit `angle_deg/360°` einem Frameintervall; die Gewichte für
  Vor-/Aktuell-/Folgeframe sind `(h/4, 1−h/2, h/4)` mit `h = 0.5·angle_deg/360°`
  (180°: 0.0625/0.875/0.0625; 360°: 0.125/0.75/0.125; 0°: Identität). Fehlende
  Nachbarn an Clip-/Trim-Grenzen werden in den aktuellen Frame gefaltet
  (Edge-Extension); die Bildhelligkeit bleibt erhalten. Die Quellframes werden
  als instantane lineare Abtastwerte behandelt; eigene Blur-/Shutter-Integration
  digitaler Quellen ist ggf. separat zu berücksichtigen.
- **Korn:** Bei `animate_grain = true` erhält jeder Frame (bzw. jede Gruppe von
  `grain_hold_frames` Frames) einen neuen Seed im bestehenden physikalischen
  Spektralkorn. `animate_grain = false` lässt den Seed im Recipe unverändert
  (Default 0 = statisches Muster). Der Seed ist an `source_index` gebunden
  (nicht an Timeline-Position, fps oder Uhrzeit), sodass Trim/Preview denselben
  Filmframe-Kornrealisierung entsprechen; `grain_hold_frames > 1` hält das Korn
  über mehrere Frames (Korrelationsregler).

## Phase B – Kinofilm

### Printpfad und Printer-Timing

Die gebündelten Kino-Negativprofile (z. B. `kodak_vision3_50d/250d/500t`,
`fujifilm_eterna_*`, `kodak_exr_100t`) tragen `target_print: "kodak_2383"` und
laufen ohne weiteres Zutun über den physikalischen Negative→Printfilm→Scan-Pfad
(`kodak_2393`, `kodak_2302` und Eterna-CP-Profile sind ebenfalls vorhanden).
Printer-Timing nutzt die bestehenden Enlarger-Regler (`enlarger.print_exposure`,
`y_filter_shift`/`m_filter_shift`, `y_filter_neutral`/`m_filter_neutral`,
`preflash_exposure`) für Belichtung und Farbbalance; bei Negativ-Printfilm
ergibt geringere Druckbelichtung ein helleres Positiv.

### Digitaler Negativ-Direktscan (DI)

`StudioRecipe.direct_negative_scan = true` (Default `false`, serde-kompatibel)
aktiviert für Negativfilme einen virtuellen DI-Scanner statt des optischen
Drucks: Die entwickelten normierten Farbstoffdichten werden pro Kanal um ihr
Kennlinienmaximum invertiert (`d_inv = Dmax − d`) und gegen eine neutrale
18-%-Grau-Referenz per spektraler Newton-Kalibrierung ausbalanciert; der
Scanbasiswert (Orange-Mask) wird dabei wie bei einer Scanner-Weißkalibrierung
zu null gesetzt. Das Ergebnis ist ein flaches, neutrales Positiv-Scanbild
(„Scan-only“, gedacht für anschließendes Grading), das sich vom kontrastreicheren
2383-Printpfad unterscheidet. Bei Positiv-/Umkehrfilmen bleibt die Option
wirkungslos (deren direkter Scan ist bereits der Standard).

```json
{
  "mode": "spektrafilm",
  "film_profile": "kodak_vision3_250d",
  "print_profile": null,
  "scan_film": false,
  "direct_negative_scan": true
}
```

Grenzen des DI-Pfads: Der Modus ist für den Standard-`Spektrafilm`-/
`SpektrafilmPlusLut`-Pfad gedacht (nicht für Darkroom-Doppelbelichtungsmodi),
umgeht den fusionierten GPU-Resident-Chain-Fastpath (nutzt aber weiterhin die
GPU-Stufen-Backends) und ist eine physikalisch motivierte Scanner-Näherung ohne
profil-spezifische Scanner-LUT; nicht belegte Profil-/Sensordaten bleiben
`[APPROX]`.

## Phase C – Performance, Hardware-Encoder und GUI

### Asynchroner Encoder (FrameSink)

`FfmpegFrameEncoder::write_frame` konvertiert den linearen Rec.2020-Frame in
16-Bit-`rgb48le` (CPU, Rayon) und schreibt ihn in FFmpegs stdin. Seit Phase C
übernimmt das standardmäßig ein eigener Thread (`spektrafilm-video-encode`):
Der Render-Thread übergibt fertige `ImageBuf`-Frames über eine begrenzte
`sync_channel`-Queue (Kapazität 2) an den Encoder-Thread. Dadurch überlappen
Farbkonvertierung, Pipe-Schreiben und FFmpeg-Encoding mit dem nächsten
Decode-/Render-Schritt. `VideoRenderConfig.parallel_encode = false` (CLI
`--sequential-encode`) schaltet auf den synchronen Pfad um; beide Pfade sind
im Test `parallel_encode_matches_sequential_output_frame_for_frame` frameweise
identisch. Encoder-/Pipe-Fehler werden aus dem Thread propagiert; Abbruch
sendet ein `Abort`-Signal, beendet FFmpeg und entfernt die unvollständige
Ausgabedatei.

Die Queue entkoppelt bislang nur den Encoder. Decode → Studio-Look →
temporale Effekte bleiben pro Frame sequenziell im Render-Thread.

### NVENC-Hardware-Encoding

`EncodeConfig.video_codec` akzeptiert `h264_nvenc`, `hevc_nvenc` und
`av1_nvenc`. Für diese Codecs übersetzt `FfmpegFrameEncoder::open` die
x264/x265-Presetnamen auf NVENC-Presets (`p1`…`p7`, Default `p4`), setzt
`-tune hq` und übernimmt `crf` als VBR-CQ (`-rc vbr -cq <crf> -b:v 0`; bei
CQ 0 ohne Rate-Limit-Argument). Die CLI-Option `--hardware-encode` mappt
`libx264` → `h264_nvenc` und `libx265` → `hevc_nvenc`; im GUI sind die
NVENC-Codecs direkt im Codec-Menü wählbar. Voraussetzungen sind ein
FFmpeg-Build mit NVENC und eine passende NVIDIA-GPU/Treiber; ohne Hardware
schließt der Encoder mit FFmpeg-Stderr und räumt die Ausgabedatei auf.

### GPU-/CPU-Cache und verbleibende Grenzen

Die Phase-A-Session cacht bereits FFmpeg-Tools, Probe/Timeline, Clip-AE-Lock,
geparste Profile, User-LUTs und die kalibrierte Spektral-`Pipeline`. In
Phase C kommen drei weitere Optimierungen hinzu:

- **Allokationsfreier Pipeline-Key:** `run_spektrafilm_core` bildet den
  Cache-Key nicht mehr per `serde_json::to_string` pro Frame. Stattdessen
  werden die kalibrierungsrelevanten `RuntimeParams` (Grain-Seed temporär 0)
  über einen dualen 128-Bit-FNV-Fingerprint (`FingerprintHasher` mit eigenem
  `serde::Serializer`, typgetaggter Feldkodierung und NaN-Kanonisierung)
  gehasht; Profil-/Printnamen, Overlay-Pfad, effektives Datenverzeichnis,
  `effective_scan_film` und `mono_override` werden zusätzlich exakt
  verglichen (`CorePipelineKey`). Der Key ist stabil gegenüber Feld-Seed-
  Änderungen und sensitiv für EV-, Look- und String-Änderungen (Tests in
  `engine::cache_key_tests`).
- **Gecachte CPU-Tabellen der GPU-Resident-Kette:** `Pipeline::prepare_resident_chain`
  erzeugt ein `PreparedResidentChain` mit allen auflösungs-/lookabhängigen
  Tabellen und Parametern (Front-Matrizen/TC-LUT, Film-/Print-Kurven,
  Sensitivitäten, Halation, DIR-Coupler, Grain-Plan, Glare, Gamut, Unsharp,
  Diffusion). `PreparedStudioRender` hält die Kette auflösungs-keyed in
  `ResidentChainCache` und ruft pro Frame nur noch
  `render_resident_borrowed` mit aktuellem Grain-Seed/Monochrome auf;
  Auto-Exposure-Messung (falls aktiv) und Belichtungsmatrix-Faltung bleiben
  korrektheitsnotwendig pro Frame. Ein Auflösungswechsel baut die Kette neu
  (ein Slot, kein Multi-Resolution-Map); der neue Paritätstest
  `prepared_gpu_resident_cache_tracks_seed_resolution_and_look_changes` prüft
  Seed-/Auflösungs-/Look-Wechsel auf GPU (≤1e-6).
- **Weniger Vollbild-Klone:** `PreparedStudioRender` bereitet das bereits
  kopierte Arbeitsbild in-place mit `apply_preconditioning_in_place` vor,
  statt vorher einen zweiten Vollbild-Puffer anzulegen; die öffentliche
  `apply_preconditioning`-API bleibt unverändert.

Ein vollständig GPU-residenter Frame-Graph (Preconditioning, Film, LUT, Optik,
Halation, Korn und Motion ohne CPU-Roundtrip), persistente GPU-Puffer/
BindGroups über Frames hinweg sowie GPU-Surface-Interop direkt in NVENC sind
**nicht** umgesetzt: `wgpu_backend.rs` allokiert Bildpuffer, Staging-Readback,
Tabellen-Uploads und BindGroups weiterhin pro Frame; der Encoder erhält
CPU-`rgb48le`-Frames über die FFmpeg-Pipe. Damit bleibt die Pipeline für
4K/60-Echtzeit offline; belastbare Echtzeitaussagen sind erst nach einem
Benchmark mit persistentem GPU-Graph möglich.

Verifikation Phase C: Die Phase-C-Release-Binary erzeugte mit dem
Benchmark-Rezept (`kodak_portra_400`, 6 Frames, `libx264 veryfast` CRF 18) für
640×360 GPU (`6E5A16E8…E0B8`), 640×360 CPU-f64 (`27A747CF…22A6`),
1280×720 GPU (`309ECD18…67CE`) und 1280×720 CPU-f64 (`666F6F1C…789B`)
byte-identische MP4s wie die Phase-A-Referenzbinary (SHA-256). Die
Laufzeitmessung in derselben Session schwankte stark (6-Frame-Läufe inkl.
GPU-Init); deshalb werden hier keine neuen ms/Frame-Zusagen aus dieser
Stichprobe abgeleitet, sondern nur die Korrektheitsparität festgehalten.

### GUI: Video-Tab, Session-Worker und Export-Dialog

`spektrafilm-gui` besitzt jetzt `MediaMode::{Photo, Video}` und den
`InspectorTab::Video` (`crates/spektrafilm-gui/src/tabs/video.rs`):

- Clip öffnen per Button, Topbar `Video…` oder Drag-and-drop
  (`mp4`, `mov`, `mkv`, `webm`, `m4v`, `avi`); Metadaten (Auflösung, fps,
Frames, Audio, HDR-Warnung) erscheinen im Clip-Card.
- Timeline: Frame-Scrub-Slider, ±1-Frame-Schritte, `In setzen`/`Out setzen`,
  separate In-/Out-Slider (0-basierte Frames, Out exklusiv) und Anzeige des
  Trim-Bereichs. Die Vorschau ist ein debounced Einzelframe-Render
  (`PreparedVideoSession::render_source_frame`, 70 ms Debounce,
  Vorschau-Kantenlänge standardmäßig 960 px); kein Echtzeit-Playback.
- Temporale Effekte: Kornanimation/-haltung, Film-Shutter, Film Breath, Gate
  Weave, Film Damage inkl. Transport-Defekten sowie das komplette
  Analog-Video-Panel (Phase D).
- Export-Card und Modal-Dialog (`video.show_export_dialog`) mit Codec-Auswahl
  (libx264, libx265, h264_nvenc, hevc_nvenc, prores_ks), CRF/CQ 0–51, Preset,
  maximaler Ausgabekante, Audio-Copy, parallelem Encoding und
  Überschreiben-Option. Der Export läuft in einem Ad-hoc-Thread mit
  Fortschrittsbalken, Abbrechen-Button und Fehleranzeige in der Statusleiste.
- Ein dedizierter Video-Preview-Worker hält seine `PreparedVideoSession`
  (inkl. Clip-AE-Lock und `PreparedStudioRender`) über Scrub-Schritte hinweg
  und baut sie nur neu, wenn sich Clip, Recipe, temporale Parameter, Trim
  oder Vorschau-Auflösung ändern. Veraltete Anfragen werden über einen
  Cancel-`AtomicBool` und eine Generation-ID verworfen.
- `image_dims`, `processed_tex` und Foto-Histogramm bleiben unangetastet;
  Canvas, HUD und Topbar-Umschaltung zeigen im Video-Modus das Vorschau-Texture
  mit Frame-/Stock-HUD. Alle neuen UI-Strings liegen in allen fünf
  Sprachkatalogen (`data/i18n/{de,en,fr,es,it}.json`), und der bestehende
  Layout-Overflow-Test deckt den aktiven Video-Tab über alle Themes,
  Fenstergrößen und Sprachen ab.

## Phase D – Analoges elektronisches Video

`TemporalParams.analog_video: AnalogVideoParams` ist standardmäßig deaktiviert
(`enabled = false`) und wird nach `FrameMotion::apply` ausgeführt. Die Stufe
erwartet und liefert lineares BT.2020. `AnalogVideoParams.model` wählt den
Backend-Pfad:

- `ntsc_rs` (Default beim Deserialisieren, abwärtskompatibel): schneller
  `ntsc-rs`-Tape-Filter plus eigene CRT-Optik.
- `vhs_phys`: physikalisches VHS-Modell über `vhsphys-core` (FM-Aufzeichnung,
  Karlqvist-Head-Readback, Deck-Elektronik, Timebase, CRT-Dekodierung). Die GUI
  preselektiert diesen Pfad beim Aktivieren von Analog-Video.

### Band-Signalkette (ntsc-rs)

Die optionale `tape`-Stufe nutzt die Open-Source-Crate **ntsc-rs** aus
`https://github.com/ntsc-rs/ntsc-rs` (Paket `ntsc-rs` 0.1.2, gepinnt auf
Commit `3b31af98cfd5bbb93f1030d812ede1dc5a4edaf7`, Lizenz
`MIT OR ISC OR Apache-2.0`). Sie wird als unveränderte Git-Abhängigkeit in
`crates/spektrafilm-video/Cargo.toml` eingebunden; die Lizenztexte liegen in
`third_party/ntsc-rs/`, die Notice in `THIRD_PARTY_NOTICES.md`.

`TapeSignalParams { enabled, preset, seed, tape_speed, wear }` konfiguriert
`NtscEffect` mit Interleaved-Upper-Field, VHS-Bandmodell (SP/LP/EP),
Chroma-Bandbreitenverlust, Sharpening, Edge-Wave, Head-Switching,
Tracking-Noise, Ringing, Composite-/Luma-/Chroma-Noise, Snow und
Phasenfehlern. Presets:

- `clean`: NTSC-Filterung ohne VHS-Transportmodell, minimale Störungen.
- `vhs_good` (Default): SP, milde Bandbreitenverluste, Head-Switching, leichtes
  Rauschen.
- `vhs_worn`: stärkeres Ringing, Tracking-Noise, Chroma-Verlust, Edge-Wave,
  Phasenfehler, horizontale Chroma-Verzögerung.
- `vhs_damaged`: schweres Snow/Tracking, große Head-Switching-Verschiebung,
  starke Bandbreiten-/Phasenfehler.

`wear` (0…3, Default 1.0) skaliert Rausch-/Ringing-/Tracking-/Snow-Amplituden;
`seed` wird an `ntsc-rs` weitergereicht, der Frame-Index an
`apply_effect_to_buffer`. Damit ist das Ergebnis pro Frame deterministisch.
Die Bühne ist eine Signal-/VHS-Emulation, keine vollständige
RF-/Bandpartikel-Simulation (Helix-Scanning, Dropouts, Timebase-Jitter im
Basismodell nur über die von `ntsc-rs` angebotenen Parameter). `ntsc-rs`
unterstützt NTSC; PAL/SECAM sind nicht implementiert.

### Physikalisches VHS-Modell (`vhs_phys`)

Der Backend-Zweig `model = "vhs_phys"` bindet `vhsphys-core` vom
Git-Repository `https://github.com/allthemalware/vhs-phys` in der gepinnten
Revision `08ddc83ae0de9fd99165ec0d9353d55aeea2c728` ein. `vhsphys-core` ist
ein zustandsbehafteter Streaming-Prozessor (3-Frame-Lookahead) und arbeitet auf
der aktiven Fernsehbildgröße 754×480 (525-Zeilen-Engine: NTSC/PAL-60) bzw.
740×576 (625-Zeilen-Engine: PAL). `spektrafilm-video` kapselt beide
Compile-Zeit-Engines in `vhs_phys.rs`:

- **Eingabe/Ausgabe:** lineares Rec.2020 wird nach Gamma-sRGB konvertiert,
  per separatem Catmull-Rom-Resampling auf die aktive Rastergröße gebracht und
  als RGB8 in die `vhsphys-core`-Session gepusht. Ausgabeframes werden auf die
  Video-Zieldimensionen zurückgesampelt und wieder in lineares Rec.2020
  überführt. Es wird stets das ganze Bild auf das aktive Raster skaliert (wie
  im `vhsphys`-CLI), nicht gepillarboxed.
- **Kondition/Presets:** `VhsPhysParams { preset, standard, seed, camera_tube,
  extra_toml }`. Presets sind `pristine`, `good`, `worn` (Default), `bad`,
  `ruined`, `dry-caps`, `dirty-heads`, `mistracked`, `stretched`,
  `humid-attic`, `phone-buzz`, `ham-radio`, `am-station`, `ground-loop`,
  `magnet-screen`, `magnet-head`, `dimmer`. `standard` wählt `ntsc`, `pal`
  oder `pal60`; `seed` steuert Defekt-/Rausch-/Alterungsrealisierungen.
  `extra_toml` erlaubt beliebige zusätzliche TOML-Overrides (z. B.
  `[tape]\npasses = 2` oder `[condition]\ntape_speed = "lp"`); die gewählte
  TV-Norm wird dabei immer erzwungen.
- **Kamera-Röhre:** `camera_tube` ist optional (`off` Default; `plumbicon`,
  `plumbicon-bias`, `plumbicon-act`, `plumbicon-dbc`, `vidicon`, `newvicon`,
  `saticon`, `chalnicon`). Sie simuliert Nachzieheffekte/Comet-Tails vor dem
  Recorder, ist aber deutlich langsamer und hat eigene Target-Speicherzustände.
- **Sequenzieller Export:** `PreparedVideoSession::render_to_file` rendert den
  Look und `FrameMotion` pro Quellframe, pusht ihn in die `vhsphys-core`-Session
  und schreibt die jeweils fertig werdenden Ausgabeframes in den Encoder. Nach
  dem letzten Eingabeframe werden die verbleibenden Lookahead-Frames per
  `finish` ausgegeben. `written`/Progress zählt die tatsächlich geschriebenen
  Frames; Trim, Shutter-Fenster, Audio-Copy, Cancel und Aufräumen bleiben
  unverändert.
- **Preview:** `render_source_frame` erzeugt für die Zielposition ein kurzes
  Fenster von `source_frame − 3 … source_frame + 2` (soweit im Clip
  vorhanden), pusht diese Frames durch die Streaming-Session und liefert den
  Ziel-Frame. Das entspricht dem VHS-Phys-Seek-Modell (3 Frames Vorlauf) und
  ist für den Ziel-Frame identisch zum sequenziellen Referenzstream (Test
  `vhs_phys_streaming_export_and_preview_are_deterministic`).
- **Einzelframe-Helfer:** `apply_analog_video_frame` / `AnalogVideoProcessor::process`
  verwenden für `vhs_phys` eine kurze stateless Session mit sechs Kopien des
  Einzelbilds; für echte zeitliche Nachbarn die Streaming-API nutzen.

Grenzen dieses Backends: `vhsphys-core` verarbeitet Frames in der Kadenz der
gewählten TV-Norm (29,97/25/29,97 fps); die Pipeline mappt Quellframes 1:1 auf
diese Frame-Indizes, ohne die Bildrate umzurechnen oder Frames zu duplizieren.
Die Audio-Simulation von `vhs-phys` ist nicht verdrahtet (Audio bleibt
Stream-Copy). Beim Export ab einem Trim-Start beginnt die physikalische Session
am ersten Ausgabeframe; die ersten Frames haben daher keine Pre-Roll-Historie.
Bei aktiver Kamera-Röhre reicht das 3-Frame-Preview-Fenster nicht für deren
langen Target-Speicher; für exakte Röhrenvergleiche ist ein voller Lauf nötig.

### CRT-Anzeige (eigene Optikstufe)

`CrtParams` ist die saubere CRT-Neumodellierung im `ntsc_rs`-Pfad in linearer
Anzeige-RGB und dort standardmäßig aktiv, sobald `analog_video.enabled` gesetzt
ist:

- `curvature` (0…1, Default 0.08): Barrel-Warpung mit bilinearer inverser
  Abtastung; außerhalb der Röhre schwarz.
- `scanline_strength` (0…1, 0.15) und `scanline_count` (1…8192, 240):
  sinusförmige Elektronenstrahl-Zeilenmodulation.
- `aperture_grille` (0…1, 0.0) und `triad_columns` (3…16384, 240): optionale
  RGB-Phosphorstreifen-Modulation.
- `bloom` (0…2, 0.15) und `bloom_radius` (0…0.25, 0.012): Gaußscher
  Highlight-Bloom auf Schwellwert 0.35 (linear).
- `vignette` (0…1, 0.12): radialer Randabfall.
- `phosphor_persistence` (0…0.95, 0.0): optionales Nachleuchten nur bei
  zeitlich aufeinanderfolgenden Frames (`frame_index == last + 1`); bei
  Preview-/Clip-Neustart oder nicht-sequenziellem Scrub wird der Speicher
  zurückgesetzt. Damit bleibt Export deterministisch und ein Einzelframe-Scrub
  unabhängig von vorherigen Frames.

Unit-Tests decken Identität bei deaktivierter Stufe, deterministische
VHS-Änderungen, CRT-Endlichkeit/Curvature/Scanlines/Bloom und
Nachleuchten/Reset ab. Der Session-Integrationstest
`analog_video_preview_and_export_are_deterministic` prüft außerdem, dass
Preview exakt der Einzelbild-Verarbeitung entspricht, die Stufe Pixel sichtbar
ändert und der Export drei unterschiedliche Frames liefert.

Der Test `vhs_phys_streaming_export_and_preview_are_deterministic` deckt den
physikalischen Backend-Pfad ab: Streaming-Lookahead, exakte Preview-Referenz,
Export-Framecount, Trim ohne durchgeleakte Lookahead-Frames und
Determinismus. Die sechs Unit-Tests in `vhs_phys.rs` prüfen Preset-/Norm-Namen,
alle Preset-×-Norm-Kombinationen, ungültige TOML-Overrides, konstantes
Resampling, die sequenzielle Stream-Semantik und den PAL-Engine-Pfad.

Weitere geprüfte Rust-Projekte (`destruct-o-vision`, GPL-3.0; `librashader`,
MPL-2.0; `tape-decode-rs`, GPL-3.0) erwiesen sich als zu invasiv bzw. als
RF-Decoder/Shader-Runtime und wurden nicht integriert.

## Farb- und Formatgrenzen (Version 1)

- Nur **SDR** (BT.709/sRGB-Anzeigebereich); PQ/HLG werden abgelehnt.
- Konstante Bildrate; VFR-Clips sollten vorher zu CFR transkodiert werden.
- Ausgabe wird als BT.709/SDR mit `tv`-Range getaggt; Inhalt kommt aus
  `encode_linear_rec2020_to_space(..., Srgb)`, also sRGB-Transfer/BT.709-
  Primaries. Das ist der übliche SDR-Videoweg; für HDR/Rec.2020-PQ ist eine
  eigene Transferspezifikation nötig.
- 16-Bit-RGB intern; `yuv420p` (8 Bit) ist Default, `yuv420p10le` kann über
  `pixel_format` gewählt werden (FFmpeg-seitig, nicht separat getestet).
- Encoder-Defaults: `libx264`, CRF 18, Preset `medium`, `+faststart` für
  MP4/MOV. Weitere Encoder/Parameter über `video_codec`, `crf`, `preset`,
  `pixel_format` und `extra_args`.
- Hardware-Encoding wird nur für NVENC (`h264_nvenc`/`hevc_nvenc`/`av1_nvenc`)
  explizit konfiguriert; Hardware-Decoding/Surface-Interop und QSV/AMF sind
  nicht verdrahtet. Weitere Codecs nutzen FFmpeg-Standardpfade.

## Bewusste Grenzen / nächste Ausbauschritte

1. **GUI (Phase C):** Der `Video`-Tab mit Scrub, In/Out-Trim, temporalen und
   Analog-Reglern sowie Export-Dialog ist umgesetzt. Die Vorschau ist ein
   debounced Einzelframe-Render über `render_source_frame` mit Session-Cache,
   **kein** Echtzeit-Playback und keine Multi-Clip-NLE; `render_video_frame_linear`
   bleibt der sessionlose Kompatibilitätshelfer. Ein GPU-residenter
   Vorschau-/Playback-Graph mit Frame-Drop und Audio-Sync ist offen.
2. **Android:** Der FFmpeg-CLI-Pfad ist für Desktop gedacht. Android braucht
   eine MediaCodec/MediaMuxer-Implementierung hinter derselben Frame-Schnitt-
   stelle; die Motion-/Timeline-Module sind plattformunabhängig.
3. **Echtzeit:** Der Export ist offline; Phase C überlappt den Encoder-Thread
   mit dem nächsten Frame, ergänzt NVENC und cached die CPU-Tabellen der
   GPU-Resident-Kette sowie den Pipeline-Key, Decode → Render bleiben aber
   seriell, GPU-Puffer/BindGroups werden pro Frame neu erzeugt und der
   GPU→Encoder-Weg läuft über CPU-`rgb48le`. Für 4K/60-Echtzeit bleibt ein
   persistenter GPU-Frame-Graph mit Surface-Interop nötig.
4. **Dehancer-Parität:** Die Temporal-Kurven und das Film-Damage-Mapping sind
   funktionale, deterministische Neuimplementierungen. Die Original-Host-
   formeln für `period`/`length`/Jitter/Freeze sind nicht bekannt; die
   Dehancer-Film-Damage-Patch-Texturen fehlen (nicht mitinstalliert). Wer
   später exaktere Parität braucht, kann die hier isolierten Kurven/Scheduler
   gezielt gegen Messreihen kalibrieren.
5. **Overscan/Gate-Masken:** Noch nicht als animierbare Video-Maske umgesetzt.
6. **Multi-Clip-Timeline:** Dehancer Desktop hat keine Timeline; diese Crate
   verarbeitet einen Clip mit In/Out. Mehrspur-NLE-Funktionen wären ein eigenes
   Projekt.
7. **Phase B bewusst begrenzt:** Shutter-Integration modelliert gleiche
   Quell-/Ausgabekadenz und lineare Zwischenwerte; keine echte Bewegungsvektor-
   oder Subframe-Interpolation. Defekt-Lebensdauern modellieren Filmstreifen-
   Kratzer und Gate-Staub, aber noch keine Perforationsgeometrie/Spleiß-
   Ereignisse; Gate Weave bleibt die parametrische Kurve. Der DI-Scan ist ein
   Scan-only-Näherungsmodell (siehe oben), keine zertifizierte Scanner-Kalibrierung.
8. **Phase D bewusst begrenzt:** Der `ntsc_rs`-Pfad bleibt auf NTSC/VHS plus
   optisches CRT-Modell beschränkt. Der `vhs_phys`-Pfad modelliert NTSC, PAL
   und PAL-60 physikalisch, aber ohne SECAM und ohne die Audio-Simulation von
   `vhs-phys`; Quellframes werden 1:1 auf die Engine-Kadenz abgebildet (keine
   fps-Konvertierung/Duplikation), und Kamera-Röhren benötigen für exakte
   Seek-Vergleiche mehr Pre-Roll als das 3-Frame-Preview-Fenster.
   `analog_video` ist eine Nachbearbeitungsstufe nach dem Film-Look und
   standardmäßig aus.

## Tests

```powershell
# Unit-Tests (ohne FFmpeg)
cargo test -p spektrafilm-video --lib

# Komplett inkl. FFmpeg-Integration (FFmpeg muss verfügbar sein)
$env:SPEKTRAFILM_FFMPEG_DIR = "C:\tools\ffmpeg\bin"
cargo test -p spektrafilm-video
```

Ohne FFmpeg geben die Integrationstests einen Skip-Hinweis aus und bestehen.
Die Tests prüfen u. a.: Trimmen + Audio-Copy + Farb-Tags, deterministiche
Renders, echte Frame-Bewegung durch Motion-Effekte, Grau-Roundtrip, AE-Lock,
physikalisches Korn mit unterschiedlichen Seeds, Abbruch ohne Partial-Datei,
Parallel-/Sequential-Encoder-Parität, NVENC-Presetmapping sowie
Analog-Video-Determinismus/Preview-Export-Parität.
