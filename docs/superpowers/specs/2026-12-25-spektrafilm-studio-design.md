# Spektrafilm Studio — Design Document

> **Status:** Bereit zur Nutzerfreigabe (Builder-Check abgeschlossen)  
> **Datum:** 2026-12-25  
> **Basis:** [andreavolpato/spektrafilm](https://github.com/andreavolpato/spektrafilm) (v0.3.4, GPL-3.0 / CC BY-SA 4.0 Profile) & [turbasvin/spektrafilm-rs](https://github.com/turbasvin/spektrafilm-rs) (GPL-3.0 Rust + `wgpu` Port)

---

## 1. Absicht & Hintergrund (Intent & Why)

Der Nutzer möchte digitale Bilder aus drei realen Quellen in authentische, physikalisch glaubwürdige Analogfotografien verwandeln – ohne überladene RAW-Suites und ohne Auflösungsverlust:

1. **Lumix S9 (RAW `.RW2` & JPG):** Fotografiert aktuell in-camera mit selbst erstellten LUTs (inkl. leichter Entschärfung + Korn). Das sieht gut aus, erreicht aber nicht die echte Analogfilm-Realität (Coupler, Halation, organische Farbstoffwolken/Korn, Fotopapier-Kurven), die bisher nur mit Spektrafilm über Darktable gelang. Darktable selbst wird wegen zu vieler unnötiger Funktionen abgelehnt. Der Nutzer fotografiert u. a. mit adaptierten manuellen Objektiven (Mr. Ding 50mm f/1.1, TTArtisan 50mm Neo, Panasonic 18–40mm) und übernimmt Objektivkorrekturen selbst.
2. **Samsung Galaxy S24 (normale JPGs auf Android):** Wendet unterwegs eigene Lumix-LUTs + Korn in der LUMIX Lab App an. Größter Schmerzpunkt: **LUMIX Lab reduziert beim Export die Bildauflösung spürbar.**
3. **Surreale Hand- & KI-Kunst (JPG & PNG):** Digitale Kunstwerke sollen am PC (bisher umständlich über Photoshop + Lightroom) überzeugend in den Look echter Analogfotografien überführt werden.
4. **Farbraum-Präferenz:** Der Nutzer arbeitet überwiegend in **Adobe RGB** und möchte flexibel zwischen **Adobe RGB** und **sRGB** umschalten können.
5. **Zukunftsfähige KI-Agenten-Steuerung:** Ein KI-Agent soll das Programm künftig direkt ansteuern und Bilder selbstständig bearbeiten, visuell prüfen und exportieren können.

---

## 2. Ziele, Nicht-Ziele & Anti-Ziele

### Ziele (Goals)
- **Echte Spektrafilm-Qualität auf Windows & Android:** Vollständige 81-Wellenlängen-Spektralsimulation (Film-Empfindlichkeiten, Dichtekurven, DIR-Coupler, Halation, stochastisches Korn, Enlarger-Filter, Fotopapier, Diffusion/Black Pro Mist) mit den 28+ gemessenen Profilen.
- **Reine Rust-Dekodierung ohne C++-Codec-Ballast:** Kamera-RAWs (`.RW2` von der Lumix S9, Standard-`.DNG`, `.ARW`, `.CR2`/`.CR3`, `.NEF`, `.ORF`) via `rawler` sowie **JPG, PNG, TIFF** (inkl. normaler S24-JPGs und KI-Kunst).
- **Wählbarer Farbraum (Adobe RGB & sRGB):** Umschaltbarer Eingangs-/Ausgangsfarbraum zwischen **Adobe RGB (1998)** (Standard-Präferenz) und **sRGB** inklusive korrekter Linearisierung (Primaries + Gamma/CCTF) und eingebettetem ICC-Profil beim Export, sodass Adobe-RGB-Dateien in Windows, Lightroom, Photoshop und Browsern farbtreu erscheinen.
- **Bidirektionale Lumix-LUT-Kompatibilität:**
  - **Import & Anwendung** eigener `.cube`- (1D/3D, beliebige Rastergröße wie 17/33/65) und Panasonic-`.vlt`-Dateien (17-Punkt 3D LUT) mit Stärke-Regler (0–100 %) – sowohl kombiniert mit Spektrafilm als auch im Modus *LUT + Analog-Optik*.
  - **Export** erstellter Spektrafilm-Looks als Lumix-S9-/LUMIX-Lab-kompatible 33-Punkt-`.cube`-Datei (mit `#LUMIXPHOTOSTYLE`-Unterstützung und Panasonic-konformer Dateinamen-Bereinigung ≤ 95 ASCII-Zeichen).
- **Volle Originalauflösung beim Export:** Niemals automatisches Downscaling; JPG (Qualität konfigurierbar, Standard 95 %), PNG (8/16-Bit) und TIFF (16-Bit, Windows) in exakt der Eingangsauflösung inkl. EXIF-Orientierung und ICC-Profil.
- **Zwei eigenständige Apps, ein Kern:** Fokussierte Windows-Standalone-App (`.exe`) und schlanke native Android-App (`.apk` für das Samsung S24) ohne Darktable-Ballast und ohne Python-/Conda-Abhängigkeiten.
- **KI-Agenten-Schnittstelle:** Deterministische JSON-Rezepte (`*.sfrecipe.json`), skriptbare Headless-CLI und ein eingebauter lokaler MCP-Server (`stdio`, JSON-RPC 2.0) direkt im Binary.

### Nicht-Ziele (Non-Goals)
- Keine Foto-Datenbank / Katalogverwaltung (kein Lightroom-/Darktable-DAM).
- Keine Ebenen-, Masken-, Retusche- oder KI-Generierungs-Werkzeuge (kein Photoshop-Ersatz).
- Keine automatische Objektivkorrektur (`lensfun` / Verzeichnung / Vignettierung) – wird vom Nutzer bewusst extern gehandhabt.
- Kein Samsung Expert RAW (JXL-DNG 1.7) und kein HEIC erforderlich (S24 nutzt normale JPGs).
- Keine Stapelverarbeitung (Batch) in Android v1 (bewusst für v2 vorgemerkt).
- Keine Video-Timeline-Bearbeitung und keine Cloud-Konten/Telemetrie (100 % lokal & offline).

### Anti-Ziele (Wann das Projekt trotz funktionierender Technik gescheitert wäre)
- **UI-Ballast:** Überladene Werkzeugleisten, Dutzende kryptische Wissenschafts-Parameter im Vordergrund (Darktable-Effekt).
- **Auflösungsverlust:** Jeder Export, der heimlich herunterskaliert oder stark komprimiert (LUMIX-Lab-Effekt).
- **Farbraum-Fehler:** Adobe-RGB-Bilder ohne ICC-Profil exportieren (führt zu blassen Farben) oder fälschlich als sRGB dekodieren.
- **Billiger Filter-Look:** Statisches Overlay-Rauschen statt echter Spektral-, Halation- und Korn-Physik.
- **Installationshürde im Alltag:** Wenn zum Starten Terminals, Python-Umgebungen oder Skripte nötig sind.

---

## 3. Rahmenbedingungen & Lizenzen (Constraints)

- **Lizenzen** `[BELEGT: andreavolpato/spektrafilm & turbasvin/spektrafilm-rs]`:
  - Code-Basis (`spektrafilm`, `spektrafilm-rs`): **GNU GPL v3.0** → abgeleitete Apps bleiben unter GPLv3; saubere Quellenangabe („film modeling powered by spektrafilm“ / Attribution an Andrea Volpato & `spektrafilm-rs`).
  - Film-/Papier-JSON-Profile & Spektral-LUTs: **CC BY-SA 4.0** (`SPEKTRAFILM_LICENSE.txt` unverändert beilegen; kein Weiterverkauf von LUTs).
- **Ziel-Hardware:**
  - **Windows:** x86_64 Desktop mit DX12/Vulkan-GPU (`wgpu`) + automatischem CPU-Fallback.
  - **Android:** `arm64-v8a` (Samsung Galaxy S24 mit Vulkan-GPU) + automatischem Multi-Thread-CPU-Fallback.
- **Lokale Entwicklungsumgebung:** Auf dem PC fehlen aktuell Rust, Git und Android SDK/NDK `[BELEGT]`; diese werden zu Beginn der jeweiligen Phase eingerichtet.
- **Phasenweise Umsetzung:**
  - **Phase 1:** Gemeinsamer Rust-Kern + Windows-Standalone-App + KI-Agenten-Schnittstelle (CLI & MCP).
  - **Phase 2:** Native Android-App (Kotlin / Jetpack Compose + JNI auf denselben Rust-Kern) für Einzelbild-Bearbeitung auf dem S24.

---

## 4. Bewertete Architektur-Ansätze (Approaches)

| Ansatz | Kurzbeschreibung | Trade-offs | Entscheidung |
|---|---|---|---|
| **Ansatz A** | Gemeinsamer Rust+GPU-Kern auf Basis von `spektrafilm-rs` (`wgpu` WGSL + `rawler`) → fokussierte Windows-`.exe` (`egui`/`eframe`) + native Android-APK (Kotlin/Compose + JNI) + eingebauter CLI/MCP-Server | Einmalige Einrichtung von Rust & Android SDK/NDK nötig; dafür **identische echte Spektralphysik** auf PC & S24, ~60 fps GPU-Vorschau, kleines Standalone-Binary (~20–35 MB), 100 % reines Rust ohne C++-Codec-Abhängigkeiten, ideale Basis für CLI/MCP. | **Gewählt (Nutzerentscheidung)** |
| **Ansatz B** | Windows als PyInstaller-Wrapper um Original-Python `spektrafilm` + Android als GPU-App mit vorgebackenen 3D-LUTs | Android leichtgewichtig, aber Windows-`.exe` >500 MB & ~10–20 s CPU-Export; auf Android nur statische LUT-Näherungen statt echter Film-/Papier-/Coupler-Simulation. | Verworfen |
| **Ansatz C** | Gemeinsamer Rust-Kern + eine einzige Flutter-UI für Windows & Android | Nur eine UI-Codebasis, aber schwere zusätzliche Flutter/Dart-Toolchain sowie unnötiger Textur-/Galerie-Brücken-Overhead gegenüber vorhandener `egui`-Desktop-GUI + nativem Compose auf Android. | Verworfen |

---

## 5. Systemarchitektur & Datenfluss

### 5.1 Repository- & Crate-Struktur

Projektverzeichnis (`[Designer-Entscheidung]`): `C:\Users\LarsJ\.gemini\antigravity\scratch\spektrafilm-studio`

```text
spektrafilm-studio/
├── crates/
│   ├── spektrafilm-math/     # (Upstream) f32/f64 Spektralmathematik, PCHIP 3D, RNG, FFT, AdobeRGB/sRGB/V-Log Konvertierung
│   ├── spektrafilm-model/    # (Upstream) Grain, Halation, DIR-Coupler, Glare, Diffusion
│   ├── spektrafilm-core/     # (Upstream, erweitert) Pipeline, Profile, Android-cfg-Fix (kein OpenBLAS auf Android)
│   ├── spektrafilm-gpu/      # (Upstream, erweitert) wgpu WGSL Compute + Tiled Full-Res Export für High-MP
│   ├── spektrafilm-lut/      # (NEU) .cube (1D/3D, #LUMIXPHOTOSTYLE) & .vlt Parser/Writer + Tetrahedral-Interpolation
│   ├── spektrafilm-studio/   # (NEU) Einheitliche Studio-Engine: Recipe-Schema, Presets, Image I/O (RAW/JPG/PNG/TIFF + ICC),
│   │                         #       AdobeRGB/sRGB-Management, Preconditioning, 3 Modi, Lumix-S9-LUT-Bake, Bildanalyse
│   ├── spektrafilm-cli/      # (Erweitert) Headless JSON-CLI + eingebauter lokaler MCP-Server (`spektrafilm mcp`)
│   ├── spektrafilm-gui/      # (Überarbeitet) Schlanke Windows-Standalone-App (egui/eframe)
│   └── spektrafilm-ffi/      # (NEU, Phase 2) C-ABI / JNI-Brücke für Android (arm64-v8a)
├── android/                  # (NEU, Phase 2) Native Kotlin + Jetpack Compose App (S24, Einzelbild v1)
├── data/                     # Gebündelte Spektrafilm-Profile (28+), Hanatos-LUTs, Enlarger-Filter, ICC-Profile (AdobeRGB/sRGB), CC BY-SA Lizenz
└── docs/superpowers/specs/   # Dieses Design-Dokument
```

> **Android-Portabilität:** In `spektrafilm-core` und `spektrafilm-gpu` wird die OpenBLAS-`cfg`-Bedingung um `not(target_os = "android")` ergänzt (analog zu Windows), sodass Android `arm64-v8a` vollständig ohne externes OpenBLAS baut.

### 5.2 Einheitliche Bildverarbeitungs- & Farbraum-Pipeline

```mermaid
flowchart LR
    A["Input: RAW (.RW2/.DNG)<br/>oder JPG / PNG / TIFF"] --> B["Decode & EXIF Orient<br/>+ ICC-Erkennung"]
    B --> C["Linearisierung<br/>(RAW linear / AdobeRGB o. sRGB inv-CCTF)"]
    C --> D["Optional Pre-Conditioning<br/>(Entschärfung + Highlight Headroom)"]
    D --> E{"Workflow-Modus"}
    E -->|"1. Spektrafilm / 2. Stacked"| F["Optional Pre-Film LUT<br/>(Stärke 0-100%)"]
    F --> G["Spektrafilm Core<br/>(Film, Coupler, Halation,<br/>Grain, Enlarger, Paper)"]
    G --> H["Optional Post-Film LUT<br/>(Stärke 0-100%)"]
    E -->|"3. LUT + Analog-Optik"| I["Pre-LUT Linear Optics<br/>(Halation, Diffusion, Softening)"]
    I --> J["Lumix LUT<br/>(sRGB / AdobeRGB / V-Log,<br/>Stärke 0-100%)"]
    J --> K["Color-Preserving<br/>Spektrafilm Grain"]
    H --> L["Output Encode:<br/>Adobe RGB oder sRGB + ICC"]
    K --> L
    L --> M["100% Original-Res Export<br/>(JPG / PNG / TIFF + EXIF)"]
```

#### Zentrale technische Festlegungen:
1. **Farbraum-Management (`Adobe RGB` & `sRGB`):**
   - **Eingang (JPG/PNG/TIFF):** Eingebettetes ICC-Profil wird automatisch erkannt (Adobe RGB vs. sRGB); fehlt ein Profil, gilt der gewählte Standard-Farbraum (umschaltbar zwischen **Adobe RGB (1998)** und **sRGB**). Anschließend exakte Konvertierung über Primaries & Transferkurve (`Adobe RGB γ = 563/256 ≈ 2.1992` bzw. sRGB-CCTF) in das lineare Arbeits-RGB der Spektral-Pipeline.
   - **Eingang (RAW `.RW2`/`.DNG`):** `rawler` liefert direkt lineares Kamera-RGB mit As-Shot-Weißabgleich (plus optionaler Temperatur-/Tint-Feinjustierung), umgerechnet in lineare Arbeits-Primaries.
   - **Ausgang:** Umschaltbar zwischen **Adobe RGB (1998)** (Standard-Default für den Nutzer) und **sRGB** (z. B. für Web/Social Media). Beim Export wird das passende **ICC-Profil** (aus den im Spektrafilm-Repo bereits mitgelieferten `saucecontrol`/`ellelstone`-ICC-Profilen) direkt in JPG, PNG und TIFF eingebettet!
   - **Live-Vorschau am Bildschirm:** Die UI konvertiert den gewählten Ausgabefarbraum sauber in den Display-Farbraum des Fensters, sodass kein falscher Farbshift entsteht.
2. **Digital-/KI-Kunst Pre-Conditioning (`[Designer-Entscheidung]`):**
   - Zwei optionale Regler speziell für knackscharfe S24-JPGs und surreale Hand-/KI-Kunst:
     - *Optische Entschärfung* (sanfter Lens-/Micro-Blur vor der Emulsion, nimmt digitale Überschärfung weg),
     - *Highlight-Headroom* (weiche Kompression harter 8-Bit-Spitzlichter vor der Filmbelichtung, damit Halation und Filmkurven natürlich greifen).
3. **Lumix-LUT-Engine (`spektrafilm-lut`):**
   - **Import:** Adobe `.cube` (1D & 3D, beliebige Rastergröße, inkl. `#LUMIXPHOTOSTYLE`-Tag-Erkennung) und Panasonic `.vlt` (17×17×17). **Tetraedrische 3D-Interpolation** für glatte Hauttöne und Verläufe.
   - **LUT-Eingangs-Farbraum (`[Designer-Entscheidung]`):** Pro LUT wählbar bzw. per Header automatisch erkannt: **sRGB / Standard** (Standard für S24-JPGs & LUMIX-Lab-Standard-LUTs), **Adobe RGB**, oder **Panasonic V-Log / V-Gamut** (inkl. exakter V-Log OETF/EOTF & V-Gamut-Matrix).
   - **Modus 3 (*LUT + Analog-Optik*, `[Designer-Entscheidung]`):**
     - **Optische Reihenfolge:** Halation, Diffusion (Black Pro Mist) und Entschärfung laufen im **linearen Licht vor der LUT**, damit echte Highlight-Schwellen (insbesondere bei RAWs) organisch blühen.
     - **Korn-Architektur:** Nach der LUT läuft das echte stochastische Farbstoffwolken-Korn von `spektrafilm-model` über einen **farbneutralen Identitäts-Dichte-Roundtrip** – so bleiben die exakten Farben der eigenen Lumix-LUT zu 100 % erhalten, während das Korn echt physikalisch wirkt (statt billigem Digital-Rauschen).
   - **Export für Lumix S9 / LUMIX Lab:** Backt den aktuellen Farblook (ohne räumliche Effekte wie Korn/Halation) als **33-Punkt-`.cube`** wahlweise für **V-Log** (`#LUMIXPHOTOSTYLE VLOG`, verifiziert in Upstream-Spektrafilm) oder **Standard / sRGB** (`#LUMIXPHOTOSTYLE STD`), mit automatischer Dateinamen-Bereinigung (ASCII, ≤ 95 Zeichen).
4. **Full-Resolution-Export & Speicher-Sicherheit:**
   - **Vorschau:** Interaktiv auf GPU (`wgpu`, z. B. 1600 px Desktop / 1280 px Android).
   - **Export:** Immer **100 % Originalauflösung** (kein Downscaling!).
     - *Windows:* Wahl zwischen **GPU Schnell-Export (f32, ~0,5–2 s)** und **Referenz-Export (f64 CPU, bit-identisch zu Python-Spektrafilm)**.
     - *Android:* **GPU Vulkan Export (f32)** mit **Kachel-/Tile-Verarbeitung (inkl. Overlap für Halation/Blur)** ab hoher Auflösung (>12 MP) gegen GPU-OOM auf dem S24, plus automatischem CPU-Fallback.
     - *Formate:* JPEG (Qualität 70–100 %, Standard 95 %, mit ICC & EXIF), PNG (8/16-Bit mit ICC) und TIFF (16-Bit, Windows, mit ICC).

---

## 6. Benutzeroberflächen & Funktionsgrenzen

### 6.1 Windows Standalone App (`SpektrafilmStudio.exe` – Phase 1)

```text
+-----------------------------------------------------------------------+
| [Öffnen] [Batch] [Vorher/Nachher | Split] [AdobeRGB v] [Export]       |
+----------------------------------------------+------------------------+
|                                              | Modus:                 |
|                                              | (o) Spektrafilm        |
|                                              | ( ) Spektrafilm + LUT  |
|             LIVE GPU-VORSCHAU                | ( ) LUT + Analog-Optik |
|       (Drag & Drop für Bilder & LUTs,        +------------------------+
|        Mausrad-Zoom, Pan, Split-Wipe)        | 1. Preset / Look       |
|                                              | 2. Film & Papier       |
|                                              |    - Film / Papier     |
|                                              |    - Belichtung (EV)   |
|                                              |    - Wärme / Tint (Y/M)|
|                                              | 3. Lumix LUT           |
|                                              |    - Import .cube/.vlt |
|                                              |    - Stärke 0..100%    |
|                                              |    - S9 .cube Export   |
|                                              | 4. Analog-Textur       |
|                                              |    - Korn & Format     |
|                                              |    - Halation & Glow   |
|                                              |    - Entschärfung/KI   |
|                                              | [v Experten-Parameter] |
+----------------------------------------------+------------------------+
| P1010420.RW2 (6000x4000) | Adobe RGB | GPU: 180 ms | Export: 100%     |
+-----------------------------------------------------------------------+
```

- **Fokus:** Standardmäßig ~12 Kernregler sichtbar; tiefe Spektrafilm-Parameter (DIR-Coupler, Glare, Scanner-Kurven, Preflash, Gamut-Kompression) eingeklappt unter **„Experten-Parameter“**.
- **Speicherort & Portabilität (`[Designer-Entscheidung]`):** Selbstenthaltender Ordner (`SpektrafilmStudio.exe`, `spektrafilm-cli.exe`, `data/`, `user/presets/`, `user/luts/`). Alle Presets und importierten LUTs liegen standardmäßig in `./user/` neben der `.exe` (überschreibbar per `--user-dir`), sodass GUI, CLI und KI-Agent (MCP) automatisch dieselbe Bibliothek teilen.

### 6.2 Native Android App (`Spektrafilm Studio` für Samsung S24 – Phase 2)

Bewusst schlank für schnelles Einzelbild-Editing unterwegs (Batch-Verarbeitung ist gezielt für v2 vorgemerkt):

```text
+-----------------------------------+
| [Öffnen] [AdobeRGB] [Vorher] [Save]|
+-----------------------------------+
|                                   |
|        VOLLBILD-VORSCHAU          |
|    (Pinch-Zoom, Gedrückt halten   |
|         = Originalbild)           |
|                                   |
+-----------------------------------+
| [Look] [Film] [LUT] [Korn] [Glow] |
+-----------------------------------+
|  Stärke      ========o---  72 %   |
|  Korn        =====o------  40 %   |
|  Halation    ===o--------  25 %   |
+-----------------------------------+
```

- **Android v1 Funktionsumfang:** Einzelbild laden (Android Photo Picker für JPG/PNG/DNG/RW2), LUT-Import (`.cube`/`.vlt` per SAF in App-Bibliothek), 3 Workflow-Modi, Farbraum-Schalter (**Adobe RGB / sRGB**), Preset-Import/Export (`*.sfrecipe.json` & `.sfpreset.zip`), **Speichern in 100 % Originalauflösung** als JPG oder PNG via `MediaStore` (`Pictures/SpektrafilmStudio/`) inkl. Fortschrittsbalken & Abbruch-Button.
- **Bewusst Desktop-exklusiv in v1 (`[Designer-Entscheidung]`):** Stapelverarbeitung (Batch → Android v2), 16-Bit TIFF, f64-CPU-Referenzexport, vollständige Experten-Parameter-Tiefenregler und lokaler MCP-Server. *(S9-`.cube`-Export auf Android kann bei Bedarf leicht nachgerüstet werden, da er bereits im geteilten Rust-Kern lebt.)*

---

## 7. Rezept-Format & KI-Agenten-Schnittstelle (Phase 1)

### 7.1 Portables Rezept-Format (`*.sfrecipe.json`, `schema_version: 1`)
- Beschreibt jede Bearbeitung vollständig und deterministisch (Workflow-Modus, Eingangs-/Ausgangsfarbraum `adobe_rgb` | `srgb`, Film/Papier/Parameter, Pre-Conditioning, LUT-Referenz, Export-Optionen).
- **LUT-Referenzierung (`[Designer-Entscheidung]`):** Rezepte referenzieren importierte LUTs sauber über eine logische `lut_id` + Anzeigename (`lut_name`), damit Rezepte kompakt und KI-Agenten-freundlich bleiben. Für den Gerätewechsel Windows ↔ Android gibt es zusätzlich einen **Bundle-Export (`.sfpreset.zip`)**, der das Rezept samt zugehöriger `.cube`/`.vlt`-Datei bündelt.

### 7.2 Headless JSON-CLI (`spektrafilm-cli.exe`)
- `list-profiles --json` (alle Film-/Papierprofile, Presets, importierte LUTs)
- `inspect <bild> --json` (Auflösung, Format, erkanntes ICC-Profil, Helligkeits-/Clipping-Kennzahlen, EXIF)
- `render --input <in> --output <out> --recipe <json> [--color-space adobe-rgb|srgb] [--backend gpu|cpu-f64] [--max-dim <px>] --json`
- `batch --input-dir <dir> --output-dir <dir> --recipe <json> --json`
- `export-lumix-lut --recipe <json> --input-space vlog|std|adobe-rgb --output <look.cube> --json`

### 7.3 Eingebauter lokaler MCP-Server (`spektrafilm-cli.exe mcp`)
Lokaler `stdio`-JSON-RPC-2.0-MCP-Server ohne Python/Node-Runtime, direkt nutzbar durch Antigravity, Claude Desktop oder eigene Agenten:
- `list_profiles` – Profile, Presets & LUT-Bibliothek auflisten
- `inspect_image` – Bildmetadaten, ICC-Profil & Belichtungs-/Clipping-Statistik prüfen
- `render_preview` – schnelle Vorschau (z. B. 1024 px) rendern, damit ein multimodaler Agent sein Ergebnis visuell bewerten und iterativ verfeinern kann
- `render_full` – finales Rendering in **100 % Originalauflösung** (Adobe RGB / sRGB + ICC)
- `batch_render` – Rezept auf einen ganzen Ordner anwenden
- `save_preset` – erarbeitetes Rezept als Preset in `./user/presets/` speichern (sofort in der GUI sichtbar)
- `export_lumix_lut` – Rezept als Lumix-S9-33er-`.cube` exportieren

**Sicherheits-Leitplanke (`[Designer-Entscheidung]`):** Originaldateien werden niemals stillschweigend überschrieben (neuer Ausgabepfad/Suffix als Standard; Überschreiben nur mit explizitem `overwrite: true`); optionales `--allowed-dir` schränkt Dateizugriffe des MCP-Servers auf freigegebene Ordner ein.

---

## 8. Übersicht meiner Designer-Entscheidungen (zur kurzen Prüfung)

Alle im Text mit `[Designer-Entscheidung]` markierten Festlegungen im Überblick:
1. **Projektpfad:** `C:\Users\LarsJ\.gemini\antigravity\scratch\spektrafilm-studio` (kannst du dann als Workspace öffnen).
2. **Standard-Farbraum:** **Adobe RGB (1998)** als Default-Ausgabe inkl. eingebettetem ICC-Profil, mit 1-Klick-Umschalter auf **sRGB** (und Auto-Erkennung beim Laden von JPG/PNG).
3. **Modus 3 (*LUT + Analog-Optik*):** Halation/Diffusion/Entschärfung laufen im linearen Licht *vor* der LUT; das echte stochastische Spektrafilm-Korn läuft *nach* der LUT über einen farbneutralen Dichte-Roundtrip, damit deine LUT-Farben exakt unverfälscht bleiben.
4. **LUT-Farbräume:** Unterstützung für sRGB/Standard, Adobe RGB und Panasonic V-Log (mit Auto-Erkennung von `#LUMIXPHOTOSTYLE`).
5. **Portable Ablage & LUT-Referenzen:** Windows speichert Presets & LUTs portabel in `./user/` neben der `.exe` (geteilt von GUI, CLI & MCP); Rezepte speichern eine logische `lut_id`, plus `.sfpreset.zip`-Bundle-Export für den Transfer zum Handy.
6. **Android v1 Grenze:** Fokus auf Einzelbild + LUT-Import + Adobe RGB/sRGB + 100-%-Original-Export (JPG/PNG); Batch, 16-Bit TIFF, f64-CPU-Export und MCP bleiben vorerst auf Windows (Batch auf Android für v2 vorgemerkt).
7. **KI-Agenten-Schnittstelle:** Headless JSON-CLI **und** eingebauter lokaler `stdio`-MCP-Server (ohne offenen Netzwerk-Port, Originale standardmäßig geschützt).

---

## 9. Offen für die Implementierungsplanung (Left to the Builder)

- Exakte Rust-Crate-Versionen, Feature-Flags und FFI-Details (`uniffi` vs. direktes `jni`-Crate).
- Konkrete Tile-Größe & Overlap-Formel für den Android-High-MP-Export (abhängig von Halation-Sigma & Vulkan-Buffer-Limits).
- Konkrete WGSL-Shader-Bündelung für den Modus *LUT + Analog-Optik*.
- Feines visuelles Styling (Farbwerte, Typografie, Icons) der `egui`- und Jetpack-Compose-Oberflächen im Rahmen des reduzierten Darkroom-Looks.
