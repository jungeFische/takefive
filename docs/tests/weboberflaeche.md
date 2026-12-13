# Abnahme Weboberfläche (S7.3, S7.4)

Auf t1000 am 13.12.2026, Kern nach `deploy.sh`. Bildschirmfotos mit
[`tools/ui/shot.py`](../../tools/ui/shot.py), Bedienung durch den Nutzer
auf dem iPhone.

## Ergebnis

| Prüfung | Ergebnis |
| --- | --- |
| Anzeige auf dem Handy | Spotify-Titel mit Cover, Interpret, Album („sieht ok aus“) |
| Senderwahl | „Bayern 2“ angetippt: Spotify pausiert, Bayern 2 spielt, Kachel markiert |
| Webradio stoppen | Kern parkt, Anzeige leer |
| Rückfrage | „Abbrechen“ tut nichts |
| Neustart aus der Oberfläche | Pi startet neu (19:24), alle Dienste wieder da |
| 800×480 und 390×844 | Cover, Titel und Kacheln ohne Scrollen (Bildschirmfotos) |
| `http://t1000.example.org/` | zuerst 403, nach `[http] hosts` 200 |
| Zwei Geräte gleichzeitig (Handy und Mac) | klappt, beide folgen dem Zustand über SSE |
| Ausschalten | nicht ausgelöst (Entscheidung des Nutzers): Danach müsste der Strom ab- und angesteckt werden. Gleicher Weg wie der Neustart (logind, polkit), logind meldet für `takefive` `CanPowerOff` „yes“ |

## Name im eigenen DNS

Der Kern ließ nur IP-Adressen, `localhost`, den Hostnamen und `.local`-Namen
als `Host` zu. `t1000.example.org` aus dem DNS des Heimnetzes bekam 403.
Jeden Namen mit `t1000.` am Anfang zuzulassen wäre unsicher: Eine fremde
Seite könnte über `t1000.irgendwas.example` per DNS-Rebinding das Gerät
steuern. Stattdessen nennt die Konfiguration des Geräts weitere Namen
(`[http] hosts`). Auf t1000: `["t1000.example.org"]`. Danach 200, ein
fremder Name wie `t1000.evil.example` weiter 403.

## Beim Bauen gefunden

- Das Cover lag unter der Kachel, und ein Cover, das nicht lädt, ließ eine
  leere Fläche. Jetzt liegt die Kachel immer darunter.
- Ein einfaches `chrome --headless --screenshot` fotografiert beim
  Load-Ereignis, bevor die Seite das Cover anfordert, und rendert mindestens
  500 px breit. Daher `tools/ui/shot.py` über das DevTools-Protokoll.

## Urteil

**Bestanden.** Die Weboberfläche ist im Alltag nutzbar.
