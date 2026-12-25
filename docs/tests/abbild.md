# Abbild (Phase 12)

## Einrichtung im chroot (S12.2)

Am 15.12.2026 in der arm64-VM (Debian Trixie, UTM, ohne Emulation) mit
[`scripts/image/make-image.sh`](../../scripts/image/make-image.sh) und einem
Bündel aus [`scripts/bundle.sh`](../../scripts/bundle.sh) (takefive bei
`7364707` mit den Änderungen aus S12.2, pibuz 2.8.1, shairport-sync 5.6.3,
nqptp 1.2.9).

Basis: `2026-12-15-raspios-trixie-arm64-lite.img.xz`
([`base.env`](../../scripts/image/base.env)), SHA-256 geprüft. Boot (FAT,
512 MB) und Root (ext4, 2,4 GB), Root um 1 GB vergrößert.

`install.sh` erkennt den chroot daran, dass kein systemd läuft
(`/run/systemd/system` fehlt; das Skript hängt ein leeres `/run` ein). Dann
richtet es nur ein und startet nichts.

| Prüfung | Ergebnis |
| --- | --- |
| Erster Lauf | 69 Änderungen: Pakete (PipeWire, mpv, cog), Programme, Konfiguration, Benutzer `takefive` und `kiosk`, Units eingeschaltet, `config.txt` |
| Zweiter Lauf | `install.sh: no change` |
| Root danach | 2,2 GB belegt, 947 MB frei |
| `machine-id` | `uninitialized`, wie in der Basis (Zeichen für den ersten Start) |
| SSH-Host-Schlüssel, cloud-init | keine im Abbild, cloud-init nicht gelaufen und nicht abgeschaltet |
| Soloist | nicht im Abbild, `soloist.service` nicht eingeschaltet (S12.4) |

## Erster Start im Container (S12.2)

Eine Kopie des Abbilds, Root und Boot eingehängt, gestartet mit
`systemd-nspawn --boot --private-network`. Was einen Pi braucht, fehlt
dabei: Kernel, Firmware, Audio, Display, WLAN.

| Prüfung | Ergebnis |
| --- | --- |
| Erster Start | `machine-id` neu gesetzt, SSH-Host-Schlüssel erzeugt |
| Dienste von `takefive` | PipeWire, WirePlumber, pibuz, shairport-sync, mpv und der Kern laufen. Der Kern antwortet auf `/api/state` |
| Name | pibuz übernimmt den Hostnamen beim Start (`qconnect.device_name = raspberrypi`) |
| Kiosk | eingeschaltet, ohne Display übersprungen (`Result: exec-condition`), nicht fehlgeschlagen |
| Fehlgeschlagen | nur, was im Container fehlt: `rpi-eeprom-update`, `systemd-growfs-root`, `systemd-remount-fs`, zram |
| Wartet | `systemd-networkd-wait-online` ohne Netz, dahinter cloud-init und nqptp |

Ein erster Versuch ohne `--private-network` teilte sich das Netz mit der VM:
ssh und nqptp fanden ihre Ports belegt, avahi wich auf `raspberrypi-N` aus.
Für den Container also immer ohne Netz.

## Auf einem laufenden Gerät (S12.2)

`deploy.sh` auf die Test-VM, auf der takefive schon lief: 3 Änderungen
(`kiosk.service`, `pibuz.service`, `versions`), der zweite Lauf meldet
`no change`. Die Zeitzone bleibt, wie sie ist; `install.sh` setzt sie nicht
mehr, das übernimmt der Imager.

Danach auf t1000, ohne laufende Wiedergabe: dieselben 3 Änderungen, pibuz
und der Kiosk neu gestartet, der zweite Lauf meldet `no change`. Alle
Dienste laufen, auch `kiosk.service`; pibuz heißt weiter `t1000`.

## Packen (S12.3)

Am 15.12.2026 in der VM mit demselben Bündel: `make-image.sh` lädt die Basis
aus dem Zwischenspeicher, richtet ein, schreibt die Paketliste (870 Pakete)
und die Versionen, gibt die freien Blöcke von Root mit `fstrim` frei und
packt mit `xz -6` auf 4 Kernen. Dauer 4 min 18 s.

| Datei | Größe |
| --- | --- |
| `takefive-test.img.xz` | 929 MB gepackt (Grenze 2 GB), `xz -t` sauber |
| entpackt | 4,2 GB (Basis 3,1 GB und 1 GB mehr Root); so viel schreibt der Imager auf die Karte |

Das Quellarchiv (`scripts/image/sources.sh`) auf dem Mac: takefive, pibuz,
shairport-sync und nqptp in den festgelegten Versionen, 2 MB.

## Probelauf auf GitHub (S12.3)

Workflow `image` auf `ubuntu-24.04-arm`, ausgelöst durch einen Tag auf einem
Test-Branch, der danach wieder gelöscht wurde.

| Lauf | Ergebnis |
| --- | --- |
| `v0.0.0-test.1` | Fehler in `make-image.sh` nach gut einer Minute: `sudo` auf dem Runner behält `HOME=/home/runner`, und `systemctl --user` suchte die Units von `takefive` dort. Behoben: der chroot startet mit leerer Umgebung, `install.sh` setzt `HOME` für `takefive` selbst. In der VM mit durchgereichtem `HOME` nachgestellt und geprüft |
| `v0.0.0-test.2` | grün in 10 min 25 s: Programme 4 min, Abbild 6 min (mit `xz -t`), Attestation und Upload unter 20 s. Artefakt 918 MB mit Abbild, Paketliste, Versionen, Bündel, Quellarchiv und `SHA256SUMS` |

Die Prüfsummen und die Attestation von außen nachzuprüfen (Herunterladen,
`sha256sum -c`, `gh attestation verify`) steht noch aus.

Seit dem 25.12.2026 baut der Workflow kein pibuz mehr (nächster Abschnitt);
auf GitHub ist er seitdem nicht gelaufen.

## Ohne pibuz (T12.3.7)

takefive bietet keine fertigen Builds von pibuz an, weil es ein
inoffizieller Client für Qobuz ist. Der Workflow baut es deshalb nicht,
`bundle.sh --public` lässt es weg, und `make-image.sh` bricht ab, wenn es
trotzdem auftaucht. Am 25.12.2026 in der Test-VM:

| Prüfung | Ergebnis |
| --- | --- |
| Bündel mit pibuz (`bundle.sh` ohne `--public`) | sofort abgelehnt, Exit 1, kein Abbild |
| pibuz an anderer Stelle im Bündel (`setup/lib/`) | nach dem Einrichten im Abbild gefunden, Exit 1, nichts gepackt |
| Öffentliches Bündel | Abbild mit 940 MB, zweiter Lauf von `install.sh` meldet `no change` |
| Gepacktes Abbild durchsucht | weder pibuz noch Soloist, nur die Unit `pibuz.service` und leere Datenordner |
| Start im Container | PipeWire, WirePlumber, shairport-sync, mpv und der Kern laufen, kein Dienst fehlgeschlagen. `pibuz.service` ist nicht eingeschaltet, der Kern meldet einmal, dass er pibuz nicht erreicht |
| Quellarchiv | nur takefive und shairport-sync |

Noch nicht geprüft: pibuz mit `deploy.sh` auf einem Gerät aus diesem Abbild
nachrüsten.

## Soloist beim ersten Start (S12.4)

Am 16.12.2026 in der Test-VM nachgestellt: Programm und API-Schlüssel von
Soloist entfernt (gesichert und danach gelöscht), dann ein Neustart. Die
gespeicherte Spotify-Connect-Sitzung blieb liegen.

| Schritt | Ergebnis |
| --- | --- |
| Start ohne Programm und Schlüssel | `soloist.service` eingeschaltet, aber übersprungen (`ConditionPathExists=…/credentials/api_key was not met`), nicht fehlgeschlagen. Ohne die Bedingung endet Soloist ohne Schlüssel sofort mit Exit 1 („API key setup is incomplete“) und liefe alle 5 s neu an |
| Timer | `OnStartupSec=2min` mit bis zu 10 min Zufall: Soloist nach 10 min geladen, startet ohne Schlüssel weiterhin nicht |
| `sudo tf-soloist-key` | Schlüssel vom Mac über die Standardeingabe, nirgends angezeigt: gespeichert, Soloist gestartet, Sitzung wiederhergestellt |
| `setup-api-key` | überschreibt einen gespeicherten Schlüssel ohne Rückfrage; das Entfernen vorher ist nicht nötig |
| Abbild | neu gebaut: `soloist.service` und `soloist-update.timer` eingeschaltet, `/opt/soloist` leer und `takefive` gehörend, zweiter Lauf `no change`, 929 MB |
| Spotify-App | `takefive-dev` unter „Devices“, spielt; der Ton läuft in der VM ins `snd-aloop` (Kern: aktive Quelle `soloist`, 44,1 kHz, Loopback `RUNNING`), hörbar ist dort nichts |

Danach auf t1000, ohne laufende Wiedergabe: 6 Änderungen (Units, Skripte,
`tf-soloist-key`), Soloist neu gestartet, der zweite Lauf meldet
`no change`. Alle Dienste laufen.
