# Video-Pipeline (`spektrafilm-video`)

Stand: 29.12.2026 · Branch `feat/video-pipeline`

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
  ▼
linear_rec2020_to_rgb48le (Anzeige-sRGB/BT.709, 16 Bit)
  │
  ▼
FfmpegFrameEncoder ──► H.264/HEVC/ProRes/… + optionale Audio-Kopie
```

### Crate-Aufbau

| Datei | Inhalt |
|---|---|
| `src/timeline.rs` | `ClipRange`, `FrameTime`, `TimelinePlan`, `scaled_dimensions` |
| `src/color.rs` | 16-Bit-RGB-Video ↔ lineares BT.2020, Quantisierung |
| `src/ffmpeg.rs` | Tool-Discovery, `ffprobe`-Parsing, Decoder-/Encoder-Pipes |
| `src/motion.rs` | `TemporalParams`, Film Breath, Gate Weave, Film Damage, Grain-Seed |
| `src/process.rs` | `render_video_file`, `render_video_frame_linear`, Auto-Exposure-Lock |
| `tests/ffmpeg_pipeline.rs` | End-to-End-Tests mit FFmpeg (skippen automatisch, wenn FFmpeg fehlt) |
| `tests/grain_seed.rs` | Prüft, dass der neue Korn-Seed das physikalische Korn wirklich ändert |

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
- **Audio:** standardmäßig Stream-Copy der ersten Audiospur (`AudioMode::Copy`),
  abschaltbar.
- **Encoder:** FFmpeg-CLI mit `libx264` als Default, optional `libx265`,
  `prores_ks`, beliebige weitere FFmpeg-Encoder über `video_codec` und
  `extra_args`; `yuv420p` als Default für maximale Player-Kompatibilität.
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
Auto-Exposure-Lock ab.

### Motion-JSON

Alle Felder sind optional (`#[serde(default)]`), unbekannte Effekte bleiben aus.
Ein vollständiges Beispiel:

```json
{
  "seed": 20261229,
  "animate_grain": true,
  "grain_hold_frames": 1,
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
    "dust":    { "enabled": true, "amount": 4.0, "opacity": 100.0, "scale": 50.0, "chromaticity": 100.0 },
    "hairs":   { "enabled": true, "amount": 4.0, "opacity": 100.0, "scale": 50.0, "chromaticity": 100.0 },
    "scratches": { "enabled": true, "amount": 2.0, "opacity": 100.0, "scale": 20.0, "chromaticity": 100.0 }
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
- **Korn:** Bei `animate_grain = true` erhält jeder Frame (bzw. jede Gruppe von
  `grain_hold_frames` Frames) einen neuen Seed im bestehenden physikalischen
  Spektralkorn. `animate_grain = false` lässt den Seed im Recipe unverändert
  (Default 0 = statisches Muster).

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
- Kein Hardware-Encoder-Decoder-Tuning; FFmpeg wählt Standardpfade.

## Bewusste Grenzen / nächste Ausbauschritte

1. **GUI-Integration:** Es gibt noch keinen `Video`-Tab/Timeline-UI in
   `spektrafilm-gui`. Die Crate ist so geschnitten, dass ein `MediaMode::Video`,
   eine Timeline-Leiste (Play/Pause, Scrub, In/Out) und ein Video-Export-
   Dialog darauf aufsetzen können. `render_video_frame_linear` ist der
   Preview-Einstieg; für flüssige Wiedergabe sollte mittelfristig ein
   GPU-residenter Vorschau-Pfad mit reduzierter Auflösung entstehen.
2. **Android:** Der FFmpeg-CLI-Pfad ist für Desktop gedacht. Android braucht
   eine MediaCodec/MediaMuxer-Implementierung hinter derselben Frame-Schnitt-
   stelle; die Motion-/Timeline-Module sind plattformunabhängig.
3. **Echtzeit:** Der aktuelle Export ist offline sequenziell (Decode → Render →
   Encode). Die bestehende `StudioEngine` lädt pro Frame Profile/LUTs und führt
   mehrere CPU-/GPU-Roundtrips aus; für 4K/60-Echtzeit ist eine fusionierte
   GPU-Pipeline nötig.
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
physikalisches Korn mit unterschiedlichen Seeds sowie Abbruch ohne
Partial-Datei.
