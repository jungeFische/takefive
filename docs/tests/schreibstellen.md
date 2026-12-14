# Schreibstellen auf der SD-Karte (S10.1)

Auf t1000 ab dem 14.12.2026, um zu entscheiden, ob und wie ein
schreibgeschütztes Root nötig ist (Plan, Phase 10). Gemessen mit den
Schreibzählern der Karte (`/sys/block/mmcblk0/stat`), `write_bytes` je
Prozess (`/proc/<pid>/io`) und `fatrace` (Debian-Paket 0.18.0), das als
vorübergehender Dienst `tf-fatrace` jeden Schreibzugriff nach `/tmp` (im
Arbeitsspeicher) protokolliert.

**Stand: Zwischenergebnis** nach etwa einer Stunde. Die Aufzeichnung über
mehrere Tage läuft.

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

## Offen

- Aufzeichnung über einige Tage im Alltag (alle Quellen, Kiosk, nachts).
- Einordnung jeder Schreibstelle: flüchtig, Datenpartition oder entfällt.
- Wahl des Wegs (A, B oder C, siehe Plan).
