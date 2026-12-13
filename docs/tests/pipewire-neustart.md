# PipeWire-Neustart bei laufendem Kern (T8.4.4)

Auf t1000 am 13.12.2026, Kern `ea1571a` (mit T8.4.2 und T8.4.3), pibuz
2.8.1, PipeWire 1.4.2. Geprüft wurde der Zustand des Kerns gegen den echten
Graphen aus `pw-dump`: Streams mit Programm, `target.object`,
`clock.force-rate` und aktive Links in den DAC.

## Urteil

**Bestanden.** Nach einem PipeWire-Neustart baut der Kern seinen Zustand aus
dem neuen Graphen auf und schickt keine alte Node-ID mehr zum DAC. Ohne
PipeWire bleibt die CPU-Last bei 0 %, auch nach Ablauf der Schlaf-Frist des
Displays. Zwei neue Befunde, siehe unten.

## 1. Neustart während der Wiedergabe

Qobuz spielte (pibuz, Node 81, 44,1 kHz, am DAC Node 50). Dann
`systemctl --user restart pipewire.service` als `takefive` um 20:55:14.

| | vorher | nachher |
| --- | --- | --- |
| Kern | `active` pibuz, Route Node 81, `playing` [pibuz] | `active` keine, keine Route, `playing` [] |
| Graph | Stream 81 (pibuz, running) | kein Stream |
| `target.object` | 81 → DAC | keins |
| `clock.force-rate` | 44100 | 0 |
| Links in den DAC | [81] | [] (DAC jetzt Node 51) |

Der Kern stimmt mit dem Graphen überein. Der DAC bekam eine neue ID (50 →
51): PipeWire vergibt die IDs tatsächlich neu. Der alte Kern hätte pibuz
weiter als spielend geführt und Node 81 zum DAC geschickt.

## 2. PipeWire gestoppt

`pipewire.socket`, `pipewire-pulse.socket`, `pipewire`, `pipewire-pulse` und
`wireplumber` gestoppt um 20:55:38 (die Sockets mit, sonst startet `pw-dump`
PipeWire gleich wieder). Nichts spielte seit 20:55:14, die Schlaf-Frist (300 s)
lief also um 21:00:15 ab. Gemessen alle 30 s über 5 s aus `/proc/<pid>/stat`:

| Zeit | CPU des Kerns | Display |
| --- | --- | --- |
| 20:55:48 bis 21:01:49 (13 Messungen) | 0 % | an (255) |

Das Display bleibt ohne Graph an, wie vorgesehen. PipeWire wieder gestartet
um 21:02:24, das Display ging um 21:02:25 aus (die Frist war abgelaufen). Der
Zustand stimmte danach wieder mit dem Graphen überein (kein Stream, DAC
wieder Node 50, `force-rate` 0).

## Befund: Warnung jede Sekunde

Solange PipeWire fehlt, startet der Kern `pw-dump` jede Sekunde neu und
schreibt jedes Mal `[WARN ] pw-dump ended, restarting`: 401 Zeilen in
6¾ Minuten. Das Journal liegt dauerhaft auf der SD-Karte. Neue Task T8.4.5.

## Befund: pibuz bleibt stumm

pibuz baut seinen Stream nach dem Neustart nicht neu auf. Es meldet weiter
`is_playing: true`, die Position lief bis zum Ende des Titels (410 von 410 s)
und blieb dort stehen; der nächste Titel kam nicht. Im Log von pibuz steht
dazu nichts. Der Kern zeigt richtig „nichts spielt“, die Qobuz-App aber
Wiedergabe. Hinweis an pibuz: [upstream/pibuz.md](../upstream/pibuz.md),
Abschnitt 6. Neue Task T8.4.6.

## Nachtrag: Quellen mit PipeWire neu starten (T8.4.6)

Damit keine Quelle stumm „weiterspielt“, haben die Units von pibuz, Soloist,
shairport-sync und mpv `PartOf=pipewire.service`. In der VM
(`takefive-dev`, systemd 257 wie auf t1000) am 13.12.2026 geprüft, pibuz
ist dort maskiert. `pipewire.service` hat `Restart=on-failure`.

| Auslöser | PipeWire | Soloist, shairport-sync, mpv | Kern |
| --- | --- | --- | --- |
| `systemctl --user restart pipewire` | neu | neu gestartet | läuft weiter |
| `kill -SEGV` (Absturz) | startet selbst neu | neu gestartet | läuft weiter |
| `kill -9` (nur mpv mit Drop-in) | startet selbst neu | mpv neu gestartet | läuft weiter |

Eine Unit ohne `PartOf` (shairport-sync im Vorversuch) lief jedes Mal weiter.
`soloist-update` wurde nicht ausgelöst. Nach dem Absturz spielte Webradio
wieder: Route auf den neuen Stream (Node 58, 48 kHz).

## Abnahme auf t1000 (T8.4.7)

Am 13.12.2026 nach dem Verteilen von `2cf2ebb`. Qobuz spielte („Teardrop“,
85 von 330 s), dann um 21:21:46 `systemctl --user restart pipewire.service`.

| | vorher | 8 s und 30 s danach |
| --- | --- | --- |
| PipeWire, pibuz, Soloist, shairport-sync, mpv | laufen | alle neu gestartet (neue PID), aktiv |
| Kern | läuft | läuft weiter (gleiche PID) |
| Kern-Zustand | `active` pibuz, Route Node 81, `playing` [pibuz] | keine Quelle, keine Route, `playing` [] |
| pibuz | `is_playing: true` | `is_playing: false`, keine Warteschlange |
| Qobuz-App (Nutzer) | spielt | zeigt keine Wiedergabe |

pibuz meldete sich mit den gespeicherten Zugangsdaten wieder bei Qobuz
Connect an. Play in der App spielte wieder (Nutzer). **Bestanden:** Nach einem
PipeWire-Neustart zeigen App und Kern denselben Zustand, statt stumm
„weiterzuspielen“.
