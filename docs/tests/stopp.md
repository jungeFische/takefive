# Stopp für jede Quelle (S7.5)

In der Test-VM ([vm.md](vm.md)) und auf t1000 am 14.12.2026, Kern mit
`POST /api/stop`.
Neu: ein Knopf „Stopp“ in Weboberfläche und Kiosk für jede Quelle, nicht
mehr nur für Webradio. Der Kern pausiert die aktive Quelle über ihre eigene
Schnittstelle und parkt ihren Stream; keine Quelle ist danach aktiv.

## Ergebnis

**Bestanden** für alle vier Quellen: Webradio in der VM, Qobuz, Spotify
Connect und AirPlay auf t1000. Nach dem Stopp zeigt jede App „pausiert“,
Play in der App spielt wieder. Auf t1000 fiel dabei ein Echo auf (behoben,
siehe unten) und ein Hin und Her zwischen AirPlay und Spotify vom selben
iPhone (offen).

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

## t1000

Verteilt während Qobuz spielte; der Neustart des Kerns unterbrach nichts.

| Quelle | Ablauf (Journal) | App |
| --- | --- | --- |
| Qobuz | „stop requested“, „paused Pibuz“, alles geparkt; Play in der App routet pibuz wieder (48 kHz) | „pausiert“, Play spielt wieder |
| Spotify Connect | „paused Soloist“, alles geparkt, **60 ms später Soloist wieder zum DAC** (siehe Echo) | „pausiert“, Play spielt wieder |
| AirPlay | „paused Airplay“, alles geparkt, Zustand leer | iPhone „pausiert“, Play spielt wieder |

**Echo beim Parken (behoben):** Nach dem Stopp meldete der Stream von
Soloist 60 ms nach dem Parken noch einmal „spielt“, bevor die Pause wirkte.
Der Kern nahm das als neuen Start und leitete Soloist wieder zum DAC; hörbar
war es nicht, weil die Pause gleich danach griff. AirPlay zeigte dasselbe
nach 54 ms. Der Stopp galt zuerst nicht als eigene Pause des Kerns, damit
ein schnelles Play in der App nicht wieder pausiert wird. Jetzt gilt die
Sperrzeit von 1 s auch nach dem Stopp: Das Echo wird erneut pausiert. Mit
dem korrigierten Kern auf t1000: „paused Airplay“ ein zweites Mal 54 ms
nach dem Parken, kein Routing; Play 18 s später normal.

## Offen: AirPlay und Spotify vom selben iPhone

Nach dem AirPlay-Test auf Spotify Connect gewechselt (vermutlich mit noch
bestehender AirPlay-Verbindung des iPhones). Die Quellen schoben sich
gegenseitig vom DAC, Play und Stopp mussten zwei- bis dreimal gedrückt
werden:

```
01:12:19  Soloist startet → Kern pausiert AirPlay, leitet Soloist
01:12:34  AirPlay startet → Kern pausiert Soloist, leitet AirPlay
01:12:37  Soloist startet → Kern pausiert AirPlay …
01:12:59  stop requested → Soloist pausiert, alles geparkt
01:12:59  0,2 s später startet AirPlay und übernimmt
01:13:04  stop requested → AirPlay pausiert
```

Vermutung: Die MPRIS-Pause an AirPlay geht ans iPhone, das damit die App
pausiert, die dort gerade spielt (Spotify); Spotify Connect pausiert dann
Soloist. Betrifft den Quellenwechsel seit Phase 5, nicht nur den Stopp.
Task T7.5.6.
