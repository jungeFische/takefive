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

- **Das An- und Abmelden des DAC ist der Normalfall**, nicht der Sonderfall:
  - PipeWire verliert den Sink, und der Kern muss neu verbinden.
  - Die udev-Regel von `alsa-utils` stellt beim Anmelden gespeicherte
    Reglerwerte wieder her (`alsactl restore`). Auf t1000 ist dort 0 dB, also
    voller Pegel, gespeichert. Genau das ist gewollt: Das Grundsystem legt
    diesen Zustand fest ab.
- Ob der DAC beim Einschalten selbst einen Wert setzt und ob danach beide
  Elemente auf 0 dB stehen, wird in Teil 2 (S2.2) geprüft.
- `allowed-rates = [ 44100 48000 88200 96000 176400 192000 352800 384000 ]`,
  alle Raten des DAC. Die Quellen liefern höchstens 192 kHz.
- PipeWire gibt F32 als `S32_LE` an den DAC. 24 Bit passen verlustfrei in F32,
  solange nichts gerechnet und nicht gedithert wird (R2).
- DSD wird nicht gebraucht, keine Quelle liefert es.

## Entscheidung

Der DAC ist im Verstärker Mission 778X eingebaut. Geregelt wird im Alltag am
Verstärker, nicht in den Apps. Deshalb läuft der DAC fest auf 0 dB, und der
Kern regelt keine Lautstärke (README, Abschnitt „Lautstärke“, 3.12.2026).

## Teil 2 auf dem Pi (S2.2, 4.12.2026)

Test-Karte mit Raspberry Pi OS Lite Trixie (Kernel 6.18), eingerichtet mit
`scripts/test/provision.sh`.

| Prüfung | Ergebnis |
| --- | --- |
| Frisches System, ohne PipeWire, ohne gespeicherten Zustand | beide Elemente 127 (0 dB) |
| Von Hand auf 100 gesetzt, PipeWire und WirePlumber neu gestartet, mit Pro-Audio-Regel | bleibt 100 |
| dasselbe ohne Pro-Audio-Regel (Profil „Analog Stereo“, Sink-Lautstärke 1,0) | bleibt 100. WirePlumber gleicht den Hardware-Regler nicht an |
| 100 gespeichert (`alsactl store`), 127 eingestellt, Verstärker aus und an | **100**: Der Wert kommt aus `/var/lib/alsa/asound.state` (udev-Regel `90-alsa-restore.rules`), der DAC merkt sich nichts selbst |
| Raspberry Pi OS speichert den Zustand | beim Herunterfahren (`alsa-restore.service`) |
| Fernbedienung: Lauter, Leiser, Stumm (Play/Pause, Weiter, Zurück hat sie nicht) | **kein Ereignis** über USB-HID (`evtest`), der ALSA-Regler bleibt unverändert. Die Fernbedienung wirkt nur im Verstärker |

**Folgen:**

- PipeWire fasst den Regler nicht an. Er steht, wo er zuletzt stand, und
  niemand korrigiert ihn.
- Der Pegel hängt am gespeicherten Zustand, und der wird bei jedem
  Herunterfahren mit dem aktuellen Wert überschrieben. Ein einmal verstellter
  Regler bleibt also verstellt. Das Grundsystem muss 0 dB festlegen, zum
  Beispiel mit einer udev-Regel, die beim Anmelden des DAC alle
  `Playback Volume` auf das Maximum setzt, oder mit einem festen
  `asound.state` ohne Speichern beim Herunterfahren. Entscheidung in S2.3.
- Die HID-Schnittstelle des DAC bleibt stumm. „Fernbedienung des Verstärkers
  steuert die Wiedergabe“ entfällt.
