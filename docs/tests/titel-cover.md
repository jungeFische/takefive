# Abnahme Titel und Cover (S7.2)

Auf t1000 am 13.12.2026, Kern nach `deploy.sh` (Stand nach `706ab3d` mit der
Korrektur für Soloist). Spotify vorher in der VM.

## Urteil

**Bestanden.** Für jede Quelle zeigt der Zustand unter `now` Titel,
Interpret und Album der aktiven Quelle, das Cover gibt es lokal unter
`/api/cover/{id}`. Zustand und Senderliste enthalten keine Adresse nach
außen, ein Browser lädt also nichts von anderswo.

| Quelle | Titel, Interpret, Album | Cover über den Kern |
| --- | --- | --- |
| Qobuz | „Pressure“, Muse, „Simulation Theory“. Nach „Weiter“ in der App „Propaganda“ (Ereignis `TrackStarted`) | 600×600 JPEG, 151 KB, erster Abruf 0,23 s, danach aus dem Speicher. Gleiches Album, gleiche ID |
| Spotify (aus der App) | „Been Undone – Bright-Side Mix“, Peter Gabriel, „o\i“ | 640×640 JPEG, 74 KB |
| AirPlay | „It No Pretty (Live)“, Gentleman, Album der Single | 600×600 JPEG, 90 KB, aus dem Cover-Ordner von shairport-sync |
| Webradio | ICY-Titel, Sender in `webradio` | keins (Kachel in der Oberfläche) |

## Korrektur während der Abnahme

Bei Soloist stecken Album (`parent`) und Interpreten (`creators`) in
`item.decorations`, nicht direkt in `item`. Der erste Stand las sie an der
falschen Stelle, Interpret und Album fehlten. Nach der Korrektur auf dem Pi
vollständig. Die Vermutung aus der VM (fehlen bei `soloist ctl play`) war
damit falsch.

## Laden auf Abruf

Der Kern lädt ein Cover erst, wenn ein Browser es abruft, und hält nur das
letzte im Speicher. Ohne offene Oberfläche fragt er weder Qobuz noch Spotify
nach Covern. Quellen sind nur HTTPS-Adressen und Dateien im Cover-Ordner von
shairport-sync; alles andere lehnt der Kern ab (Test im Kern).
