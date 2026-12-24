# Test-VM „takefive-dev“

Aufgesetzt am 3.12.2026 (S0.2). Die VM ersetzt für die Risiko-Tests den
fehlenden zweiten Pi 4.

## Aufbau

| Was | Wert |
| --- | --- |
| Wirt | MacBook mit M1 Pro, UTM 5.0.9, QEMU mit Hypervisor (arm64 ohne Emulation) |
| System | Debian 13.8 „trixie“, Cloud-Image `debian-13-generic-arm64.qcow2` (normaler Kernel mit Sound-Modulen), Kernel 6.12 |
| Hardware | 4 Kerne, 4 GB, 20 GB Platte, keine Anzeige, serielle Konsole auf `127.0.0.1:4555` (eine zweite VM braucht einen anderen Port: `VM_SERIAL_PORT`) |
| Netz | Bridged an `en0` (WLAN), Adresse per DHCP, Name `takefive-dev.local` über avahi |
| Zugang | `ssh $USER@takefive-dev.local` (Benutzer wie auf dem Mac, Schlüssel aus `VM_KEY`, siehe `scripts/dev.env.example`), `sudo` ohne Passwort |
| Audio | PipeWire 1.4.2, WirePlumber 0.5.8, Benutzer `takefive` mit linger, `snd-aloop` als DAC-Ersatz |

## Neu aufsetzen

```sh
scripts/vm/create.sh                         # VM in UTM anlegen und starten
scripts/build.sh                             # pibuz, shairport-sync, takefive bauen
scripts/test/provision.sh                    # takefive-dev.local einrichten
```

Schlüssel und Domain für die Skripte: `scripts/dev.local.env` (nicht im
Repo, Vorlage `scripts/dev.env.example`).

- `create.sh` lädt das Cloud-Image, prüft es gegen `SHA512SUMS` und baut ein
  Seed-Image für cloud-init: Hostname, ein Benutzer mit SSH-Schlüssel, keine
  Passwörter, avahi. Dann legt es die VM über die AppleScript-Schnittstelle
  von UTM an. Die Eigenheiten dieser Schnittstelle stehen im Skript.
- `provision.sh` installiert den PipeWire-Stapel und die Laufzeit-Pakete der
  gebauten Programme, richtet `snd-aloop` und den Benutzer `takefive` ein und
  kopiert die Programme nach `/usr/local/bin`. Es lässt sich wiederholt
  ausführen.

## Befehle als `takefive`

PipeWire läuft als Benutzerdienst von `takefive` ohne Anmeldung. Befehle, die
PipeWire ansprechen, brauchen dessen Umgebung:

```sh
uid=$(id -u takefive)
T() { sudo -u takefive XDG_RUNTIME_DIR=/run/user/$uid \
      DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/$uid/bus "$@"; }
T wpctl status
```

## Abspielen und mitschneiden

Was PipeWire auf `hw:Loopback,0,0` abspielt, lässt sich auf `hw:Loopback,1,0`
mitschneiden:

```sh
T pw-cat -p /tmp/t.wav &
T arecord -q -I -D hw:Loopback,1,0 -f S32_LE -r 48000 -c 2 -d 2 /tmp/l.raw /tmp/r.raw
sox -t raw -e signed -b 32 -c 1 -r 48000 /tmp/l.raw -n stat
```

Format und Rate des Mitschnitts müssen zur Abspielseite passen. Sie stehen in
`/proc/asound/Loopback/pcm0p/sub0/hw_params`.

Stolpersteine:

- **Zugriffsart:** PipeWire öffnet das Loopback nicht verschränkt
  (`MMAP_NONINTERLEAVED`). snd-aloop verlangt auf beiden Seiten dieselbe Art,
  sonst bricht `arecord` mit „Input/output error“ ab. Deshalb `-I` (eine Datei
  je Kanal, Rohdaten ohne WAV-Kopf) und **ohne** `-M`, das `-I` überschreibt.
- **Aufnahmeseite:** Eine WirePlumber-Regel
  (`~takefive/.config/wireplumber/wireplumber.conf.d/50-loopback.conf`)
  schaltet die Aufnahmeseite für PipeWire ab, damit nur `arecord` sie öffnet.
- Direkt mit `aplay` statt PipeWire kommt der Ton bit-genau an. Das Loopback
  selbst verändert also nichts.

## Erstes Ergebnis

Ein Sinuston mit Amplitude 0,5, mit `pw-cat` über PipeWire abgespielt, kommt
mit **0,032** an. WirePlumber stellt den Sink von sich aus auf Lautstärke 0,40,
in Software und kubisch (0,4³ ≈ 0,064, also etwa −24 dB). Ohne Konfiguration ist
der Weg also weder bit-genau noch in voller Lautstärke. Genau das muss die
Konfiguration aus R1/R2 verhindern (Sink fest auf 1,0, keine
Wiederherstellung gespeicherter Lautstärken).

## Grenzen der VM

- Kein echter DAC: Regler, Aussetzer bei hohen Raten und das An- und Abmelden
  des DAC lassen sich nur auf dem Pi prüfen.
- shairport-sync läuft laut seiner Doku in VMs nicht immer gut (R3).
- `query ip` von UTM erreicht den Gast-Agenten in dieser Konfiguration nicht.
  Die Adresse kommt über mDNS.
- Uhrzeit: Die VMs nehmen den Zeitserver, den das Netz anbietet (Router,
  `fd00::…`), und der antwortet nicht. War die VM pausiert, geht die Uhr
  nach (takefive-fresh am 13.12.2026 um 7½ Stunden, `tar` warnt beim
  Deploy). Abhilfe: `sudo date -s "@$(date +%s)"` vom Mac aus. Der Pi
  bekommt keinen Server vom Netz und nimmt den Debian-Pool.
- **`soloist ctl` wirkt auf das Spotify-Konto, nicht auf die VM.** Ist
  t1000 das aktive Gerät, startet `soloist ctl play` in der VM die
  Wiedergabe auf t1000 (am 13.12.2026 passiert: AirPlay auf t1000 wurde
  pausiert). In der VM nur benutzen, wenn sie in der Spotify-App als Gerät
  gewählt ist. Dasselbe gilt für pibuz und Qobuz.
- Startgrenzen von systemd zählen nach der monotonen Uhr, und die steht
  still, solange die VM pausiert ist (takefive-dev am 13.12.2026: seit dem
  4.12. erst 15 Stunden). `soloist-update` (8 Starts in 6 h) blieb so ab dem
  10.12. gesperrt. Abhilfe: `systemctl --user reset-failed soloist-update`.
  Auf dem Pi läuft die Uhr durch.

## Zweite, frische VM

Für Abnahmen von Null an (S3.5) gibt es eine zweite VM neben `takefive-dev`:

```sh
VM_NAME=takefive-fresh VM_DIR=~/VMs/takefive-fresh VM_SERIAL_PORT=4556 scripts/vm/create.sh
scripts/test/provision.sh $USER@takefive-fresh.local
```

Das Abbild aus `~/VMs/takefive-dev` lässt sich vorher hineinkopieren, das
Skript prüft es gegen die Prüfsummen von Debian und lädt es nur neu, wenn es
nicht passt.
