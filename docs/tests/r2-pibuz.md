# R2: pibuz bit-genau über PipeWire

S1.1, in der Test-VM ([vm.md](vm.md)) am 3.12.2026. Der Teil auf dem Pi
(Aussetzer bei 192 kHz, echter DAC) folgt im Testblock S2.2.

## Urteil

**Bit-genau, mit zwei kleinen Konfigurationsdateien.** Ohne sie ist der Weg es
nicht.

| Stand | Ergebnis |
| --- | --- |
| Ohne Konfiguration | Pegel auf 0,0646 (WirePlumber stellt neue Sinks auf 0,4, kubisch: −24 dB). 96 kHz werden auf 48 kHz umgerechnet |
| Mit `setup/etc` | 44,1 / 48 / 88,2 / 96 / 176,4 / 192 kHz, je 16 und 24 Bit: bit-genau |
| Qobuz 16 Bit/44,1 kHz über pibuz | wirksame Bittiefe 16, Rate 44,1 kHz durchgehend, alle Lautstärken 1,0 |
| Qobuz 24 Bit/96 kHz über pibuz | wirksame Bittiefe 24, Rate 96 kHz durchgehend, alle Lautstärken 1,0 |
| `kill -9` auf pibuz | `clock.force-rate` geht dank `ExecStopPost` auf 0, systemd startet pibuz neu |

## Konfiguration

- [`setup/etc/pipewire/pipewire.conf.d/10-takefive.conf`](../../setup/etc/pipewire/pipewire.conf.d/10-takefive.conf):
  `default.clock.allowed-rates` mit allen Raten des DAC.
- [`setup/etc/wireplumber/wireplumber.conf.d/10-takefive.conf`](../../setup/etc/wireplumber/wireplumber.conf.d/10-takefive.conf):
  `device.routes.default-sink-volume = 1.0`,
  `node.stream.default-playback-volume = 1.0`, keine Wiederherstellung
  (`device.restore-routes`, `node.stream.restore-props`).
- Dither ist in PipeWire 1.4.2 ohne Einstellung aus: Die unteren Bits sind im
  Mitschnitt exakt null.
- pibuz: `audio.backend = pipewire`, `qconnect.volume_mode = external`,
  `[server] bind = "127.0.0.1"` in `pibuz.toml`, Drop-in mit
  `ExecStopPost=/usr/bin/pw-metadata -n settings 0 clock.force-rate 0`. Alles
  in `scripts/test/provision.sh`.
- **Überholt durch R5:** Die Rate setzt jetzt der Kern. pibuz läuft mit
  `audio.skip_sink_switch = true` und setzt die Rate gar nicht mehr. Das
  `ExecStopPost` ist entfallen ([r5-routing.md](r5-routing.md)).

## Werkzeuge

- **`tools/bitcheck/bitcheck.py`** spielt Rauschen mit bekannten Werten so ab
  wie pibuz: F32 über das ALSA-Gerät `pipewire`. Es schneidet am Loopback mit
  und vergleicht Bit für Bit. `--force-rate` setzt die Rate wie pibuz über
  `clock.force-rate`.
- **`tools/bitcheck/probe.py`** misst, was gerade am Loopback ankommt: Rate,
  Format und wirksame Bittiefe, dazu Lautstärken und Raten von Sink und Streams
  aus `pw-dump`. Ein unveränderter 16-Bit-Titel hat in S32 die unteren 16 Bit
  null, ein 24-Bit-Titel die unteren 8. Jede Abschwächung, Umrechnung oder
  jeder Dither setzt dort Bits. Gegenprobe: Mit Stream-Lautstärke 0,7 misst
  die Probe 32 Bit statt 16.

Für echte Qobuz-Titel gibt es keine Referenz zum Bitvergleich. Die Probe ist
dort der Nachweis.

## Ratenwechsel

- Mit `allowed-rates` oder `clock.force-rate` schaltet PipeWire die Rate
  innerhalb von etwa 20 ms nach dem Öffnen eines neuen Streams um, auch direkt
  nach dem vorigen Stream. Voraussetzung: Kein anderer Stream läuft. Wie sich
  zwei Quellen gleichzeitig verhalten, klärt R5.
- Eine erste Messung, nach der etwa 5 s Leerlauf nötig schienen, war ein Fehler
  des Werkzeugs. Es las die Rate gleich beim Öffnen, also vor dem Umschalten.

## Beobachtungen zu pibuz

- **Lautstärke:** pibuz meldet „Lautstärke 0,75“ aus der App, spielt im Modus
  `external` aber mit Faktor 1. Die Probe bestätigt das.
- **Falsche Warnung:** pibuz meldet bei Hi-Res „Rate still 48000Hz … may play
  at wrong speed“. Es liest dafür den Metadatenwert `clock.rate`, also die
  Standardrate, und nicht die tatsächliche Rate des Graphen
  (`qbz-audio/src/pipewire_backend.rs`, ab Zeile 152). Stream und DAC-Ersatz
  liefen nachweislich mit 96 kHz. Harmlos, höchstens ein Upstream-Hinweis.
- **`audio.pw_force_bitperfect`** bleibt aus. Es erzwingt zusätzlich das
  Quantum, und pibuz warnt selbst vor Aussetzern damit. Die Rate allein reicht.
- **Netz:** Die Steuer-API hört nur auf `127.0.0.1:8182`. Der Kopplungs-Port
  `8183` ist im LAN offen, darüber findet die Qobuz-App das Gerät.

## Auf dem Pi (S2.2, 4.12.2026)

Test-Karte in t1000, Kern routet, DAC Mission 778X.

| Titel | `hw_params` am DAC | Lautstärken | `pw-top` über 1 min | Last |
| --- | --- | --- | --- | --- |
| 16 Bit/44,1 kHz | `S32_LE`, 44100, Periode 512 | alle 1,0, Regler 127 | ERR 0 | kaum messbar |
| 24 Bit/96 kHz | `S32_LE`, 96000, Periode 1024 | alle 1,0 | ERR 0 | 97–98 % frei |
| 24 Bit/192 kHz | `S32_LE`, 192000, Periode 2048 | alle 1,0 | ERR 0, Durchlauf etwa 0,33 ms | 96–97 % frei, 52 °C |

- **Keine Aussetzer**, auch bei 192 kHz nicht. pibuz belegt etwa 280 MB
  Speicher (Cache), der Pi hat genug.
- **Lücke beim Ratenwechsel:** zwischen zwei Titeln verschiedener Rate kurz
  hörbar. pibuz baut seinen Stream mit der neuen Rate neu auf, der Kern hat
  etwa 0,7 s lang nichts zu routen. Kein Knacken.
- **192 kHz nur, wenn der Titel es hat:** pibuz fragt zuerst „UltraHiRes“
  (`format_id` 27) an. Liegt der Titel nur in 96 kHz vor, meldet Qobuz
  „restrictions“, und pibuz nimmt 96 kHz. Das ist richtig so.
