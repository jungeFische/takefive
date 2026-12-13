# Abnahme Minimal-Kern mit pibuz (S4.7)

In der Test-VM ([vm.md](vm.md)) am 4.12.2026, Kern-Stand `4153080`. Die VM ist
mit `scripts/test/provision.sh` eingerichtet, nicht mit `install.sh` aus
Phase 3. Für den Kern ist das dasselbe Grundsystem (PipeWire-Konfiguration,
Parkplatz, Dienste). Nach S3.5 genügt ein kurzer Gegentest.

## Urteil

**Bestanden.** Qobuz ist mit dem Kern voll nutzbar. Es gibt einen Befund zum
Erkennen der Wiedergabe (siehe unten), der die Abnahme nicht aufhält.

| Prüfung | Ergebnis |
| --- | --- |
| `bitcheck` bei laufendem Kern, 44,1/16, 96/24, 192/24 | bit-genau |
| Qobuz 16 Bit/44,1 kHz aus der App, Regler der App auf 34 % | wirksame Bittiefe 16, Spitze 0,977 FS, Sink und Stream auf 1,0 |
| Qobuz 24 Bit/96 kHz, Titelwechsel aus 44,1 kHz | Kern routet neu mit `clock.force-rate 96000`, wirksame Bittiefe 24, alle Lautstärken 1,0 |
| Neustart des Kerns während der Wiedergabe | Route übernommen (`Restored`), kein Befehl an PipeWire, keine Pause, Wiedergabe läuft durch |
| `GET /api/state` während der Wiedergabe | `active` und `route` mit Rate stimmen, `playing: ["pibuz"]` |
| Wechsel zu Spotify während Qobuz spielt (S4.5) | Kern pausiert pibuz, die App zeigt die Pause |

## Ablauf beim Titelwechsel mit neuer Rate

pibuz baut seinen Stream neu auf. Der Knoten bleibt derselbe, hat aber etwa
0,6 s kein Format. Der Kern meldet in dieser Zeit `StreamGone`, parkt alles und
setzt die Rate auf 0. Sobald der Stream mit 96 kHz wieder läuft, routet er
neu. Es fehlt dabei kein Ton, weil pibuz in der Lücke ohnehin nichts spielt.

## Befund: kurzer Stream beim Auswählen des Geräts

Wählt man in der Qobuz-App „takefive-dev“ als Ausgabe, und die Sitzung ist
pausiert, schickt der Server `SET_ACTIVE` und `SET_STATE` mit
`playing_state: 3` (pausiert). pibuz lädt den Titel an der alten Position,
öffnet dafür einen PipeWire-Stream und pausiert sofort. Der Stream steht aber
etwa 2,3 s auf `running`, bis pibuz ihn anhält („suspended stream after
pause“). Für etwa 0,8 s meldet pibuz dem Server sogar `playing_state: 2`.

Der Kern hält das für Wiedergabe und routet Qobuz zum DAC. Spielt in dem
Moment eine andere Quelle, pausiert er sie. Wer in der Qobuz-App das Gerät
wählt, will es zwar meist auch nutzen. Falls die App das Gerät aber schon beim
Öffnen von selbst aktiviert, würde jedes Öffnen eine laufende Quelle
anhalten.

Gegenprobe: Spotify spielt, die Qobuz-App auf dem iPhone wird ganz geschlossen
und wieder geöffnet, ohne ein Gerät zu wählen. Spotify läuft weiter, pibuz
bekommt keinen Befehl und öffnet keinen Stream. **Entscheidung (4.12.2026):
hinnehmen.**

Da pibuz in dieser Zeit selbst kurz „spielt“ meldet, wäre eine Abfrage seiner
API kein sicherer Filter.
