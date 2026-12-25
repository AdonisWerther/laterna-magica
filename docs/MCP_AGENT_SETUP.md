# Spektrafilm Studio — KI-Agenten-Schnittstelle (CLI & lokaler MCP-Server)

`SpektrafilmStudio.exe` und `spektrafilm-cli.exe` teilen sich denselben portablen Ordner (`./data/` und `./user/`).  
Dadurch sieht die grafische App sofort jedes Preset und jede LUT, die ein KI-Agent erstellt – und umgekehrt.

---

## 1. Lokaler MCP-Server (für Antigravity, Claude Desktop u. a.)

Kein Python, kein Node.js, kein offener Netzwerk-Port – der MCP-Server läuft direkt über `stdio` aus `spektrafilm-cli.exe`.

Beispiel-Konfiguration (`mcp_config.json`):

```json
{
  "mcpServers": {
    "spektrafilm-studio": {
      "command": "C:/Pfad/zu/SpektrafilmStudio-win64/spektrafilm-cli.exe",
      "args": [
        "mcp",
        "--allowed-dir",
        "C:/Users/LarsJ/Pictures"
      ]
    }
  }
}
```

### Verfügbare MCP-Tools
- `list_profiles` – listet alle Film-/Papierprofile, gespeicherten Presets und importierten Lumix-LUTs.
- `inspect_image` – liest Auflösung, Format, erkanntes ICC-Profil (`Adobe RGB` / `sRGB`), EXIF und Clipping-Werte.
- `render_preview` – rendert schnell eine Vorschau (z. B. 1024 px), damit ein multimodaler KI-Agent das Ergebnis visuell prüfen und nachjustieren kann.
- `render_full` – rendert das finale Bild in **100 % Originalauflösung** mit eingebettetem Adobe-RGB- oder sRGB-ICC-Profil (überschreibt Originale standardmäßig niemals).
- `batch_render` – wendet ein Rezept oder Preset auf einen ganzen Bildordner an.
- `save_preset` – speichert das abgestimmte Rezept direkt in `./user/presets/` (sofort in der GUI verfügbar).
- `export_lumix_lut` – backt das Rezept als Lumix-S9-kompatible 33-Punkt-`.cube`-Datei (`#LUMIXPHOTOSTYLE VLOG` oder `STD`).

---

## 2. Headless JSON-CLI Beispiele

```powershell
# Alle Profile, Presets und LUTs als JSON ausgeben
.\spektrafilm-cli.exe list-profiles --json

# Bild analysieren (Auflösung, ICC, Clipping)
.\spektrafilm-cli.exe inspect "C:\Fotos\P1010420.RW2" --json

# Einzelbild in 100 % Originalauflösung (Adobe RGB + ICC) rendern
.\spektrafilm-cli.exe render --input "C:\Fotos\P1010420.RW2" --output "C:\Fotos\P1010420_portra.jpg" --preset mein_look --color-space adobe-rgb --json

# Lumix S9 33er .cube LUT exportieren
.\spektrafilm-cli.exe export-lumix-lut --preset mein_look --input-space vlog --size 33 --output "C:\LUTs\Portra400_S9.cube" --json
```

---

## Lizenzen & Attribution

- **Film modeling powered by `spektrafilm`** (Andrea Volpato, [andreavolpato/spektrafilm](https://github.com/andreavolpato/spektrafilm)) & [turbasvin/spektrafilm-rs](https://github.com/turbasvin/spektrafilm-rs).
- Software: **GNU GPL v3.0** (`LICENSE.txt`).
- Film-/Papierprofile & Spektral-LUTs: **CC BY-SA 4.0** (`SPEKTRAFILM_LICENSE.txt`).
