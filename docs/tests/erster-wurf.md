# Abnahme erster Wurf auf dem Pi (S5.4)

Auf t1000 am 4.12.2026, zusammen mit dem Testblock S2.2. Test-Karte mit
Raspberry Pi OS Lite Trixie, **vorläufig mit `scripts/test/provision.sh`**
eingerichtet. Mit `install.sh` (Phase 3) wird die Abnahme wiederholt.

## Urteil

**Vorläufig bestanden.** takefive kann t1000 ohne Anzeige ersetzen. Seit dem
Abend des 4.12.2026 läuft t1000 mit der Test-Karte im Alltag (R7 über Nacht).

| Kriterium aus dem Plan | Ergebnis |
| --- | --- |
| Alle drei Quellen laufen | Qobuz (bis 24/192), Spotify, AirPlay aus Apple Music |
| Wechsel ohne Mischung, `hw_params` mit der Rate der Quelle | Qobuz → Spotify → AirPlay → Qobuz → AirPlay (Play in Apple Music): jedes Mal pausiert der Kern die vorige Quelle, die App zeigt die Pause. DAC jeweils mit 192 / 44,1 / 48 kHz |
| DAC nach Aus- und Einschalten des Verstärkers auf 0 dB | ja, per Fernbedienung und per Kippschalter ([R1](r1-dac.md), [R6](r6-kaltstart.md)). Der Wert kommt aus dem gespeicherten ALSA-Zustand, das muss das Grundsystem absichern (T3.1.5a) |
| Kaltstart dreimal ohne Eingriff | ja, etwa 24 s bis alle Dienste laufen ([R6](r6-kaltstart.md)) |
| Lautstärke | Regler in Spotify und Apple Music ändern nichts am Stream, alles auf 1,0 |
| Danach steckt die Volumio-Karte wieder in t1000 | offen, Entscheidung am 5.12.2026 |

Einzelheiten: [R2](r2-pibuz.md) (Raten, Last), [R3](r3-airplay.md) (AirPlay),
[R4](r4-soloist.md) (Soloist).

## Auffällig

- Kurze Lücke von etwa 0,7 s beim Wechsel zwischen Qobuz-Titeln
  verschiedener Rate (T2.3.3).
- Eine offene Volumio-Seite im Browser fragt die gleiche IP laufend an; der
  Kern lehnt das ab, schreibt aber jedes Mal eine Warnung (T4.6.3).
- sudo verlangt auf der frischen Karte ein Passwort (T3.1.5b), und
  SSH-Sitzungen starten eine zweite PipeWire-Instanz (T3.1.5c).
