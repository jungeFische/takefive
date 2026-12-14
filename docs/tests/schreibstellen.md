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

## Offen

- Aufzeichnung über einige Tage im Alltag (alle Quellen, Kiosk, nachts).
- Einordnung jeder Schreibstelle: flüchtig, Datenpartition oder entfällt.
- Wahl des Wegs (A, B oder C, siehe Plan).
