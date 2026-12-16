# Soloist-Updates (S5.2)

In der Test-VM ([vm.md](vm.md)) am 4.12.2026.

## Aufbau

Entscheidung vom 4.12.2026: Nicht der Kern aktualisiert Soloist, sondern ein
Skript mit systemd. Der Kern braucht so keinen HTTPS-Client und keine
Krypto-Crates (Ziel 2).

- [`setup/lib/soloist-update`](../../setup/lib/soloist-update), installiert
  nach `/usr/local/lib/takefive/`, läuft als Benutzer `takefive`:
  - HEAD auf `soloist-builds.spotifycdn.com`, Vergleich von `Last-Modified`
    und `ETag` mit `/opt/soloist/build.info`
  - nur bei Unterschied: Download, `tar`, Prüfung auf ELF und Mindestgröße,
    Austausch per `rename`
  - Neustart von Soloist erst, wenn Spotify laut `/api/state` nicht spielt.
    Bis dahin läuft der alte Prozess weiter. Läuft Soloist gar nicht, startet
    das Skript es.
- `soloist-update.timer`: täglich, zufällig bis zu 1 h verzögert, holt
  verpasste Läufe nach (`Persistent=true`). Seit S12.4 (16.12.2026)
  stattdessen 2 min nach jedem Start und täglich, zufällig bis zu 10 min
  verzögert; siehe [Abbild](abbild.md#soloist-beim-ersten-start-s124).
- `soloist.service`: `OnFailure=soloist-update.service`. Ein abgelaufener
  Build endet mit Exit 10, `RestartPreventExitStatus=10` verhindert den
  sinnlosen Neustart, und das Update übernimmt.
- `soloist-update.service`: bei Fehler (kein Netz, falsche Uhrzeit beim
  Start ohne RTC) nach 10 min erneut, höchstens 8-mal in 6 h.
- `/opt/soloist` gehört `takefive`. Soloist läuft ohnehin als `takefive`, das
  Austauschen gibt also keine zusätzlichen Rechte.

## Ergebnisse

| Prüfung | Ergebnis |
| --- | --- |
| Erster Lauf (Build vom 3.12. installiert, neuer vom 4.12. 12:27 da) | neuer Build geladen, Soloist neu gestartet |
| Zweiter Lauf | nur HEAD, „Soloist is current“ |
| Künstlich abgelaufener Build (Skript mit `exit 10`, `build.info` veraltet) | `OnFailure=` startet das Update, Build ersetzt, Soloist läuft nach wenigen Sekunden |
| Erzwungenes Update (`--force`), während Spotify spielt | Build ausgetauscht, Soloist läuft mit derselben PID ungestört weiter. Nach `pause` Neustart innerhalb von etwa 20 s, Sitzung erhalten (Titel, Position), `play` setzt fort |

Der Server liefert `Last-Modified` und `ETag`, keine Prüfsumme außer
`x-amz-checksum-crc32c`. Wie bisher wird nur geprüft, ob die Datei ein
ELF-Programm ist (siehe [SECURITY.md](../../SECURITY.md)).
