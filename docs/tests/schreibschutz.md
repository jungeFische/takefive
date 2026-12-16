# Schreibschutz (Phase 10, Weg A)

Root nur lesend über `overlayroot` (Änderungen im Arbeitsspeicher), dazu
eine beschreibbare Datenpartition für das, was einen Neustart überstehen
muss. Entscheidung und Schreibstellen: [Schreibstellen](schreibstellen.md).

## Aufbau (S10.2)

- **Datenpartition:** ext4, 512 MB, Bezeichnung `takefive-data`, im Abbild
  direkt hinter Root (`scripts/image/make-image.sh`). Root hat dafür eine
  feste Größe (Basis und 2 GB mehr): Raspberry Pi OS würde Root beim ersten
  Start bis ans Ende der Karte vergrößern (`resize` in `cmdline.txt`, Skript
  `resize_early` in der initramfs). Das Abbild nimmt `resize` heraus.
- **Einhängen:** `install.sh` erkennt die Partition an ihrer Bezeichnung und
  hängt sie als `/data` ein. Fünf Verzeichnisse darauf liegen per Bind-Mount
  an ihrem gewohnten Ort; was dort schon lag, zieht mit um:

  | auf `/data` | Ort | Inhalt |
  | --- | --- | --- |
  | `soloist` | `~takefive/.local/share/soloist` | Anmeldung, API-Schlüssel, Zustand |
  | `opt-soloist` | `/opt/soloist` | das Programm, vom Update getauscht |
  | `pibuz` | `~takefive/.local/share/pibuz` | `settings.toml` mit der Geräte-ID für Qobuz Connect |
  | `timesync` | `/var/lib/systemd/timesync` | `clock`: die Uhrzeit beim Start ohne Netz |
  | `journal` | `/var/log/journal` | das Journal, dauerhaft |

  Ohne die Partition (t1000 mit seiner heutigen Karte, die Test-VM ohne
  zweite Platte) ändert sich nichts.
- **Geräte-ID von pibuz:** pibuz legt `qconnect.device_uuid` beim ersten
  Verbinden an, nicht bei `pibuz settings set`. Das Abbild enthält also
  keine, jedes Gerät bekommt seine eigene. Mit Overlay ginge sie auf Root
  bei jedem Start verloren, und das Gerät erschiene in Qobuz jedes Mal neu;
  deshalb liegt pibuz' Datenverzeichnis auf `/data`.
- **Schalter:** `sudo tf-readonly on|off|status`, wirkt ab dem nächsten
  Start. Setzt `overlayroot=tmpfs:recurse=0` in `cmdline.txt`, nicht die
  Einstellung von `raspi-config`: Die schreibt `overlayroot=tmpfs`, und
  damit wäre auch `/data` nur lesend (`recurse` ist dort 1). `on` verlangt
  `/data`, `overlayroot` und `busybox`. `install.sh` bricht bei aktivem
  Schutz ab, weil jede Änderung beim nächsten Start verloren wäre.

## In der Test-VM (S10.2)

Am 16.12.2026. Die VM bekam eine zweite Platte (512 MB, VirtIO), formatiert
als `takefive-data`.

| Schritt | Ergebnis |
| --- | --- |
| `deploy.sh` | 9 Änderungen: `/data` in `fstab`, fünf Verzeichnisse umgezogen (Journal 81 MB, Soloist 32 MB Programm und 1 MB Zustand); zweiter Lauf `no change` |
| Neustart | `/data` und die fünf Bind-Mounts stehen, alle Dienste laufen, nichts fehlgeschlagen. Soloist stellt seine Sitzung wieder her, das Journal kennt die Starts davor |
| Overlay, erster Versuch | Kernel-Panik in der initramfs: `mount: invalid option --`, „failed to move root away“. Der VM fehlte busybox; `mount` von klibc kennt `--move` nicht. Das Abbild hat busybox (1.37.0); `install.sh` setzt es auf dem Pi trotzdem ausdrücklich, `tf-readonly on` prüft es. Zurück über die UEFI-Shell der VM (GRUB-Stub auf der EFI-Partition vorübergehend ersetzt) |
| Overlay mit busybox | Root ist das Overlay. `/data`, Journal, Uhrzeit, Soloist und pibuz bleiben beschreibbar und überdauern den Neustart (`clock` nach dem Start neu geschrieben). Alle Dienste von takefive laufen, Soloist stellt seine Sitzung wieder her |
| Nur in der VM | Root war als Overlay nur lesend statt im Arbeitsspeicher beschreibbar: Debians GRUB setzt immer `ro`, `overlayroot` hängt das Overlay dann nur lesend ein, und `systemd-remount-fs` kann es nicht umschalten (der Kernel lehnt die Optionen beim Remount ab). Der Pi hat kein `ro` in `cmdline.txt`. Ob `systemd-remount-fs` dort trotzdem als fehlgeschlagen erscheint, zeigt S10.4 |
| Zurück | `overlayroot-chroot` (aus dem Paket `overlayroot`) macht das echte Root darunter beschreibbar; `update-grub` geht darin nicht (`/dev` fehlt), der Eintrag wurde aus `grub.cfg` gestrichen |

Das Abbild mit Datenpartition (in der VM gebaut): Root 4,4 GB mit 1,9 GB
frei, `/data` 488 MB, gepackt 948 MB. Der zweite Lauf von `install.sh` im
chroot meldet `no change`.

Auf t1000 (heutige Karte, ohne Datenpartition) am 16.12.2026, ohne
laufende Wiedergabe: 4 Änderungen (`overlayroot` installiert, die initramfs
dabei neu erzeugt, `tf-readonly`), der zweite Lauf meldet `no change`.
`cmdline.txt` unverändert, `tf-readonly status`: beschreibbar. Alle Dienste
laufen, nichts fehlgeschlagen.

## Updates bei Schreibschutz (S10.3)

- **Soloist-Update:** schreibt nur nach `/opt/soloist` (auf `/data`) und
  `/tmp` (Arbeitsspeicher), braucht also kein beschreibbares Root.
- **`deploy.sh`:** erkennt den Schutz (`overlayroot=` in `/proc/cmdline`)
  vor dem Kopieren und fragt, ob es ihn abschalten soll. Dann:
  `tf-readonly off`, Neustart, Bündel kopieren, `install.sh`,
  `tf-readonly on`, Neustart; dazwischen wartet es, bis das Gerät wieder
  antwortet. Erst nach dem ersten Neustart kopieren, weil `/tmp` im
  Arbeitsspeicher liegt. Schlägt `install.sh` fehl, bleibt Root
  beschreibbar, zum Nachsehen. Ohne Terminal bricht es mit einem Hinweis ab.
- **`apt`, Umbenennen, Einstellungen:** von Hand, `tf-readonly off`,
  Neustart, ändern, `tf-readonly on`, Neustart (Anleitung, „Maintenance“).
- **Verworfen: `overlayroot-chroot`** (aus `overlayroot`), das das echte
  Root unter dem Overlay beschreibbar macht und einen Neustart sparen
  würde. Es reicht `/run` des laufenden Systems in den chroot durch (dann
  hielte `install.sh` ihn für ein laufendes System und schaltete Dienste),
  `/dev` fehlt, `/data` ist darin nicht eingehängt (pibuz' Einstellungen
  landeten auf dem verdeckten Root), und Änderungen an der unteren Schicht
  eines eingehängten Overlays nennt der Kernel „undefiniert“.

In der Test-VM am 16.12.2026, Overlay über GRUB:

| Prüfung | Ergebnis |
| --- | --- |
| `soloist-update --force` als `takefive` | neues Programm auf `/data/opt-soloist`, Soloist neu gestartet und aktiv |
| `deploy.sh` ohne Terminal | bricht vor dem Kopieren ab: „root is read-only; run this in a terminal to confirm two restarts“ |
| Ablauf mit `tf-readonly` | nicht in der VM: `tf-readonly` schreibt `cmdline.txt` des Pi, und Root ist in der VM als Overlay nur lesend (GRUB setzt `ro`). Auf dem Pi in S10.4 |

Offen für den Pi (S10.4): Root als Overlay beschreibbar und nach dem Start
leer, `deploy.sh` mit beiden Neustarts, Stecker ziehen während der
Wiedergabe und während eines Soloist-Updates.
