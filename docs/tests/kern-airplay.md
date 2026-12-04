# Abnahme AirPlay-Modul (S5.3)

In der Test-VM ([vm.md](vm.md)) am 4.12.2026, shairport-sync 5.6.3, iPhone mit
Apple Music, wie [S4.7](kern-pibuz.md) auf der mit `scripts/test/provision.sh`
eingerichteten VM.

## Urteil

**Bestanden, mit einer Ausnahme von „Wer spielt, zeigt PipeWire“.** Bei
AirPlay fragt der Kern zusätzlich MPRIS. Ein Befund ist offen (T5.3.5).

| Prüfung | Ergebnis |
| --- | --- |
| Qobuz spielt, AirPlay startet | Kern pausiert pibuz, routet AirPlay mit 48 kHz |
| AirPlay spielt, Spotify startet | Kern pausiert AirPlay über MPRIS, Apple Music zeigt die Pause |
| Spotify spielt, in Apple Music Play gedrückt | Kern sieht MPRIS `Playing`, pausiert Spotify, routet AirPlay |
| AirPlay spielt, Qobuz startet | Kern pausiert AirPlay, Apple Music zeigt die Pause, Qobuz mit 44,1 kHz, wirksam 16 Bit |
| Regler in Apple Music leiser | Stream und Sink bleiben auf 1,0, Spitze unverändert 0,97 FS |

## Pause und Fortsetzen

Der Kern pausiert AirPlay mit `busctl --user call
org.mpris.MediaPlayer2.ShairportSync /org/mpris/MediaPlayer2
org.mpris.MediaPlayer2.Player Pause`. shairport-sync gibt das an das iPhone
weiter.

**Befund:** shairport-sync hält seinen PipeWire-Stream bei Pause offen
(`running`, mindestens 17 s gemessen), vermutlich mit Stille. Setzt man in
Apple Music fort, ändert sich am Stream nichts. Der Kern sah keinen Start und
ließ die andere Quelle am DAC, AirPlay spielte unhörbar im Parkplatz. Eine
Einstellung dagegen hat shairport-sync nicht.

**Lösung (Entscheidung 4.12.2026):** Bei AirPlay gilt als spielend: Stream
läuft **und** MPRIS meldet nicht `Paused`. Der Kern beobachtet dafür
`busctl --user monitor --json=short org.mpris.MediaPlayer2.ShairportSync` als
Dauerprozess, wie `pw-dump --monitor` ([`src/mpris.rs`](../../src/mpris.rs)).
Nur `Paused` sperrt. `Stopped` oder gar kein Status lassen PipeWire
entscheiden, damit AirPlay aus Apps ohne MPRIS-Status nicht verloren geht.
Verschwindet der Stream, fällt die Sperre weg. Beim Start liest der Kern den
aktuellen Status mit `busctl get-property`.

## Formate von Apple Music

- Meist kam Apple Music als „Buffered“ mit **AAC 48 kHz** an (shairport-sync
  gibt S32 aus, wirksam 32 Bit). Das ist verlustbehaftet.
- Zweimal wechselte der Stream nach einigen Sekunden auf **ALAC 44,1 kHz/16
  Bit**, also verlustfrei. Die Beispielkonfiguration von shairport-sync
  nennt dafür `lossless_mode` und „dynamic lossy-to-lossless transitions“.
- Beide Male blieb AirPlay nach dem Wechsel hängen: Stream inaktiv,
  Verbindungen in `init`, die Zeit in Apple Music stand, MPRIS „Stopped“.
  Auch von Hand geroutet lief nichts mehr. Der Kern hatte beim Wechsel neu
  geroutet (Format kurz weg, Rate 0, dann 44100). Ohne Wechsel lief AirPlay
  mit und ohne Kern stabil. Ursache offen (T5.3.5). shairport-sync läuft in
  der VM dafür mit `-v`.
