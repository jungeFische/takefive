# R5: Der Kern verbindet die Streams

S1.4, in der Test-VM ([vm.md](vm.md)) am 3. und 4.12.2026, zuerst mit
Testsignalen, dann mit Qobuz (pibuz), Spotify (Soloist) und AirPlay
(shairport-sync).

## Urteil

**Der strenge Aufbau trägt**, mit drei Bausteinen:

1. **Parkplatz:** Ein stummer Null-Sink `takefive-park` ist Standard-Sink. Jeder
   neue Stream landet dort.
2. **Verschieben durch den Kern:** Der Kern schiebt nur den Stream der aktiven
   Quelle zum DAC (`pw-metadata <id> target.object <DAC>`), alle anderen in den
   Parkplatz.
3. **Rate durch den Kern:** `clock.force-rate` auf die Rate des aktiven Streams.

Ein Rückfall auf kooperatives Pausieren mit Überlappung ist nicht nötig.

## Warum ein Parkplatz

WirePlumber 0.5.8 bietet keinen einfachen Weg, Streams unverbunden warten zu
lassen:

- `node.dont-fallback` mit einem fehlenden Ziel **zerstört** den Stream des
  Clients, außer er hat `node.linger` (`linking/find-defined-target.lua`).
- Die `stream.rules` von WirePlumber dienen nur dem Wiederherstellen
  gespeicherter Werte und setzen keine Eigenschaften für das Verbinden.

Der Parkplatz umgeht das: Die Quellen bekommen eine ganz normale Senke und
spielen dort weiter, sie merken nichts. Der Null-Sink ist sein eigener Treiber.
Was dort läuft, beeinflusst weder die Rate noch das Format am DAC. Die Frage
„Vertragen die Quellen einen nicht verbundenen Stream?“ stellt sich damit nicht
mehr.

Konfiguration:
[`setup/etc/pipewire/pipewire.conf.d/20-takefive-park.conf`](../../setup/etc/pipewire/pipewire.conf.d/20-takefive-park.conf)
(`support.null-audio-sink`, `priority.session = 2000`, höher als jedes
ALSA-Gerät).

## Ergebnisse mit Testsignalen

`bitcheck --move-to <DAC>` startet im Parkplatz und lässt sich wie vom Kern
verschieben.

| Fall | Ergebnis |
| --- | --- |
| Stream ohne Verschieben | bleibt im Parkplatz, DAC-Ersatz bleibt geschlossen |
| Verschoben zum DAC, 44,1 / 96 / 192 kHz | bit-genau, richtige Rate |
| A (96 kHz) spielt am DAC, B (44,1 kHz) startet, der Kern parkt A und schiebt B hin, **ohne** `force-rate` | B übernimmt den laufenden 96-kHz-Graphen und wird umgerechnet |
| dasselbe, der Kern setzt `force-rate` 44100 | **B bit-genau mit 44,1 kHz**, keine Spur von A |

## Ergebnisse mit echten Quellen

`tf-route` (`tools/bitcheck/route.py`) spielt die Rolle des Kerns: Andere
parken, Rate setzen, aktive Quelle zum DAC. Gemessen mit `probe`.

| Schritt | Wechsel | Am DAC-Ersatz |
| --- | --- | --- |
| 1 | Qobuz startet (Connect), wartet im Parkplatz, dann zum DAC | 96 kHz, 24 Bit bit-genau |
| 2 | Spotify startet während Qobuz. Kern: pibuz pausieren (`POST /api/playback/pause`), Soloist zum DAC | 44,1 kHz. pibuz pausiert, die App zeigt es. Bittiefe 32 wegen der Normalisierung (R4) |
| 3 | AirPlay vom iPhone (Qobuz-App) startet während Spotify. Kern: `soloist ctl pause`, shairport-sync zum DAC | 44,1 kHz, 16 Bit bit-genau |
| 4 | In der Qobuz-App Ausgabe von AirPlay auf Connect umgestellt | AirPlay endet von selbst (MPRIS „Stopped“). pibuz zum DAC: 96 kHz, 24 Bit bit-genau |

In keinem Schritt lagen zwei Streams am DAC.

## Lehren für den Kern

- **Rate immer setzen.** Ohne `clock.force-rate` behält ein laufender Graph
  seine Rate, wenn der Stream wechselt.
- **Erst parken, dann Rate, dann verschieben.** So liegt nie mehr als ein
  Stream am DAC, und der neue Stream trifft gleich auf die richtige Rate.
- **Den richtigen Knoten nehmen.** shairport-sync hat zwei Stream-Knoten,
  einer davon ohne Format. Der Kern nimmt den Knoten mit Format, bevorzugt den
  laufenden. Zuordnung über `application.process.binary` des Clients
  (`client.id` am Knoten). Die erste Version von `tf-route` nahm den falschen
  Knoten, und es war still.
- **Quellen setzen die Rate nicht selbst.** pibuz läuft mit
  `audio.skip_sink_switch = true`. Sonst setzt es `clock.force-rate` selbst und
  löscht ihn 2 s nach einer Pause wieder. Das würde die Rate der nächsten
  Quelle zerstören, zum Beispiel bei AirPlay, das seine Rate nicht meldet. Damit
  entfällt auch das `ExecStopPost` aus R2: Es würde beim Stoppen von pibuz die
  Rate einer anderen Quelle löschen.
- **Pausieren:** pibuz `POST /api/playback/pause`, Soloist `pause` (WebSocket),
  AirPlay MPRIS `Pause`. Wechselt der Nutzer in einer App selbst die Ausgabe,
  endet die alte Quelle oft von allein.
- **Lücke statt Überlappung:** Zwischen dem Start der neuen Quelle und dem
  Umschalten ist es still, die neue Quelle spielt so lange im Parkplatz.

## Nebenbefunde

- **mDNS:** avahi in der VM hatte sich nach einem Namenskonflikt in
  `takefive-dev-2.local` umbenannt. Vom Mac war `takefive-dev.local` dann nicht
  mehr erreichbar. Ein Neustart von avahi half. Die Dienste kündigen sich mit
  dem Hostnamen an und waren nicht betroffen. Auf dem Pi in R7 beobachten.
- Ein Neustart des Kerns, das Kommen und Gehen des DAC und mpv sind hier nicht
  geprüft. Das kommt mit dem Kern (S4.4, S4.7), auf dem Pi (R6) und mit dem
  Webradio (S7.1).
