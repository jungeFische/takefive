# R1: DAC-Regler „MISSION USB Audio 2.0“

Teil 1 (S0.1): nur lesend auf t1000 unter Volumio, am 3.12.2026.

## Stand

| Frage | Ergebnis |
| --- | --- |
| Kartenname | `M20` (USB-ID `2622:0011`, „MISSION USB Audio 2.0“) |
| Mixer-Element | `MISSION USB Audio 2.0  Playback Volume` (zwei Leerzeichen), zweimal vorhanden: Index 0 mit zwei Kanälen (links/rechts), Index 1 mit einem Kanal (wohl Master). Dazu je ein `Playback Switch` |
| Stufen | 0 bis 127, also 128 Stufen |
| dB-Bereich | −127 dB bis 0 dB, 1 dB pro Stufe (laut Treiber) |
| Raten und Formate | **offen**: `/proc/asound/card*/stream0` gibt es nur bei eingeschaltetem DAC |
| Volumio-Einstellung | Mixer-Typ Hardware, Element `MISSION USB Audio 2.0 `, Kurve logarithmisch, Höchstwert 100, keine Start-Lautstärke |

Quelle: `/var/lib/alsa/asound.state` (Stand 29.11.2026, beide Regler auf 127 =
0 dB) und `/data/configuration/audio_interface/alsa_controller/config.json`.
Zum Zeitpunkt der Abfrage war der DAC nicht am USB angemeldet.

## Beobachtung: Der DAC kommt und geht

Laut Kernel-Log meldet sich der DAC regelmäßig ab und wieder an, in 4 Tagen
sieben Mal, meist für einige Stunden am Abend. Er verschwindet also, wenn das
Gerät ausgeschaltet oder auf einen anderen Eingang gestellt wird. Beim
Anmelden scheitert manchmal der erste Versuch (`device descriptor read/64,
error -32`), der zweite klappt.

Das Gerät meldet außerdem eine HID-Schnittstelle (Tasten oder Fernbedienung?).

## Folgen

- **1 dB pro Stufe ist fein genug.** Variante B (nur der Hardware-Regler)
  braucht keinen Ausgleich in Software.
- **Das An- und Abmelden des DAC ist der Normalfall**, nicht der Sonderfall:
  - PipeWire verliert den Sink, und der Kern muss neu verbinden.
  - Beim Wiederkommen liest der Kern den Regler neu. Er setzt nichts, außer der
    Wert liegt über dem Höchstwert.
  - Die udev-Regel von `alsa-utils` stellt beim Anmelden gespeicherte
    Reglerwerte wieder her (`alsactl restore`). Auf t1000 ist dort 0 dB, also
    voller Pegel, gespeichert. Im Grundsystem muss das abgeschaltet oder auf
    einen sicheren Wert gebracht werden.
- Welches der beiden Elemente (Index 0 oder 1) der Kern stellt, wird in
  Teil 2 (S2.2) geprüft. Ebenso, ob der DAC selbst beim Einschalten einen Wert
  setzt.

## Offen

- Raten und Formate bei eingeschaltetem DAC (`stream0`). Daraus ergibt sich
  `allowed-rates`.
- Welches Gerät ist das genau? Hat es einen eigenen Lautstärke-Regler, und
  ändert der den ALSA-Wert (HID oder USB-Rückmeldung)?
