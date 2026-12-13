# Kiosk-Test (S8.1)

Auf t1000 am 13.12.2026, offizielles 7"-Touch-Display (DSI, 800×480),
Raspberry Pi OS Lite Trixie, cog 0.18.4 mit WPE WebKit 2.48.3 aus Debian.

## Urteil

**Bestanden.** cog zeigt die Weboberfläche direkt über DRM, ohne `cage` und
ohne anderen Compositor. Chromium wird nicht gebraucht.

| Prüfung | Ergebnis |
| --- | --- |
| Display erkannt | `card1-DSI-1` verbunden, 800×480. Touch `ft5x06`, Backlight `10-0045` |
| Pakete | `cog` (39 Pakete, 155 MB) und `libgles2`. Ohne `libgles2` stürzt der Renderer ab (`--no-install-recommends` lässt es weg) |
| Start | `cog --platform=drm --platform-params=renderer=gles http://localhost/`. Mit dem Standard-Renderer `modeset` scheitert der Framebuffer („Invalid argument“) |
| Vollbild, Darstellung | Seite füllt das Display, flüssig (Nutzer) |
| Touch | funktioniert, Kacheln und Rückfrage bedienbar (Nutzer) |
| Speicher (PSS) | etwa 200 MB: Web-Prozess 108 MB, cog 66 MB, Netzwerk-Prozess 26 MB. 3,3 GB bleiben frei |
| CPU im Leerlauf | 0 % |
| Verbindungen | nur zum Gerät selbst (`[::1]:80`) |
| Backlight | `bl_power` 4/0 schaltet das Licht aus und an. `brightness` (0 bis 255) gehört der Gruppe `video` und ist für sie schreibbar |

## Befund: Symbol fehlte

Das Zeichen ⏻ (U+23FB) fehlt in den Schriften des Pi und erschien als
Ersatzzeichen. Jetzt ein eingebettetes SVG, unabhängig von Schriften.

## Für den Kiosk-Dienst (S8.2)

- Der Test lief als `admin`, der in `video`, `render` und `input` ist und ohne
  Sitzung DRM-Master werden kann, solange kein anderer Compositor läuft.
- Für den Dienst: eigener Benutzer oder `takefive` mit diesen Gruppen, Start
  nach dem Kern, `libgles2` und `cog` in `install.sh`.
- Für das Schlafen des Displays (S8.3) reicht wahrscheinlich die Gruppe
  `video` statt einer udev-Regel.
