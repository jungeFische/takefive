# R3: AirPlay 2 mit shairport-sync 5.6.3

S1.2, in der Test-VM ([vm.md](vm.md)) am 3.12.2026, vom iPhone. Anders als
die Doku von shairport-sync befürchten lässt, lief es in der VM ohne
Aussetzer.

**Seit dem 24.12.2026 läuft takefive mit AirPlay 1**, ohne nqptp (T6.1.8),
siehe [AirPlay 1](#airplay-1-t618) am Ende. Der Rest dieses Berichts
beschreibt AirPlay 2.

## Urteil

| Frage | Ergebnis |
| --- | --- |
| Bauen sich shairport-sync und nqptp? | Ja (S0.3). nqptp läuft als System-Dienst (Ports 319/320), shairport-sync als Benutzerdienst von `takefive` (Port 7000) |
| Was kommt an? | Direkt vom iPhone: „Realtime“, **ALAC 16 Bit/44,1 kHz**, verlustfrei. Über ein Apple TV als Absender: „Buffered“, **AAC 48 kHz**, verlustbehaftet. Gespielt wurde aus Apple Music und Qobuz auf dem iPhone. Welche App welche Verbindung erzeugt hat, ist nicht sicher zugeordnet. shairport-sync gibt im Format des Senders aus (S16 bzw. S32) |
| Bit-genau? | **Ja, bis auf die Taktanpassung**, wenn die Rate stimmt. Wirksame Bittiefe 16 bei ALAC 16/44,1 kHz |
| Stimmt die Rate von selbst? | **Nein.** shairport-sync meldet seine Rate nicht als `node.rate`. PipeWire bleibt bei 48 kHz und rechnet 44,1 kHz um, auch nach Leerlauf. Abhilfe: Der Kern setzt `clock.force-rate` (siehe unten) |
| Play/Pause, Weiter über MPRIS? | **Ja**, vom iPhone: `Pause`, `Play`, `Next` wirken. `CanControl`, `CanGoNext` und `CanPause` sind `true` |
| `RemoteControl.Available`? | `false`, obwohl die Steuerung geht. Wie dokumentiert: Das Modul verlässt sich nicht darauf |
| Lautstärke vom iPhone? | Wird ignoriert (`ignore_volume_control = "yes"`). iPhone auf 0,375, Stream bleibt auf 1,0, Bittiefe 16 |
| Metadaten? | Titel und Interpret über MPRIS `Metadata`, nach dem ersten Titelwechsel |

## Die Rate

shairport-sync 5.6.3 (`audio_pw.c`) verbindet seinen PipeWire-Stream bei jedem
Formatwechsel neu und gibt dabei nur das Format mit, aber nicht die
Eigenschaft `node.rate`. pibuz (über `clock.force-rate`), Soloist und
`pw-cat`/ALSA-Plugin (über `node.rate`) tun das. Ohne diesen Hinweis wählt
PipeWire für den Graphen die Standardrate 48 kHz und rechnet den Stream um.

| Zustand | DAC-Ersatz | Stream | wirksame Bits |
| --- | --- | --- | --- |
| ohne Eingriff, auch nach Leerlauf und neuem Öffnen | 48 kHz | 44,1 kHz S16 | 32 (umgerechnet) |
| `pw-metadata -n settings 0 clock.force-rate 44100` | 44,1 kHz | 44,1 kHz S16 | **16** |

Folge für den Aufbau: **Der Kern setzt `clock.force-rate` auf die Rate des
Streams der aktiven Quelle**, die er aus `pw-dump` liest. Das gilt für alle
Quellen gleich, und keine Quelle muss die Rate selbst richtig melden. Beim
Quellenwechsel setzt er den Wert neu (siehe [R5](r5-routing.md)).

Ein Upstream-Hinweis an shairport-sync (`node.rate` beim Verbinden setzen) wäre
die saubere Lösung. Er ist nicht nötig, weil der Kern die Rate ohnehin setzt.

## Taktanpassung

Mit `interpolation = "basic"` fügt shairport-sync einzelne Frames ein oder
lässt sie aus. Sie werden kopiert, nicht berechnet, deshalb bleibt die wirksame
Bittiefe bei 16. Die Statistik („All Sync PPM“) zeigte in der VM meist 0 bis
100 ppm, mit Spitzen bis etwa 700 ppm. Die VM hat keinen echten DAC-Takt. Am Pi
mit dem Takt des 778X sollte der Wert kleiner sein, das prüft S2.2 nebenbei.

## Konfiguration

- [`setup/etc/shairport-sync.conf`](../../setup/etc/shairport-sync.conf):
  `output_backend = "pipewire"`, `interpolation = "basic"`,
  `ignore_volume_control = "yes"`, D-Bus und MPRIS auf dem Session-Bus,
  Metadaten mit Cover.
- [`setup/etc/systemd/system/nqptp.service`](../../setup/etc/systemd/system/nqptp.service):
  die Unit aus dem nqptp-Build (`DynamicUser`, `CAP_NET_BIND_SERVICE`).
- [`setup/etc/systemd/user/shairport-sync.service`](../../setup/etc/systemd/user/shairport-sync.service):
  Benutzerdienst nach PipeWire.
- Zum Messen: `shairport-sync --statistics` (vorübergehend per Drop-in).

## Befehle

```sh
M() { T busctl --user call org.mpris.MediaPlayer2.ShairportSync \
      /org/mpris/MediaPlayer2 org.mpris.MediaPlayer2.Player "$@"; }
M Pause; M Play; M Next
T busctl --user get-property org.mpris.MediaPlayer2.ShairportSync \
  /org/mpris/MediaPlayer2 org.mpris.MediaPlayer2.Player Metadata
```

## Auf dem Pi (S2.2, 4.12.2026)

- **Apple Music vom iPhone** beginnt mit einer kurzen „Realtime“-Sitzung
  (ALAC 44,1 kHz/16 Bit) und wechselt nach etwa 7 s auf „Buffered“ mit **AAC
  48 kHz**. Danach bleibt es bei AAC, also verlustbehaftet. Der Kern folgt
  dem Wechsel (neue Rate, neu geroutet).
- **Taktanpassung am echten DAC:** „All Sync PPM“ anfangs 1805, nach wenigen
  Sekunden 41,7 und dann 0. Am Takt des 778X muss shairport-sync praktisch
  nichts angleichen.
- Folge für die Hänger in der VM (S5.3, T5.3.5): Der dortige Wechsel *von* 48
  kHz *auf* 44,1 kHz S16 war keine verlustfreie Stufe von Apple Music,
  sondern vermutlich eine neue Realtime-Sitzung einer anderen App auf dem
  iPhone (wohl der Qobuz-App), die das AirPlay-Ziel übernahm und pausiert
  stehen blieb.

## Offen

- Vom Mac wurde nicht getestet.

## AirPlay 1 (T6.1.8)

Anlass: Auf t1000 startete shairport-sync bei jedem Hochfahren im
Classic-Modus (AirPlay 1), weil es nqptp suchte, bevor dieses lief. nqptp
wartete auf das Netz und kam etwa 3 s zu spät. AirPlay 2 gab es nur nach
einem Neustart des Dienstes von Hand. Im Journal kam AirPlay im
Classic-Modus immer mit 44,1 kHz an, im AirPlay-2-Betrieb auch mit 48 kHz
(AAC, verlustbehaftet).

**Entscheidung (24.12.2026):** AirPlay 1, fest eingebaut: shairport-sync mit
`--with-ffmpeg` statt `--with-airplay-2`, nqptp entfällt. AirPlay 1
überträgt immer ALAC 16 Bit/44,1 kHz. Dafür fehlt AirPlay-2-Multiroom, und
laut Doku von shairport-sync lässt die Unterstützung für AirPlay 1 bei den
Sendern allmählich nach.

Geprüft in der VM am 24.12.2026 mit einem eigenen kleinen Sender (Rauschen
als ALAC 16/44,1 über UDP, dazu ein DACP-Dienst wie auf dem iPhone):

| Prüfung | Ergebnis |
| --- | --- |
| Start der VM | „Startup in Classic AirPlay“, Port 5000, kein nqptp, Ports 319/320 zu |
| Kern | leitet AirPlay mit 44,1 kHz zum DAC-Ersatz |
| Bit-genau? | **Ja**: 220 500 Frames (5 s) gleich der Quelle, kein Frame eingefügt oder ausgelassen (Sender und Empfänger haben hier dieselbe Uhr) |
| Stopp (`POST /api/stop`) | Stream geparkt, der Sender bekommt `/ctrl-int/1/pause` |

PipeWires eigener AirPlay-Sender (`module-raop-sink`) taugt nicht zum
Testen: shairport-sync kann seine Pakete nicht dekodieren.

Mit dem iPhone und Apple Music auf t1000 am 25.12.2026: **Bestanden.**
Wiedergabe mit 44,1 kHz am DAC, Pause und Weiter am iPhone sowie Stopp in
der Weboberfläche funktionieren. shairport-sync schickt die Pause bei
AirPlay 1 nur, wenn der Sender auf DACP-Abfragen antwortet. Tut ein anderer
Sender das nicht, bleibt der Stream geparkt und still, die App spielt aber
weiter. Der Test in [stopp.md](stopp.md) lief noch im AirPlay-2-Betrieb.
