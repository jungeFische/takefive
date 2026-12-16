# Schreibstellen auf der SD-Karte (S10.1)

Auf t1000 ab dem 14.12.2026, um zu entscheiden, ob und wie ein
schreibgeschütztes Root nötig ist (Plan, Phase 10). Gemessen mit den
Schreibzählern der Karte (`/sys/block/mmcblk0/stat`), `write_bytes` je
Prozess (`/proc/<pid>/io`) und `fatrace` (Debian-Paket 0.18.0). fatrace
protokolliert jeden Schreibzugriff, zuerst als vorübergehender Dienst nach
`/tmp` (im Arbeitsspeicher). Weil t1000 regelmäßig ausgesteckt wird, läuft es
seit dem 14.12.2026 als fester Dienst `tf-fatrace` und schreibt nach
`/var/log/tf-fatrace.log` auf die Karte. Diese Schreibzugriffe werden über
die Größe des Protokolls herausgerechnet.

**Stand: Zwischenergebnis.** Die erste Messung (etwa eine Stunde) führte zu
Änderungen, die die Schreiblast senken (T10.1.5, siehe unten), danach wurde
neu gemessen. Die Aufzeichnung über mehrere Tage läuft. Ein unsauberer
Neustart von t1000 am 14.12.2026 (Stecker gezogen) hat die
erste Aufzeichnung beendet, sie läuft seit 11:53 Uhr neu.

## Einhängen

| Was | Wie |
| --- | --- |
| `/` | ext4, `noatime`, `commit=5` |
| `/boot/firmware` | vfat, `relatime` |
| `/tmp` | tmpfs, 1,9 GB |
| Journal | `Storage=persistent`, `SystemMaxUse=200M`, belegt 150 MB |

## Schreibmenge

| Zustand | Karte | davon Journal |
| --- | --- | --- |
| Qobuz, dann AirPlay spielt (5 min) | 8,2 MB, etwa 1,6 MB/min | 5,2 MB (systemd-journal), dazu 0,4 MB ext4-Journal, 0,2 MB Kiosk-Cache, 0,2 MB pibuz |
| Spotify spielte (10 min, Stichprobe) | 79 MB | Soloists Audio-Cache (siehe unten) |
| seit dem Start (4¾ h, mit drei Deploys) | 585 MB | |

Alle Werte oben sind vor den Änderungen gemessen. Danach, am 14.12.2026
auf t1000, je 5 Minuten:

| Zustand | Karte | vorher | größte Schreiber |
| --- | --- | --- | --- |
| Qobuz spielt | 0,87 MB und 1,23 MB, etwa 0,2 MB/min | 1,6 MB/min | systemd-journal 0,2 MB, ext4-Journal 0,03 MB |
| Spotify spielt | 5,3 MB, etwa 1 MB/min | etwa 8 MB/min | systemd-journal 1,2 MB, Soloist 0,46 MB (Datenbank), ext4-Journal 0,43 MB |

Bei Qobuz schrieb das Journal nur noch 4 Zeilen in 5 Minuten, pibuz'
Protokolldatei blieb leer. Bei Spotify stammen die meisten der 37
Journalzeilen von der Messung selbst (SSH-Anmeldung, `sudo`) und von
avahi. Etwa 3 MB lassen sich keinem laufenden Prozess zuordnen; das soll
die Aufzeichnung mit `fatrace` klären. Soloists Cache im Arbeitsspeicher
belegte nach 5 Minuten 28 MB (Grenze 100 MB).

Eine erste Messung im Leerlauf war unbrauchbar: Sie rief `sudo` je Prozess
auf, und jedes `sudo` schrieb zwei Zeilen ins Journal.

## Wer schreibt

- **Journal, vor allem wegen pibuz.** pibuz protokolliert während der
  Wiedergabe jede Nachricht von Qobuz Connect auf Stufe INFO (etwa 100
  Zeilen pro Minute, „Frame decoded“, „Queue events decoded“ …). Das
  Journal schreibt je Eintrag rund 6 KB auf die Karte (Indizes,
  Metadaten).
- **pibuz' eigene Protokolldatei.** Jede Zeile geht zusätzlich nach
  `~takefive/.local/state/pibuz/logs/pibuz.log`. Die Datei wird nur beim
  Start nach `.prev` gedreht und wächst sonst unbegrenzt (9,9 MB nach
  4¾ h). Stufe über `RUST_LOG` (env_logger in pibuz' Crate `qbz-log`).
- **Soloists Audio-Cache.** Soloist legt gespielte Titel in
  `~takefive/.cache/soloist/cache` ab (55 MB in 12 Dateien). Laut
  `soloist --help` ist die Größe ohne `--cache-size` unbegrenzt; mit
  `--cache-dir` lässt er sich verlegen.
- **Soloists Datenbank.** `~takefive/.local/share/soloist/cache/…/*.ldb`
  und `settings`: häufige kleine Schreibzugriffe, auch im Leerlauf.
- **Kiosk (cog).** WebKit schreibt einen Cache nach
  `/var/lib/kiosk/.cache/wpe` (über 100 Dateien in 24 h).
- Kleinere: systemd-Timer, NetworkManager, `timesync/clock`, WirePlumber
  (`~/.local/state/wireplumber`), cloud-init.

## Änderungen (T10.1.5)

- pibuz läuft mit `RUST_LOG=warn`. Das gilt für das Journal und für die
  eigene Protokolldatei.
- Soloist bekommt `-C %t/soloist -z 100`: Der Cache liegt unter
  `/run/user/<uid>` im Arbeitsspeicher und ist auf 100 MB begrenzt.
- Der Kiosk bekommt `XDG_CACHE_HOME` und `XDG_DATA_HOME` unter
  `/run/kiosk` (`RuntimeDirectory`), WebKit schreibt dann nicht mehr auf
  die Karte.
- `install.sh` löscht die alten Caches auf der Karte.

Dazu, aus der Einordnung (T10.1.7):

- Swap nur noch im Arbeitsspeicher (`/etc/rpi/swap.conf.d/60-takefive.conf`,
  `Mechanism=zram`); rpi-swap entfernt `/var/swap` beim nächsten Start.
- cloud-init ist abgeschaltet, sobald es die Ersteinrichtung beendet hat
  (`/etc/cloud/cloud-init.disabled`).
- `install.sh` löscht pibuz' alten Audio-Cache (638 MB). Die Reste des
  cog-Tests im Home des Admins sind von Hand gelöscht.

## Einordnung (T10.1.3)

Entwurf vom 14.12.2026, aus der Aufzeichnung seit dem Neustart und einer
Bestandsaufnahme aller Dateien, die sich seit dem 5.12.2026 geändert haben
(`find -newermt`). Wird nach der Aufzeichnung über mehrere Tage ergänzt.

Vier Antworten:

- **Datenpartition:** wird im Betrieb geschrieben und muss einen Neustart
  überstehen.
- **Wartung:** wird nur beim Einrichten oder Aktualisieren geschrieben
  (`deploy.sh`, `install.sh`, `apt`). Bei schreibgeschütztem Root nur im
  Wartungsmodus.
- **Flüchtig:** darf bei jedem Start verloren gehen.
- **Entfällt:** abschalten oder löschen.

| Schreibstelle | Wer, wie oft | Antwort |
| --- | --- | --- |
| `~takefive/.local/share/soloist` (Anmeldung, API-Schlüssel, Datenbank, Einstellungen, unter 1 MB) | Soloist, bei Wiedergabe mehrmals pro Minute | Datenpartition, als Ganzes: Welche Teile Soloist zum Wiederverbinden braucht, ist nicht dokumentiert |
| `/opt/soloist` | Soloist-Update, etwa alle 90 Tage, von selbst | Datenpartition (S10.3) |
| `/var/lib/systemd/timesync/clock` | timesyncd, nach jedem Abgleich | Datenpartition: Darauf beruht die Uhrzeit beim Start ohne Netz (Entscheidung vom 4.12.2026) |
| Journal `/var/log/journal` (167 MB) | jeder Dienst; bei Wiedergabe jetzt wenig | offen, siehe unten |
| `~takefive/.local/share/pibuz/settings.toml` (mit der Geräte-ID für Qobuz Connect) | `install.sh` über `pibuz settings set`, seit S12.2 auch jeder Start (Gerätename), die Geräte-ID beim ersten Verbinden | Datenpartition (S10.2): Mit Overlay entstünde sonst bei jedem Start eine neue Geräte-ID |
| `/etc`, `/usr/local`, `~takefive/.config` | `install.sh` | Wartung |
| `/var/lib/apt`, `/var/lib/dpkg`, `/var/cache/apt`, `/var/backups`, `/var/log/apt`, `/var/log/dpkg.log` | `apt` | Wartung |
| NetworkManager (`/var/lib/NetworkManager`: Zustand, Lease, gesehene Funknetze) | bei jeder Verbindung | flüchtig; die WLAN-Zugangsdaten unter `/etc` gehören zur Wartung |
| WirePlumber (`~takefive/.local/state/wireplumber`) | bei neuen Streams | flüchtig: Die Lautstärke bleibt ohnehin bei 100 %, das Routing setzt der Kern |
| `/var/lib/systemd/random-seed` | beim Start | flüchtig: Der Pi hat einen Zufallsgenerator in Hardware |
| `/var/lib/systemd/backlight`, `/var/lib/systemd/rfkill` | beim Start und Herunterfahren | flüchtig |
| Zeitstempel der Timer (`/var/lib/systemd/timers`, `~takefive/.local/share/systemd/timers`) | nach jedem Lauf | flüchtig. Folge: Timer mit `Persistent=true` laufen nach jedem Start einmal, darunter das Soloist-Update (eine Prüfung pro Start) |
| `/var/log/wtmp`, `/var/lib/logrotate/status` | Anmeldung, täglich | flüchtig |
| pibuz: `pibuz.lock`, `bundle_tokens.json`, Protokolldatei (jetzt leer) | beim Start | flüchtig |
| `/var/lib/kiosk` | nichts mehr seit T10.1.5 | flüchtig |
| Home des Admins (Shell-Verlauf, SSH) | bei Anmeldungen | flüchtig |
| cloud-init: `/var/lib/cloud`, `/var/log/cloud-init.log` (955 KB nach 70 Starts) | bei jedem Start, obwohl die Einrichtung abgeschlossen ist | entfällt: abgeschaltet (T10.1.7) |
| `apt-daily`, `apt-daily-upgrade` | täglich, holen Paketlisten | entfällt bei schreibgeschütztem Root; Updates nur in der Wartung |
| `man-db`, `dpkg-db-backup`, `e2scrub_all` | täglich | entfällt bei schreibgeschütztem Root |
| `/var/swap` (2 GB) | `rpi-zram-writeback.timer` schreibt selten genutzte Seiten aus dem komprimierten Swap im Arbeitsspeicher (zram) auf die Karte | entfällt: zram ohne Writeback reicht, Swap ist leer (3,7 GB RAM, 0,6 GB belegt); umgestellt (T10.1.7) |
| `~takefive/.cache/pibuz/playback` (638 MB vom 4.12.2026) | nichts mehr: Rest aus der Zeit vor `audio.cache_to_disk = false` | entfällt: gelöscht (T10.1.7) |
| `~admin/.cache/wpe`, `~admin/.local/share/wpe` | Rest eines Tests mit cog am 13.12.2026 | entfällt: gelöscht (T10.1.7) |

Nicht auf der Karte schreiben: der Kern (`takefive`), shairport-sync,
nqptp, mpv, PipeWire.

**Journal.** Zwei Möglichkeiten: auf der Datenpartition, kleiner begrenzt
(etwa 50 MB), oder flüchtig (`Storage=volatile`). Für die Datenpartition
spricht die Fehlersuche über einen Neustart hinweg: Der unsaubere Neustart
am 14.12.2026 ließ sich nur mit dem Journal des vorherigen
Starts einordnen. Für flüchtig spricht, dass die Datenpartition dann fast
nur noch Soloist und die Uhrzeit trägt. Bei Wiedergabe schreibt das
Journal jetzt etwa 40 KB pro Minute; was in den letzten Minuten vor dem
Ziehen des Steckers geschrieben wurde, kann ohnehin fehlen (journald
schreibt spätestens alle 5 Minuten fest, `SyncIntervalSec`).

## Entscheidung (T10.1.4)

Am 14.12.2026. t1000 wird regelmäßig am Stecker ausgeschaltet. Bisher war
er zweimal ohne Herunterfahren aus (13.12. und 14.12.2026), beide Male ohne
Befund: Root wurde normal eingehängt, ext4 meldete keine Fehler. Für
hunderte Stromausfälle im Jahr reicht das als Nachweis nicht.

- **Bis zum Abbild Weg C:** kein Schreibschutz, so wenig Schreiben wie
  möglich (die Änderungen oben).
- **Weg A mit dem Abbild (Phase 12):** Overlay aus `raspi-config` und eine
  kleine Datenpartition für Soloist, `/opt/soloist`, `timesync/clock` und
  das Journal. Auf der heutigen Karte müsste Root dafür offline verkleinert
  werden; das Abbild bringt die Partition von Anfang an mit.
- **Journal dauerhaft,** bei A auf der Datenpartition, damit sich nach dem
  Ausstecken sehen lässt, was vorher war.

## Offen

- Aufzeichnung über einige Tage im Alltag, besonders die Minuten vor dem
  Ausstecken (Leerlauf).
- Einordnung nach der Aufzeichnung prüfen.
