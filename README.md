# Kadra

Screenshot-Werkzeug für macOS und Windows: Bildschirmfotos aufnehmen, beschriften und exportieren.
Geschrieben in Rust (eframe/egui, xcap, tiny-skia).

Ausführliche Beschreibung aller Funktionen, Architektur und möglicher Erweiterungen:
**[docs/DOKUMENTATION.md](docs/DOKUMENTATION.md)**

## Starten

```bash
./bundle.sh                 # baut target/Kadra.app
open target/Kadra.app
```

Installierbares DMG (App + Verknüpfung „Programme“ zum Hineinziehen):

```bash
./make_dmg.sh               # erzeugt target/Kadra-<version>.dmg
```

Ist das Ziel `x86_64-apple-darwin` installiert (`rustup target add x86_64-apple-darwin`),
entsteht automatisch eine Universal-App für Apple Silicon und Intel.
Signiert wird mit der ersten Codesigning-Identität im Schlüsselbund (oder `KADRA_SIGN_IDENTITY`).
Für die Weitergabe an andere Macs ohne Gatekeeper-Warnung braucht es eine
„Developer ID Application“-Identität und Notarisierung (`xcrun notarytool`).

Beim ersten Aufnehmen fragt macOS nach der Berechtigung **Bildschirmaufnahme**
(Systemeinstellungen → Datenschutz & Sicherheit). Danach Kadra neu starten.
Für die Entwicklung geht auch `cargo run --release [bild.png]`.

### Windows

Installer und portable Version werden per Cross-Compile direkt auf dem Mac gebaut:

```bash
brew install mingw-w64 makensis
rustup target add x86_64-pc-windows-gnu
./make_windows.sh           # erzeugt target/Kadra-Setup-<version>.exe und …-windows-x64.zip
```

Der Installer braucht keine Administratorrechte (Installation nach `%LOCALAPPDATA%\Programs\Kadra`),
legt Startmenü-Eintrag und optional Desktop-Verknüpfung bzw. Autostart an und registriert ein
Deinstallationsprogramm. Ohne Code-Signing-Zertifikat zeigt Windows SmartScreen beim ersten Start
„Der Computer wurde durch Windows geschützt“ → *Weitere Informationen* → *Trotzdem ausführen*.
Unter Windows gelten die Kürzel mit **Strg** statt ⌘ (z. B. Strg+S, Strg+Umschalt+1).

## Aufnahme

| Modus | Kürzel (global) | Beschreibung |
|---|---|---|
| Bereich | ⌃⇧1 | Bereich aufziehen **oder** Fenster anklicken; Lupe mit Pixelkoordinate und Farbwert; Enter = ganzer Bildschirm |
| Fenster | ⌃⇧2 | Fenster unter der Maus wird hervorgehoben, Klick nimmt es auf (auch verdeckte Teile) |
| Bildschirm | ⌃⇧3 | Bildschirm unter dem Mauszeiger |
| Alle Bildschirme | ⌃⇧4 | Alle Monitore zu einem Bild zusammengesetzt |
| Scroll-Bereich | ⌃⇧5 | Bereich aufziehen (oder Fenster anklicken), selbst scrollen, „Fertig“ – Kadra setzt alles zu einem langen Bild zusammen |

Zusätzlich: Verzögerung (1–10 s), Bild aus Zwischenablage, Datei öffnen, Drag & Drop.

## Nachbearbeitung

Werkzeuge (Taste): Auswahl (V), Pfeil (A), Linie (L), Rechteck (R), Ellipse (E), Stift (P),
Textmarker (H), Text (T), Nummerierung (N), Weichzeichnen (B), Verpixeln (X), Schwärzen (K), Spotlight (S), Füllen (F), Zuschneiden (C), Markieren (M), Text auswählen (I, macOS).

- Füllen (Farbeimer): füllt die zusammenhängende Fläche ähnlicher Farbe; Toleranz und Farbe (inkl. Transparenz) bleiben nachträglich änderbar
- Markieren (M): Bereich auswählen und ausschneiden, kopieren, duplizieren, löschen oder darauf zuschneiden; ⌘V fügt ein verschiebbares Bildstück ein

- Alle Anmerkungen bleiben editierbar: verschieben, Größe über Griffe ändern, Farbe/Stärke/Füllung/Schatten anpassen
- Shift beim Zeichnen: 45°-Winkel bzw. Quadrat/Kreis
- Bild: Drehen, Spiegeln, Größe ändern, Zuschneiden
- Effekte: Rahmen, runde Ecken, Schlagschatten
- Text kopieren (⌘⇧C, macOS): erkennt Text im Bild oder im markierten Bereich mit Apple Vision (lokal, ohne Internet) und legt ihn in die Zwischenablage
- Text auswählen (I, macOS): erkannten Text mit der Maus markieren wie in einem Textdokument (Ziehen, Doppelklick = Wort, Dreifachklick = Zeile, ⌘A) und mit ⌘C kopieren
- Undo/Redo (⌘Z / ⌘⇧Z), Duplizieren (⌘D), Löschen (Entf), Pfeiltasten verschieben, Zoom mit ⌘+Scroll/Pinch

## Ausgabe & Bibliothek

- Kopieren (⌘C), Schnellspeichern (⌘S) in `~/Pictures/Kadra`, Speichern unter (⌘⇧S), „Exportieren als ▸“
- Formate: PNG, JPEG, TIFF, WebP, GIF, BMP, PDF – Schnellspeicher-Format und JPEG-/PDF-Qualität in den Einstellungen
- Formate ohne Transparenz (JPEG, BMP, PDF) bekommen weißen Hintergrund
- Jede Aufnahme landet automatisch in der Bibliothek (Leiste unten) und bleibt dort editierbar:
  `~/Library/Application Support/Kadra/library/` bzw. unter Windows `%APPDATA%\Kadra\library\`
  (Original-PNG + Anmerkungen als JSON)

## Aufbau

| Datei | Inhalt |
|---|---|
| `src/capture.rs` | Bildschirm-/Fensteraufnahme (xcap) |
| `src/overlay.rs` | Vollbild-Auswahl mit Lupe |
| `src/scroll.rs` | Scroll-Aufnahme: Einzelbilder zusammensetzen |
| `src/editor.rs` | Editor, Werkzeuge, Undo |
| `src/doc.rs` | Dokumentmodell (Anmerkungen) |
| `src/render.rs` | Export-Rendering (tiny-skia, ab_glyph) |
| `src/library.rs` | Bibliothek, Einstellungen, Export |
| `src/platform.rs` | Plattform-Spezifika (macOS: Berechtigung, Fensterebene, Dock; Windows: Hintergrundbetrieb, Menü-Kürzel) |

## Lizenz

Kadra ist freie Software unter der **GNU General Public License v3.0 oder neuer**
(`GPL-3.0-or-later`), siehe [LICENSE](LICENSE). Du darfst das Programm nutzen, verändern und
weitergeben; veränderte Versionen müssen ebenfalls unter der GPL mit Quellcode verbreitet werden.
Verwendete Bibliotheken stehen unter MIT- bzw. Apache-2.0-Lizenzen (GPL-3.0-kompatibel).
