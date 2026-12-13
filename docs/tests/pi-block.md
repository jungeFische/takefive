# Testblock auf t1000 (S2.2)

Checkliste für den Block auf dem Pi 4 mit einer Test-SD-Karte. Während des
Blocks spielt t1000 keine Musik. Termin nur nach Absprache. Ergebnisse kommen
in die Dateien der jeweiligen Tests (`r1-dac.md` usw.).

Kurzschreibweise in den Befehlen: `T` führt einen Befehl als `takefive` mit
dessen PipeWire-Umgebung aus (siehe [vm.md](vm.md)).

**Stand 4.12.2026:** Der Kern läuft mit (`provision.sh` richtet ihn ein) und
routet selbst. `tf-route` braucht es nur noch, wenn der Kern gestoppt ist. Der
Zustand steht unter `http://takefive-test.local/api/state`. Der Block deckt
auch die Abnahme des ersten Wurfs (S5.4) ab, vorläufig mit `provision.sh`
statt `install.sh`.

## Vorher (ohne Pi)

1. **Material:** eine zweite microSD-Karte (ab 16 GB), ein Kartenleser am Mac.
2. **Test-Karte schreiben** mit dem Raspberry Pi Imager (macht der Nutzer, weil
   das WLAN-Passwort hineingehört):
   - In den Einstellungen des Imagers die Telemetrie ausschalten.
   - Gerät: Raspberry Pi 4. System: „Raspberry Pi OS Lite (64-bit)“ (Trixie).
   - Anpassungen:
     - Hostname `takefive-test`
     - Benutzer `admin` (Beispiel; ein Passwort verlangt der Imager, gebraucht
       wird es nicht)
     - SSH an, „nur Public-Key“, der eigene öffentliche Schlüssel
       (etwa `~/.ssh/id_ed25519.pub`)
     - WLAN mit Land DE
     - Zeitzone Europe/Berlin, Tastatur de
3. Auf dem Mac `scripts/build.sh` laufen lassen, falls sich etwas geändert hat.

## Ablauf am Termin

Geschätzt 3 bis 4 Stunden, dazu R7 über mehrere Stunden.

### 1. Umstecken (15 Minuten)

- [ ] Volumio sauber herunterfahren (`ssh volumio@t1000… sudo poweroff`), Strom
  ab.
- [ ] Volumio-Karte entnehmen und unverändert beiseitelegen. Sie ist der
  Rückweg, ein Abbild wird nicht gezogen (Entscheidung des Nutzers, 4.12.2026).
- [ ] Test-Karte einsetzen, Strom an. DAC und Verstärker sind an.
- [ ] Warten, bis `ssh admin@takefive-test.local` geht.

### 2. Einrichten (20 Minuten)

- [ ] `scripts/test/provision.sh admin@takefive-test.local`
- [ ] Neustart (Klinken- und HDMI-Ton aus). Danach `aplay -l`: nur noch der DAC
  (und eventuell die Karten des Displays).
- [ ] `T wpctl status`: Parkplatz und der USB-DAC (`…usb-MISSION…pro-output-0`)
  als Sinks.

### 3. R1 Teil 2: DAC-Regler (30 Minuten)

Ziel: Der Regler bleibt auf 0 dB, PipeWire fasst ihn nicht an.

- [ ] Wert direkt nach dem Start: `amixer -c M20 contents` (beide Elemente).
- [ ] Regler bewusst auf einen anderen Wert stellen
  (`amixer -c M20 cset numid=4 100,100`), PipeWire und WirePlumber neu starten.
  Bleibt der Wert? Erst mit der Regel `20-takefive-dac.conf` („Pro Audio“),
  dann ohne sie (Datei umbenennen, WirePlumber neu starten).
- [ ] Während Wiedergabe (Qobuz, der Kern routet): Regler unverändert?
  `probe`: Sink und Stream auf 1,0, keine `softVolumes` ≠ 1.
- [ ] Gespeicherten Zustand auf 0 dB setzen (`amixer … 127,127`,
  `sudo alsactl store`), Verstärker aus und wieder an. Wert nach dem
  Wiederkommen? Kommt er von `alsactl restore` oder vom DAC selbst? Dazu
  einmal mit anderem gespeichertem Wert wiederholen.
- [ ] HID-Tasten: `sudo apt-get install evtest`, `sudo evtest`, das
  MISSION-Gerät wählen. Der Nutzer drückt auf der Fernbedienung Lautstärke,
  Stumm, Play/Pause, Weiter, Zurück. Was kommt an? Ändert eine Lautstärketaste
  den ALSA-Wert?

### 4. R2 auf dem Pi: Raten und Last (30 Minuten)

- [ ] Qobuz-Titel 16/44,1, 24/96 und 24/192 über pibuz (der Kern routet).
- [ ] Je Titel: `cat /proc/asound/card*/pcm0p/sub0/hw_params` (Rate, Format
  `S32_LE`), `T probe`.
- [ ] Bei 192 kHz eine Minute `T pw-top -b` (Spalte ERR), `top` (Last), im
  Journal nach Unterläufen suchen.
- [ ] Hören (Nutzer): Aussetzer? Knacken oder Lücke beim Wechsel zwischen
  Titeln verschiedener Rate?

### 5. R3 und R4 auf dem Pi (20 Minuten)

- [ ] AirPlay vom iPhone (Apple Music). Taktanpassung am echten DAC:
  shairport-sync kurz mit `--statistics` (Drop-in wie in R3), Spalte
  „All Sync PPM“.
- [ ] T5.3.5: Wechselt Apple Music von AAC 48 kHz auf ALAC 44,1 kHz
  (`hw_params`)? Bleibt AirPlay dabei hängen? shairport-sync dafür mit `-v`.
- [ ] Spotify, `soloist ctl volume 50`: Stream bleibt auf 1,0.

### 5a. Erster Wurf: Wechsel der Quellen (20 Minuten, S5.4)

- [ ] Qobuz → Spotify → AirPlay → Qobuz, jeweils aus der App gestartet. Der
  Kern pausiert die vorige Quelle, die App zeigt die Pause.
- [ ] Je Wechsel `hw_params` am DAC: Rate der neuen Quelle. Hören (Nutzer):
  nie zwei Quellen gleichzeitig, kein Knacken.
- [ ] AirPlay in Apple Music pausieren und fortsetzen, während eine andere
  Quelle spielt: AirPlay kommt an den DAC.

### 6. R6: Kaltstart, DAC an und aus (30 Minuten)

- [ ] Dreimal `sudo reboot` mit eingeschaltetem Verstärker. Danach ohne Eingriff:
  alle Dienste aktiv, Parkplatz Standard-Sink, DAC da, Uhrzeit synchron
  (`timedatectl`). Qobuz, Spotify und AirPlay finden das Gerät.
- [ ] Einmal mit ausgeschaltetem Verstärker starten, nach dem Start einschalten.
  Erscheint der DAC in PipeWire?
- [ ] Während der Wiedergabe den Verstärker aus- und wieder einschalten. Wohin
  geht der Stream, solange der DAC fehlt (Parkplatz, nicht Dummy-Sink)? Wird er
  danach wieder mit dem DAC verbunden, oder muss der Kern neu verschieben?
- [ ] Knackt es, wenn PipeWire den DAC nach etwa 5 s Leerlauf schließt?
  (Nutzer hört hin.) Wenn ja: `session.suspend-timeout-seconds = 0` testen.
- [ ] Logs früherer Starts: `journalctl --list-boots`.

### 7. R7: WLAN und mDNS (Stunden)

- [ ] `iw dev wlan0 get power_save`: aus.
- [ ] Das Gerät über mehrere Stunden in Qobuz-, Spotify- und AirPlay-Auswahl
  sichtbar? Stichproben durch den Nutzer.
- [ ] avahi-Namenskonflikt wie in der VM (`takefive-test-2.local`)?
  `journalctl -u avahi-daemon | grep -i conflict`.
- [ ] Optional: Router-Neustart, danach wieder sichtbar?
- Ob R7 über Nacht läuft (dann bleibt t1000 bis zum Morgen ohne Volumio),
  wird am Termin entschieden.

### 8. Zurück zu Volumio (10 Minuten)

- [ ] `sudo poweroff`, Strom ab, Test-Karte entnehmen.
- [ ] Volumio-Karte einsetzen, Strom an.
- [ ] Prüfen, dass t1000 spielt (Qobuz, Spotify, AirPlay).
