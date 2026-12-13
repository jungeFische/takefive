# R7: WLAN und mDNS auf dem Pi (T2.2.7)

Test-Karte in t1000, Raspberry Pi OS Lite Trixie. Erst über Nacht vom 4. auf
den 5.12.2026 mit dem Stand vor dem Deploy, dann acht Tage (5. bis
13.12.2026) mit `install.sh` und `deploy.sh` auf Stand `1dff00d`.

## Urteil

**Bestanden**, mit einer Abhilfe. Das WLAN ist stabil, das Gerät bleibt in
allen Apps sichtbar. avahi benannte sich vor dem Deploy in
`takefive-test-2.local` um. Mit avahi nur über IPv4 (T3.3.5) passierte das in
acht Tagen nicht mehr. Das ist aber noch kein Beleg für die Abhilfe: In
dieser Zeit meldete pibuz nicht den Hostnamen, sondern
`Pibuz-takefive-test.local` (T3.3.4). Seit dem 13.12.2026 heißt das Gerät
`t1000`, und pibuz meldet wieder genau diesen Namen. Ein Neustart des
Routers ist noch nicht geprüft.

## Über Nacht, Stand vor dem Deploy

Ein Skript auf dem Mac prüfte alle 5 Minuten von 21:10 bis 09:00: Ping auf
`takefive-test.local`, Sichtbarkeit von `_raop._tcp` (AirPlay) und
`_qobuz-connect._tcp` per `dns-sd -B`, dazu `GET /api/state`.

| Prüfung | Ergebnis (gut 140 Messungen) |
| --- | --- |
| WLAN | Stromsparmodus aus, 5 GHz, −63 dBm |
| Ping | 1 Aussetzer (22:51) |
| AirPlay sichtbar | immer |
| Qobuz sichtbar | 1 Aussetzer (22:51) |
| `/api/state` | 3 Aussetzer (22:51, 03:02, 03:07) |

Im Journal des Pi steht zu keinem der Aussetzer etwas: kein Neustart, keine
Meldung des Kerns, des WLANs oder von avahi. Sie lagen vermutlich auf der
Seite des Macs.

avahi hieß da schon `takefive-test-2.local`. `takefive-test.local` war nur
erreichbar, weil pibuz den Namen selbst meldet. Ursache und Abhilfe in
T3.3.5.

## Acht Tage nach dem Deploy

| Prüfung | Ergebnis |
| --- | --- |
| WLAN | Stromsparmodus aus, 5 GHz, −55 dBm. Getrennt nur beim ersten Verbinden nach dem Start |
| avahi | `takefive-test.local`, kein Namenskonflikt (pibuz meldete einen anderen Host, siehe oben) |
| Wiedergabe | Qobuz mit 44,1, 96 und 192 kHz, AirPlay, an mehreren Tagen |
| Puffer-Unterläufe | keine (vorher 31 an einem Abend, T2.3.4) |
| Apps | Qobuz findet das Gerät, Wiedergabe startet ohne Eingriff am Pi |

## Offen

- Router-Neustart: Danach wieder in allen drei Apps sichtbar?
