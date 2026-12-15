# Kiosk-Test (S8.1)

Auf t1000 am 13.12.2026, offizielles 7"-Touch-Display (DSI, 800×480),
Raspberry Pi OS Lite Trixie, cog 0.18.4 mit WPE WebKit 2.48.3 aus Debian.

## Urteil

**Bestanden.** cog zeigt die Weboberfläche direkt über DRM, ohne `cage` und
ohne anderen Compositor. Chromium wird nicht gebraucht.

| Prüfung | Ergebnis |
| --- | --- |
| Display erkannt | `card1-DSI-1` verbunden, 800×480. Touch `ft5x06`, Backlight `10-0045` |
| Pakete | `cog` (39 Pakete, 155 MB) und `libgles2`. Ohne `libgles2` stürzt der Renderer ab (`--no-install-recommends` lässt es weg) |
| Start | `cog --platform=drm --platform-params=renderer=gles http://localhost/`. Mit dem Standard-Renderer `modeset` scheitert der Framebuffer („Invalid argument“) |
| Vollbild, Darstellung | Seite füllt das Display, flüssig (Nutzer) |
| Touch | funktioniert, Kacheln und Rückfrage bedienbar (Nutzer) |
| Speicher (PSS) | etwa 200 MB: Web-Prozess 108 MB, cog 66 MB, Netzwerk-Prozess 26 MB. 3,3 GB bleiben frei |
| CPU im Leerlauf | 0 % |
| Verbindungen | nur zum Gerät selbst (`[::1]:80`) |
| Backlight | `bl_power` 4/0 schaltet das Licht aus und an. `brightness` (0 bis 255) gehört der Gruppe `video` und ist für sie schreibbar |

## Befund: Symbol fehlte

Das Zeichen ⏻ (U+23FB) fehlt in den Schriften des Pi und erschien als
Ersatzzeichen. Jetzt ein eingebettetes SVG, unabhängig von Schriften.

## Kiosk-Dienst (S8.2)

[`kiosk.service`](../../setup/etc/systemd/system/kiosk.service), ein
System-Dienst unter dem eigenen Benutzer `kiosk` (Gruppen `video`, `render`,
`input`). `install.sh` legt Benutzer und Pakete nur an, wenn am DSI-Anschluss
ein Display hängt, und schaltet den Dienst dann ein. Er wartet, bis der Kern
antwortet. Seit S12.2 (15.12.2026) richtet `install.sh` den Kiosk auf jedem
Pi ein, und die Unit prüft beim Start selbst, ob ein Display angeschlossen
ist (`ExecCondition`). Das Abbild aus Phase 12 kennt das Gerät noch nicht.

| Prüfung | Ergebnis |
| --- | --- |
| Dienst läuft | cog, Web- und Netzwerk-Prozess als `kiosk`, Seite geladen |
| Verbindungen | nur `[::1]:80` |
| Zugriff auf takefive | `/home/takefive` für `kiosk` verschlossen (Permission denied) |
| Zweiter Lauf von `install.sh` | „no change“ |
| VM ohne Display | weder cog noch Benutzer `kiosk`, Dienst aus |

**Zwei Schutzschichten:** WebKits eigene Sandbox (bubblewrap) und die
Einschränkungen von systemd (`ProtectSystem=strict`, `ProtectHome`,
`PrivateTmp`, `NoNewPrivileges`, `ProtectKernelModules`,
`ProtectControlGroups`, nur Unix-, IP- und Netlink-Sockets). Zwei
Einstellungen vertragen sich nicht mit bubblewrap und fehlen deshalb, mit
`systemd-run` einzeln geprüft:

- `DynamicUser=` schaltet `RestrictSUIDSGID=` fest ein: „bwrap: Can't open
  source /etc: Function not implemented“.
- `ProtectKernelTunables=` überdeckt Teile von `/proc`: „bwrap: Can't mount
  proc on /proc: Operation not permitted“.

Für das Schlafen des Displays (S8.3) reicht wahrscheinlich die Gruppe
`video` statt einer udev-Regel.

## Display schlafen (S8.3)

Auf t1000 am 13.12.2026 nach `install.sh` (`takefive` in der Gruppe `video`)
und Neustart, zum Testen mit `sleep_after = 30`.

| Prüfung | Ergebnis |
| --- | --- |
| Backlight gefunden | `/sys/class/backlight/10-0045`, beim Start auf 255 |
| Ohne Wiedergabe | nach 30 s dunkel (`display: dark`) |
| Wiedergabe beginnt | sofort an (`display: on`) |
| Berührung im Dunkeln auf eine Senderkachel | Display wacht auf, der Sender startet nicht (Nutzer) |

Danach wieder der Standard von 300 s.
