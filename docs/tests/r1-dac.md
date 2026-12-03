# R1: DAC-Regler „MISSION USB Audio 2.0“

Teil 1 (S0.1): nur lesend auf t1000 unter Volumio, am 3.12.2026.

## Stand

| Frage | Ergebnis |
| --- | --- |
| Kartenname | `M20` (USB-ID `2622:0011`, „MISSION USB Audio 2.0“) |
| Mixer-Element | `MISSION USB Audio 2.0  Playback Volume` (zwei Leerzeichen), zweimal vorhanden: Index 0 mit zwei Kanälen (links/rechts), Index 1 mit einem Kanal (wohl Master). Dazu je ein `Playback Switch` |
| Stufen | 0 bis 127, also 128 Stufen |
| dB-Bereich | −127 dB bis 0 dB, 1 dB pro Stufe (laut Treiber) |
| Raten | 44,1 / 48 / 88,2 / 96 / 176,4 / 192 / 352,8 / 384 kHz, asynchron mit Rückkanal |
| Formate | `S32_LE` mit 24 gültigen Bits, `S16_LE`, natives DSD (`DSD_U32_BE`) |
| Reglerwert nach dem Einschalten | beide Elemente 127 (0 dB). Die udev-Regel `90-alsa-restore.rules` ist aktiv, der Wert kann also aus `alsactl restore` stammen |
| Volumio-Lautstärke | 100, also 0 dB am DAC |
| HID-Tasten | Lautstärke auf/ab, Stumm, Play/Pause, Pause, Stopp, Weiter, Zurück (aus `/proc/bus/input/devices`, Bitmaske dekodiert) |
| Volumio-Einstellung | Mixer-Typ Hardware, Element `MISSION USB Audio 2.0 `, Kurve logarithmisch, Höchstwert 100, keine Start-Lautstärke |

Quellen: zuerst `/var/lib/alsa/asound.state` (Stand 29.11.2026) und
`/data/configuration/audio_interface/alsa_controller/config.json`, weil der DAC
aus war. Danach bei eingeschaltetem DAC: `/proc/asound/card5/stream0`,
`amixer -c 5 contents`, `lsusb -v`, `/proc/bus/input/devices` und die
Volumio-API (`getState`).

## Beobachtung: Der DAC kommt und geht

Laut Kernel-Log meldet sich der DAC regelmäßig ab und wieder an, in 4 Tagen
sieben Mal, meist für einige Stunden am Abend. Er verschwindet also, wenn das
Gerät ausgeschaltet oder auf einen anderen Eingang gestellt wird. Beim
Anmelden scheitert manchmal der erste Versuch (`device descriptor read/64,
error -32`), der zweite klappt.

Das Gerät meldet außerdem eine HID-Schnittstelle mit Medientasten (siehe
oben). Vermutlich schickt es Tasten der Fernbedienung oder des Geräts an den
Pi. Unter Volumio nutzt sie niemand.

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
- `allowed-rates = [ 44100 48000 88200 96000 176400 192000 352800 384000 ]`,
  alle Raten des DAC. Die Quellen liefern höchstens 192 kHz.
- PipeWire gibt F32 als `S32_LE` an den DAC. 24 Bit passen verlustfrei in F32,
  solange nichts gerechnet und nicht gedithert wird (R2).
- DSD wird nicht gebraucht, keine Quelle liefert es.

## Offen

- Wo wird im Alltag die Lautstärke gestellt? Volumio steht auf 100, der DAC
  also auf 0 dB. Wenn am Gerät selbst geregelt wird, ändert das die Rolle des
  DAC-Reglers (siehe README, Lautstärke).
- Was lösen die HID-Tasten aus, und ändert ein eigener Regler am Gerät den
  ALSA-Wert? Prüfen im Testblock S2.2 mit `evtest`.
