# Video Magica – eigenständige portable Video-App

**Video Magica** (`crates/video-magica`, Binary `VideoMagica.exe`) ist eine
fokussierte Desktop-App für Videoclips, die auf denselben Crates und derselben
Engine wie Laterna Magica aufsetzt. Sie dient als testbare, eigenständige
Windows-App, bevor die Video-Oberfläche später in Laterna Magica fusioniert
wird. Android ist nicht Teil dieser Stufe.

## Funktionsumfang

- **Clip öffnen** per Dialog, Datei-Argument, Drag & Drop oder `Ctrl+O`;
  unterstützt `mp4`, `mov`, `mkv`, `webm`, `m4v`, `avi` (SDR). HDR-Quellen
  werden wie in der Video-Pipeline abgelehnt.
- **Eigene Videoleiste** unter der Vorschau: Timeline mit Trim-Bereich und
  Playhead (Klick/Ziehen zum Scrubben), Sprung zum Anfang/Ende, Einzelframe-
  schritt (`←`/`→`), **Wiedergabe/Pause** (`Leertaste`), Schleife,
  `In setzen`/`Out setzen` (`I`/`O`).
- **Proxy-Wiedergabe:** `PreparedVideoSession::render_sequence` rendert den
  Ausschnitt sequenziell mit *einem* Decoder-Prozess und derselben Session
  (Shutter, Breath, Weave, Damage, Grain-Animation, VHS-Phys-/CRT-Stufe) durch
  die Export-Pipeline. Die Wiedergabe ist stumm und läuft mit Quell-FPS, wenn
  die Renderleistung reicht; sonst läuft sie langsam statt Frames zu stapeln.
  Die Vorschauauflösung (`preview_max_dim`, Standard 960 px) ist im Video-Tab
  einstellbar. Frames werden nicht encodiert.
- **Look-Panels** (rechts, wiederverwendete Laterna-Magica-Tabs):
  - **Video:** Clip, Timeline, alle temporalen Effekte (`Film Breath`,
    `Gate Weave`, `Film Damage` inkl. Transport-Lebensdauern, Film-Shutter,
    Korn-Animation), Analog-Video (VHS-Phys oder ntsc-rs + CRT) und Export-
    Einstellungen.
  - **Film:** Filmprofil-Auswahl, Kategorie-Filter, Belichtung/Film-Parameter.
  - **Korn:** physikalische Kornparameter.
  - **Labor:** Print/Papier, Scan- vs. Printpfad, Vergrößerer-Timing,
    Diffusions-/Print-Parameter.
- **Video-Export** über Dialog (Codec `libx264`, `libx265`, `h264_nvenc`,
  `hevc_nvenc`, `prores_ks`; CRF/CQ, Preset, max. Ausgabekante, Audio-Copy,
  paralleles Encoding, Überschreiben), Fortschritt und Abbruch in der
  Statusleiste. Der eigentliche Export läuft über `render_video_file` bzw.
  `PreparedVideoSession::render_to_file`. Der Speichern-Dialog startet bevorzugt
  in `%USERPROFILE%\Videos\VideoMagica` (Fallback: `Documents\VideoMagica`,
  `<EXE-Ordner>\exports`, `%TEMP%\VideoMagica-exports`), damit von Windows
  geschützte Ordner wie der Desktop nicht zur Standard-Fehlermeldung führen.
  Ist der gewählte Zielordner nicht beschreibbar, bietet die App denselben
  Dateinamen im beschreibbaren Standardordner an.
- **Keine FFmpeg-Konsolenfenster:** Alle FFmpeg-/FFprobe-Aufrufe (Probe, Decode,
  Encode, Selbsttest) laufen unter Windows mit `CREATE_NO_WINDOW`; die
  VHS-Phys-Vorschau dekodiert ihr 6-Frame-Fenster (plus Shutter-Nachbarn) in
  einem einzigen FFmpeg-Prozess statt pro Frame.
- **Sprache:** 5 Kataloge (DE/EN/FR/ES/IT) aus `data/i18n`, Standard per
  OS-Erkennung (Deutsch auf deutschem Windows); Umschalter in der Topbar.
- **About-Dialog (`?`)** zeigt Version, Laufzeitpfade und Drittkomponenten.
- **Undo/Redo** (`Ctrl+Z`/`Ctrl+Y`) für Rezept-/Look-Änderungen.

## Architektur

| Datei | Inhalt |
|---|---|
| `crates/video-magica/src/app.rs` | eframe/egui-App: Topbar, Statusleiste, Inspector-Tabs, Transportleiste, Export-Dialog, Preview-Worker mit Session-Cache, Playback-Worker |
| `crates/video-magica/src/payload.rs` | Laufzeit-Bootstrap: eingebettetes Payload-ZIP extrahieren, Daten-/FFmpeg-/User-Pfade auflösen |
| `crates/video-magica/src/cli.rs` | Argumentparser, `--self-test`, `--export`, JSON-Selbsttestbericht |
| `crates/video-magica/src/main.rs` | Binary-Einstieg: GUI-Start oder Headless-Modus |
| `crates/video-magica/build.rs` | Bettet `packaging/video-magica/payload.zip` ein (Release automatisch, wenn vorhanden; oder via `VIDEO_MAGICA_PAYLOAD_ZIP`) und berechnet die Payload-ID (FNV-1a 64) |
| `crates/spektrafilm-video/src/session.rs` | neu: `PreparedVideoSession::render_sequence(start, end_exclusive, cancel, on_frame)` für sequenzielles Preview-Rendering |
| `packaging/video-magica/make_payload.py` | baut deterministisches Payload-ZIP (`ffmpeg/`, `data/`, `licenses/`) |
| `scripts/package_video_magica.ps1` | lädt/staged FFmpeg (falls nötig), baut Payload + Release-EXE, kopiert nach `dist/video-magica/` und Workspace-Root |

Wiederverwendet werden `spektrafilm-video` (Session, Motion, Shutter, Analog,
FFmpeg-Backend), `spektrafilm-studio` (`StudioEngine`, `StudioRecipe`,
`UserStore`, Profile, i18n) und die Library-Module von `spektrafilm-gui`
(`theme`, `components`, `state::StudioAppState`, `tabs::video/film/grain/
darkroom`, `canvas`, `panels`). Die App dupliziert keine Film-/LUT-/Analog-
Physik; sie stellt nur eine videofokussierte Hülle plus Transport/Playback und
die portable Laufzeit bereit. Die GUI ist standardmäßig im dunklen
`Laterna`-Theme (klassisches Docked-Layout); `StudioThemeConfig` wird weiter
aus `user/ui_theme.json` geladen.

## Portable Laufzeit

`VideoMagica.exe` ist eine einzelne Datei ohne Installer. Im Release-Build
steckt im Anhang ein komprimiertes ZIP (`packaging/video-magica/payload.zip`,
91,0 MiB) mit:

- `ffmpeg/` – BtbN-FFmpeg-`n9.1`-Win64-GPL-**Shared**-Build: `ffmpeg.exe`,
  `ffprobe.exe`, 7 DLLs (`avcodec-63`, `avdevice-63`, `avfilter-12`,
  `avformat-63`, `avutil-61`, `swresample-7`, `swscale-10`), `LICENSE.txt`
  (zusammen 191,9 MiB entpackt)
- `data/` – Laterna-Magica-Datenbaum: `profiles/`, `i18n/`, `icc/`, `luts/`,
  `filters/`, `presets/`, `license/`
- `licenses/` – `LATERNA_MAGICA_GPL-3.0.txt`, `THIRD_PARTY_NOTICES.md`

**Erster Start:** Das ZIP wird in den ersten beschreibbaren Runtime-Ort
entpackt (jeder Kandidat wird mit einem Schreibtest geprüft):

1. `VIDEO_MAGICA_CACHE_DIR\runtime\<payload-id>` (explizites Override),
2. `<EXE-Ordner>\VideoMagica-runtime\<payload-id>` (portabler Standard, wenn
   der EXE-Ordner beschreibbar ist – z. B. Workspace, USB-Stick, Testordner),
3. `%LOCALAPPDATA%\VideoMagica\runtime\<payload-id>`,
4. `%TEMP%\VideoMagica\runtime\<payload-id>`.

Entpackt werden 139 Dateien / 234.612.006 Bytes (atomar über temporäres
Verzeichnis + `.ready`-Marker); Folgestarts prüfen nur den Marker und starten
direkt. Der Payload-Hash `bd9a5565e7a69dd8d` ist deterministisch aus dem
ZIP-Inhalt abgeleitet. Ist kein Ort beschreibbar, listet die Fehlermeldung
alle versuchten Pfade samt Ursache auf. Dadurch startet die App auch dann,
wenn `%LOCALAPPDATA%` in der Sitzung gesperrt ist (`Zugriff verweigert` /
os error 5): sie nutzt dann den Ordner neben der EXE oder `%TEMP%`.

**Benutzerdaten:** `user/` liegt bevorzugt neben der EXE (portabel, z. B. auf
Wechselmedien oder in einem Testordner); ist das Verzeichnis nicht
beschreibbar (z. B. `Program Files`), fällt die App auf
`%LOCALAPPDATA%\VideoMagica\user` zurück.

**Overrides (Umgebungsvariablen):**

| Variable | Zweck |
|---|---|
| `VIDEO_MAGICA_CACHE_DIR` | explizite Cache-Wurzel (wird zuerst versucht): Runtime unter `<Wert>\runtime\<payload-id>`, User-Fallback `<Wert>\user` |
| `VIDEO_MAGICA_USER_DIR` | expliziter User-Ordner (Theme, LUTs, Presets) |
| `VIDEO_MAGICA_DATA_DIR` | nur Dev-Builds ohne Payload: Pfad zu `data/` |
| `SPEKTRAFILM_FFMPEG_DIR` | nur Dev-Builds ohne Payload: FFmpeg-Verzeichnis |
| `VIDEO_MAGICA_PAYLOAD_ZIP` | Build-Zeit: explizites Payload-ZIP für `build.rs` |

Im Debug-/Dev-Build ohne Payload findet die App `data/` und ein gestagtes
FFmpeg in den Elternverzeichnissen der Binary bzw. unter
`packaging/video-magica/ffmpeg/`.

## Bauen

Voraussetzungen: Rust-Toolchain (`x86_64-pc-windows-gnu` oder `-msvc`),
Python 3 für `make_payload.py`, PowerShell. Der GNU-Release-Build linkt nur
Windows-System-DLLs (UCRT) – es werden keine MinGW-DLLs neben der EXE benötigt.

```powershell
cd laterna-magica

# Dev-Build (ohne eingebettetes Payload, nutzt Repo-data + gestagtes FFmpeg)
cargo build -p video-magica

# Portable Single-File-Release bauen (lädt FFmpeg bei Bedarf, prüft SHA256)
powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/package_video_magica.ps1
```

Ergebnis:
- `dist/video-magica/VideoMagica.exe` + `VERSION.txt` + `SHA256.txt`
- Kopie unter `../VideoMagica.exe` (Workspace-Root, neben `laterna-magica/`)
- `packaging/video-magica/payload.zip` (Build-Cache, per `.gitignore` ignoriert)

FFmpeg-Quelle: `https://github.com/FFmpeg-Builds/FFmpeg-Builds/releases/download/latest/ffmpeg-n9.1-latest-win64-gpl-shared-9.1.zip`
(SHA-256 `fe1c563f46a7b70ea428a94a35164771c4610ea6a58bec8777120e27ab8e3e50`,
lokal unter `packaging/video-magica/downloads/` zwischengespeichert).

## Kommandozeilenmodi

```
VideoMagica.exe [VIDEO]                       # GUI starten (optional Clip öffnen)
VideoMagica.exe --self-test [--report r.json] [--output clip.mp4]
VideoMagica.exe --export <in> --output <out> [--motion t.json] [--recipe r.json]
                [--max-dim N] [--start-frame N] [--frame-count N]
                [--codec libx264|libx265|prores_ks|...] [--hardware-encode]
                [--crf N] [--preset NAME] [--no-audio] [--sequential-encode]
                [--overwrite] [--backend gpu|cpu] [--json]
VideoMagica.exe --help | --version
```

- `--self-test` erzeugt mit dem **gebündelten** FFmpeg einen 6-Frame-Clip mit
  Audio, wählt `kodak_portra_400`, aktiviert Breath/Weave/Transport-Damage und
  VHS-Phys (`worn`, NTSC, Seed 7), exportiert alle 6 Frames per GPU-Pfad,
  rendert eine Vorschau und prüft per `ffprobe`, dass Bild/Audio/Framezahl
  stimmen. Ergebnis als JSON auf stdout (und optional `--report`).
- `--export` ist der Headless-Export derselben Pipeline (für Smoke-Tests und
  Automatisierung), inklusive `--hardware-encode`-Mapping auf NVENC.

## Verifikation (Stand 2026-12-30)

- `cargo test --workspace` mit `SPEKTRAFILM_FFMPEG_DIR`: **exit 0**, 47
  Test-Suiten, 0 Fehler; Log `dehancer-re/workspace-tests-video-magica.log`.
  - `video-magica`: **9** Unit-Tests (Payload-Extraktion inkl.
    Zip-Slip-Abwehr, Idempotenz, Cache-Fallback/Präferenz, CLI-Parser), alle grün.
  - `spektrafilm-video`: 36 Unit-Tests + 4 FFmpeg + 1 Grain + **7** Session-
    Tests (neu: `render_sequence_matches_single_frame_preview_and_stops_early`).
  - Studio-i18n-Tests decken die 4 neuen `video.*`-Keys in allen 5 Sprachen ab.
- Finale EXE: **116.642.324 Bytes** (111,2 MiB),
  SHA-256 `6ad105db8f477c89736e2be26b727b9f19155bc88a9e34903103a3f854b592bd`
  (Commit `e74fe76`; vorherige Builds `045bbb…` mit Cache-Fallback `e679a2a`).
- Isolierter Lauf der finalen EXE (EXE allein in frischem, beschreibbarem
  Temp-Ordner, ohne Repo, `SPEKTRAFILM_FFMPEG_DIR`/`VIDEO_MAGICA_DATA_DIR`/
  `VIDEO_MAGICA_CACHE_DIR` ungesetzt):
  - Lauf mit `e74fe76`: 5,63 s, exit 0, `bundled=true`, `payload=bd9a5565e7a69dd8d`,
    Runtime unter `<Testordner>\VideoMagica-runtime\bd9a5565e7a69dd8d`, `user/`
    neben der EXE, `%LOCALAPPDATA%\VideoMagica` unangetastet;
  - Selbsttest: 6/6 Frames, 320×180, H.264, Audio kopiert, 59.520 Bytes,
    Export 1.065 ms, Preview 752 ms (vorher 1.118 ms durch Single-Process-
    Fenster-Decode), Backend `wgpu (GPU)`.
  - Fallback-Test: EXE-Ordner per ACL schreibgeschützt + `LOCALAPPDATA` auf
    eine Datei umgebogen → Runtime unter `%TEMP%\VideoMagica\runtime\bd9a5565e7a69dd8d`,
    exit 0 in 6,65 s, `ok=true`, 6 Frames.
  - Override-Test: `VIDEO_MAGICA_CACHE_DIR=<dir>` → Runtime unter
    `<dir>\runtime\bd9a5565e7a69dd8d`, exit 0, `ok=true`.
  - `--export`-Smoke mit `vhs-phys-motion.json` (Startframe 2, 4 Frames,
    640×360, GPU, libx264): exit 0, 4 Frames, ffprobe `h264,640,360,4`.
- GUI-Laufzeittest mit finaler EXE: Fenster `Video Magica v0.1.0`, Clip geladen,
  Vorschau gerendert (89 ms, Original), Transport/Playback per Leertaste
  getestet (Frame 6/6 erreicht, 26 ms, Status `original`). Screenshots:
  `dehancer-re/benchmarks/outputs/video-magica-gui.png` und
  `video-magica-playback.png`; Selbsttest-Ausgabeframe:
  `video-magica-selftest-frame3.png` / `video-magica-selftest.mp4`.
- Nicht automatisiert verifiziert: Klicktest einzelner Inspector-Tabs und des
  Export-Dialogs im GUI-Lauf (die zugrunde liegenden Panels sind durch
  Workspace-/Layout-Tests und der Headless-Export durch den Selbsttest
  abgedeckt); Playback mit aktivem Film-/VHS-Phys-Look wurde nicht visuell
  vermessen (dieselbe `render_sequence`-Pipeline ist getestet).

## Bewusste Grenzen / offene Punkte

- Nur Windows-x64; **keine Android-App** in dieser Stufe.
- Wiedergabe ist **stumm** (Audio bleibt Stream-Copy beim Export) und ein
  Proxy-Render, keine RTSP-/Audio-Sync-Echtzeitwiedergabe. Bei langsamem Look
  (besonders VHS-Phys) läuft die Wiedergabe entsprechend langsam.
- Windows-Ordnerrechte (z. B. Controlled Folder Access für Desktop) kann die
  App nicht umgehen; sie defaultet deshalb auf beschreibbare Ordner und bietet
  bei verweigertem Ziel einen Fallback an. Der Export-Dialog-Klickpfad ist nicht
  automatisiert getestet; Headless-Export/Selbsttest decken die Pipeline ab.
- Wie in der Video-Pipeline: SDR/CFR, kein HDR, keine Multi-Clip-NLE,
  persistente GPU-Puffer/Encoder-Surface-Interop weiter offen; VHS-Phys-Audio
  nicht simuliert; Trim-Start ohne Pre-Roll.
- Das in `spektrafilm-video` neu ergänzte `render_sequence` startet den
  Decoder am angeforderten Frame; bei aktivem Shutter wird der erste Frame
  ohne Vorgänger integriert (wie am Trim-Start des Exports), VHS-Phys startet
  ohne Pre-Roll-Historie.

## Fusionspfad zu Laterna Magica

Die App ist so gebaut, dass eine spätere Zusammenführung klein bleibt:

- `crates/video-magica` hängt nur über die Workspace-Crates und die
  `spektrafilm-gui`-Library von Laterna Magica ab; das Kernstück
  `render_sequence` liegt bereits in `spektrafilm-video` und steht dort auch
  der `Video`-Tab-Implementierung in `spektrafilm-gui` zur Verfügung.
- Beim Fusionieren kann entweder das schlanke `VideoMagica`-Shell (Topbar,
  Transport, Playback-Worker, Payload-Bootstrap) in `spektrafilm-gui` als
  zusätzlicher Modus/Binary aufgehen, oder Laterna Magica übernimmt
  Transport/Playback und den eingebetteten Runtime-Bootstrap; die
  Inspector-Panels sind bereits dieselben Module (`tabs::video`, `tabs::film`,
  `tabs::grain`, `tabs::darkroom`).
- Getrennte Zustände: `VideoMagica` schreibt in sein eigenes `user/` neben der
  EXE bzw. `%LOCALAPPDATA%\VideoMagica\user` und beeinflusst die
  Laterna-Magica-Installation nicht.

## Drittkomponenten

- **FFmpeg n9.1 shared (GPLv3)** – unverändert als CLI eingebettet; Lizenztext
  unter `ffmpeg/LICENSE.txt` im extrahierten Runtime-Ordner.
- **ntsc-rs** (MIT OR ISC OR Apache-2.0), **vhs-phys / vhsphys-core**
  (PolyForm Noncommercial 1.0.0, Lizenzklärung durch den Nutzer), **Laterna
  Magica Engine/Daten** (GPL-3.0). Siehe `THIRD_PARTY_NOTICES.md`.
