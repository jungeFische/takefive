# Abnahme erster Wurf auf dem Pi (S5.4)

Auf t1000 mit der Test-Karte, Raspberry Pi OS Lite Trixie. Erster Durchgang
am 4.12.2026 zusammen mit dem Testblock S2.2, eingerichtet mit
`scripts/test/provision.sh`. Am 5.12.2026 mit `install.sh` und `deploy.sh`
auf den Stand des Grundsystems gebracht (T3.1.7), danach acht Tage im
Alltag. Gegenprüfung am 13.12.2026, Stand `98ade8d`.

## Urteil

**Bestanden.** takefive kann t1000 ohne Anzeige ersetzen. Die Test-Karte
bleibt in t1000, bis alles fertig ist (Entscheidung 13.12.2026). Damit
entfällt das Zurückstecken der Volumio-Karte.

| Kriterium aus dem Plan | Ergebnis |
| --- | --- |
| Alle drei Quellen laufen | Qobuz (44,1, 96 und 192 kHz), Spotify, AirPlay aus Apple Music. Im Alltag nach dem 5.12. Qobuz und AirPlay an mehreren Tagen, Spotify am 13.12. ([Soloist](kern-soloist.md#gegentest-auf-dem-pi-13122026)) |
| Wechsel ohne Mischung, `hw_params` mit der Rate der Quelle | 4.12.: Qobuz → Spotify → AirPlay → Qobuz → AirPlay, jedes Mal pausiert der Kern die vorige Quelle, DAC jeweils mit 192 / 44,1 / 48 kHz. 13.12.: Qobuz → Spotify, `hw_params` des DAC `S32_LE`, 44100 Hz |
| DAC nach Aus- und Einschalten des Verstärkers auf 0 dB | ja. 4.12. per Fernbedienung und Kippschalter ([R1](r1-dac.md), [R6](r6-kaltstart.md)). Seit dem 5.12. setzt die udev-Regel die Regler bei jedem Anmelden auf 0 dB: Der Verstärker war in acht Tagen zehnmal aus und an, danach beide Regler 127 (0 dB) |
| Kaltstart dreimal ohne Eingriff | dreimal am 4.12., etwa 24 s bis alle Dienste laufen ([R6](r6-kaltstart.md)). Mit dem installierten Stand einmal am 5.12., ohne Eingriff, auch ohne Verstärker: Der DAC kam später dazu |
| Danach steckt die Volumio-Karte wieder in t1000 | entfällt, die Test-Karte bleibt drin |

Einzelheiten: [R2](r2-pibuz.md) (Raten, Last), [R3](r3-airplay.md) (AirPlay),
[R4](r4-soloist.md) (Soloist), [R7](r7-wlan.md) (WLAN und mDNS).

## Acht Tage Alltag (5. bis 13.12.2026)

| Prüfung | Ergebnis |
| --- | --- |
| Puffer-Unterläufe | keine (vorher 31 an einem Abend, T2.3.4) |
| Name im Netz | `takefive-test.local`, kein Namenskonflikt (T3.3.5) |
| WLAN | stabil, Stromsparmodus aus |
| Soloist-Updates | fünf neue Builds, jeweils nachts eingespielt, Sitzung danach wiederhergestellt |
| `tf-check` | grün, mit Qobuz und mit Spotify |

## Auffällig, aber behoben oder hingenommen

- Kurze Lücke von etwa 0,7 s beim Wechsel zwischen Qobuz-Titeln
  verschiedener Rate (T2.3.3): hingenommen, Hinweis an pibuz.
- Underruns bei schnellen Downloads (T2.3.4): Echtzeit-Priorität über die
  Gruppe `pipewire`, seitdem keine.
- avahi benannte sich um (T3.3.5): avahi nur über IPv4.
- Eine offene Volumio-Seite im Browser fragt die gleiche IP laufend an
  (T4.6.3): Der Kern warnt nur noch einmal je Host und Origin.
- sudo verlangt auf einer frischen Karte ein Passwort (T3.1.5b):
  `install.sh` ändert sudo nicht, `deploy.sh` lässt sudo bei Bedarf fragen.
- SSH-Sitzungen starteten eine zweite PipeWire-Instanz (T3.1.5c):
  `install.sh` schaltet PipeWire nur für `takefive` ein. Auf dem Pi läuft
  seitdem nur diese Instanz.
- Der Kern schickt beim Wechsel die Pause manchmal zweimal (Sperrzeit nach
  der eigenen Pause), ohne Folgen.
