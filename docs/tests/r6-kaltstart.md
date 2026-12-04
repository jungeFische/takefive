# R6: Kaltstart und DAC an und aus

Testblock S2.2 auf t1000 am 4.12.2026, Test-Karte mit Raspberry Pi OS Lite
Trixie, eingerichtet mit `scripts/test/provision.sh`.

## Urteil

**Bestanden.** Start ohne Eingriff, mit und ohne DAC. Der DAC kann jederzeit
kommen und gehen.

| Prüfung | Ergebnis |
| --- | --- |
| Dreimal `reboot` mit eingeschaltetem Verstärker | jedes Mal nach etwa 24 s (2,3 s Kernel, 21–22 s Userspace) alle Dienste aktiv, Parkplatz Standard-Sink, DAC da, Regler 127, keine Fehler im Journal. Uhrzeit einmal erst kurz nach der Prüfung synchron. Beim dritten Mal war SSH erst nach gut einer Minute erreichbar (WLAN, siehe R7) |
| Qobuz, Spotify, AirPlay finden das Gerät nach den Neustarts | ja, in allen drei Apps |
| Start mit Verstärker in Standby (Fernbedienung) | keine Soundkarte, alle Dienste aktiv, einziger Sink ist der Parkplatz, Kern meldet `"dac": null`. Kein Dummy-Sink |
| Danach Verstärker per Fernbedienung an | DAC sofort da, Pro-Audio-Profil, Regler 127, Kern: „DAC is back“ |
| Verstärker während AirPlay aus und wieder an (Fernbedienung) | Musik kommt von selbst wieder: Kern routet AirPlay 20 ms nach dem Wiederkommen des DAC |
| Verstärker am Kippschalter aus und an | danach Standby, DAC abgemeldet. Erster Anmeldeversuch scheitert (`device descriptor read/64, error -32`, wie unter Volumio), nach dem Einschalten per Fernbedienung DAC da, Regler 127 |
| Knacken, wenn PipeWire den DAC nach etwa 5 s Leerlauf schließt | nein, gezielt geprüft. `session.suspend-timeout-seconds` bleibt unverändert |
| Logs früherer Starts | `journalctl --list-boots` zeigt alle Starts |

Der Regler kommt bei jedem Anmelden des DAC aus dem gespeicherten Zustand
(`alsactl restore`), siehe [R1](r1-dac.md).

## Nicht geprüft

- Start ohne Netz. Die Uhrzeit braucht dann länger; das Update von Soloist
  wiederholt sich von selbst (S5.2).
