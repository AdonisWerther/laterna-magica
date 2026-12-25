# Spektrafilm Studio — UI-Anpassung & Erweiterungs-Guide

Dieses Projekt ist bewusst **strikt modular** aufgebaut, damit Design-Feinschliff und neue Analog-Funktionen jederzeit schnell umgesetzt werden können — sowohl unter **Windows** als auch unter **Android**.

---

## 1. Windows-UI anpassen (`crates/spektrafilm-gui`)

### A) Live ohne Neukompilierung (`user/ui_theme.json`)
Im Tab **Setup → UI-Design & Farbraum anpassen** kannst du Theme-Presets (*Dunkelkammer Warm*, *Leica Graphit*, *Kino Midnight*), Akzentfarbe, Ecken-Radius, Schriftgröße und Panel-Breite direkt live testen und speichern.
Die Datei `user/ui_theme.json` neben `SpektrafilmStudio.exe` enthält alle Farb- & Layout-Tokens und kann jederzeit im Texteditor bearbeitet und per **„ui_theme.json neu laden“** sofort übernommen werden.

### B) Modulare Code-Struktur (Rust / `egui`)
| Datei | Verantwortung |
|---|---|
| `crates/spektrafilm-gui/src/theme.rs` | Design-Tokens, Schriftarten (`Segoe UI` + `Consolas`), Theme-Presets |
| `crates/spektrafilm-gui/src/components.rs` | Wiederverwendbare Studio-Widgets (`section_card`, `studio_slider_f32/f64`, `pill_button`, `accent_button`, `pill_badge`) |
| `crates/spektrafilm-gui/src/canvas.rs` | Zoom-/Pan-Canvas, Split-Wipe-Griff, Welcome-Card & HUD-Overlay |
| `crates/spektrafilm-gui/src/histogram.rs` | Live-RGB-/Luminanz-Histogramm |
| `crates/spektrafilm-gui/src/tabs/film.rs` | Film-Auswahl (mit Kategorien & Badges), 12 Filmformate (8mm–8×10"), Belichtung, Push/Pull, DIR-Koppler |
| `crates/spektrafilm-gui/src/tabs/optics.rs` | Halation, Emulsions-Streuung, 4 Kamera-Diffusionsfilter, Objektiv-Blur, UV/IR, KI-Kunst-Glättung |
| `crates/spektrafilm-gui/src/tabs/grain.rs` | AgX-Korngröße, Korn-Farbsättigung, Sublayers, Uniformität, Mikrostruktur |
| `crates/spektrafilm-gui/src/tabs/darkroom.rs` | Fotopapiere, Vergrößerer-Lichtquelle, CMY-Filter, Preflash, Black-Blooming, Papier-Gradation & Exhaustion |
| `crates/spektrafilm-gui/src/tabs/scanner.rs` | 6 Labor-Scanner-Presets, Scan-Unschärfe, USM, Scan-Lichtrauschen, Glare, Weiß-/Schwarzpunkt |
| `crates/spektrafilm-gui/src/tabs/lut.rs` | Lumix `.cube`/`.vlt` Import, Stärke, Farbraum, S9 `.cube` Export |
| `crates/spektrafilm-gui/src/tabs/setup.rs` | Starter-Looks, User-Presets, Spektrafilm-Updater, UI-Theme-Editor |

**Neuen Tab hinzufügen:** Eine neue Datei unter `crates/spektrafilm-gui/src/tabs/` anlegen, Variante in `InspectorTab` (`state.rs`) ergänzen und in `tabs/mod.rs` einhängen.

**Windows neu bauen & paketieren:**
```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\package_windows.ps1
```

---

## 2. Android-UI anpassen (`android/` — Kotlin + Jetpack Compose)

| Datei | Verantwortung |
|---|---|
| `android/app/src/main/java/de/spektrafilm/studio/ui/theme/DarkroomTheme.kt` | Zentrale Farbpaletten, Typografie & Radien (1 Datei steuert das gesamte Design!) |
| `android/app/src/main/java/de/spektrafilm/studio/ui/components/StudioComponents.kt` | `StudioCard`, `StudioSlider`, `PillChip`, `FilmBadge`, `ZoomableCompareCanvas` |
| `android/app/src/main/java/de/spektrafilm/studio/ui/StudioViewModel.kt` | Reaktiver `StateFlow<StudioUiState>`, Preview-Debouncing, Tiled-Full-Res-Export & Updater |
| `android/app/src/main/java/de/spektrafilm/studio/ui/tabs/*.kt` | 7 getrennte Compose-Tab-Dateien (`FilmTab`, `OpticsTab`, `GrainTab`, `DarkroomTab`, `ScannerTab`, `LutTab`, `SetupTab`) |
| `android/app/src/main/java/de/spektrafilm/studio/data/Models.kt` | Verlustfreier `RecipeEditor` auf dem kanonischen JSON-Rezept (kein JNI-ABI-Bruch bei neuen Feldern!) |

**Android neu bauen (Rust `arm64-v8a` + Gradle APK):**
```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\build_android.ps1
```
Ergebnis: `dist/SpektrafilmStudio-android-arm64.apk`.

---

## 3. Neuere Spektrafilm-Versionen & Profile einpflegen

Sowohl unter **Windows** als auch unter **Android** (jeweils im Tab **Setup → Spektrafilm-Updates**) gibt es 3 sichere Wege mit automatischem Backup & 1-Klick-Rollback:

1. **Einzelnes `.json`-Profil importieren:** Validiert das Schema gegen `spektrafilm-core` und legt es im Overlay `user/spektrafilm_data/profiles/` ab.
2. **Release-Archiv (`.zip`) oder lokalen Ordner importieren:** Entpackt alle gültigen `profiles/*.json`, `filters/neutral_filters.json` und `luts/*.npy` aus einer neueren Version von `andreavolpato/spektrafilm` oder `darktable-org/darktable-spektrafilm`.
3. **Direkt auf GitHub prüfen & installieren:** Fragt die neueste Release-/Branch-Version des gewählten Spektrafilm-Repos ab, lädt das Archiv herunter und pflegt alle gültigen Profile automatisch ein.

Gebündelte Basis-Dateien in `data/` werden dabei **nie überschrieben** — ein Klick auf **„Rollback“** oder **„Standard wiederherstellen“** stellt jederzeit den Ursprungszustand wieder her.
