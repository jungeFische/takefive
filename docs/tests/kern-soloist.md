# Abnahme Soloist-Modul (S5.1)

In der Test-VM ([vm.md](vm.md)) am 4.12.2026, Soloist 2.0.0.1, wie
[S4.7](kern-pibuz.md) auf der mit `scripts/test/provision.sh` eingerichteten
VM.

## Urteil

**Bestanden.** Der Kern pausiert Spotify über die WebSocket-API von Soloist und
wechselt in beide Richtungen ohne Mischung.

| Prüfung | Ergebnis |
| --- | --- |
| Spotify spielt, Qobuz-Titel 24 Bit/96 kHz startet aus der App | Kern parkt Spotify, setzt 96 kHz, routet Qobuz. Pause an Soloist bestätigt nach 48 ms (`command_result`). Am DAC-Ersatz wirksam 24 Bit, alle Lautstärken 1,0 |
| Qobuz spielt, Spotify startet (`soloist ctl play`) | Kern pausiert pibuz, parkt Qobuz, setzt 44,1 kHz, routet Spotify |
| Soloist-Lautstärke auf 30 % (`soloist ctl volume 30`) | Stream und Sink bleiben auf 1,0, keine Warnung des Kerns. Ohne Sperre läge der Stream bei etwa 0,03 (R4) |
| Spotify auf dem iPhone, Qobuz spielt auf takefive-dev | Soloist schließt seinen Stream, der Kern tut nichts, Qobuz spielt weiter |

## Ablauf der Pause

Der Kern öffnet für jede Pause eine neue Verbindung zu `ws://127.0.0.1:9876`
und schickt `{"type":"command","command":"pause"}`. Soloist antwortet zuerst
mit `auth_state` und `playback_state`, dann mit `command_result`. Der Kern
überspringt alles bis `command_result` oder `error`, mit einer Zeitgrenze von
3 s.

## Beobachtung: Die API meldet das Konto, nicht das Gerät

Spielt Spotify auf dem iPhone, meldet `soloist ctl now` „playing“, obwohl
takefive-dev still ist. Der Zustand in der WebSocket-API beschreibt die
Wiedergabe des Kontos. Das bestätigt die Entscheidung, die Wiedergabe am
PipeWire-Stream zu erkennen (README, „Wer spielt, zeigt PipeWire“).
