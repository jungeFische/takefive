# Stopp für jede Quelle (S7.5)

In der Test-VM ([vm.md](vm.md)) am 14.12.2026, Kern mit `POST /api/stop`.
Neu: ein Knopf „Stopp“ in Weboberfläche und Kiosk für jede Quelle, nicht
mehr nur für Webradio. Der Kern pausiert die aktive Quelle über ihre eigene
Schnittstelle und parkt ihren Stream; keine Quelle ist danach aktiv.

## Ergebnis

**Webradio bestanden** (VM). Qobuz, Spotify und AirPlay stehen noch aus
(Bedienung aus den Apps nötig, pibuz ist in der VM maskiert).

| Prüfung | Ergebnis |
| --- | --- |
| Sender starten (`POST /api/webradio/play/1`) | 204, nach etwa 6 s `active=webradio`, Route zum DAC |
| `POST /api/stop` | 202. Danach `active`, `playing` und `route` leer, mpv im Leerlauf (`idle-active` = true). Journal: „stop requested“, „paused Webradio“ |
| `POST /api/stop` ohne aktive Quelle | 202, nichts ändert sich |
| `GET /api/stop` | 405 |
| `POST /api/stop` mit fremdem `Origin` | 403 |
| `POST /api/webradio/stop` | 404 (entfernt) |

Unit-Tests der Zustandsmaschine: Stopp pausiert die aktive Quelle und
parkt; ohne aktive Quelle nichts; eine aktive Quelle, die gerade nicht
spielt (Sender puffert), wird trotzdem pausiert; eine Quelle, die die Pause
ignoriert, bleibt im Parkplatz, auch wenn sich ihr Stream ändert; wer
gleich danach in der App wieder spielt, startet normal (die Sperrzeit für
eigene Pausen gilt hier nicht).

## AirPlay: Pause oder Sitzung trennen?

shairport-sync 5.6.3 bietet auf D-Bus neben der Pause (MPRIS) auch
`DropSession`. Laut seiner Doku bricht das die Verbindung sofort ab, was am
Sender als Fehler erscheinen kann. Die Pause wirkt vom iPhone
([R3](r3-airplay.md)), die App zeigt danach „pausiert“. **Entscheidung:**
Pause. Ignoriert ein Sender sie, bleibt sein Stream im Parkplatz und es ist
trotzdem still.

## Offen

- Qobuz, Spotify und AirPlay aus den Apps: Stopp in der Oberfläche, App
  zeigt danach „pausiert“, Play in der App spielt wieder.
- Auf t1000 nach Absprache.
