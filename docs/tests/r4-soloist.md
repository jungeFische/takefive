# R4: Soloist und seine Lautstärke

S1.3, in der Test-VM ([vm.md](vm.md)) am 3.12.2026, mit Soloist 2.0.0.1
(Build vom 3.12.2026, arm64). Auf dem Pi (S2.2, 4.12.2026): Soloist läuft
(Build vom 4.12.2026, vom Update-Skript geladen), und mit `soloist ctl volume
50` bleiben Stream und Sink auf 1,0. Die Sperre wirkt auch dort.

## Urteil

| Frage | Ergebnis |
| --- | --- |
| Läuft der arm64-Build direkt unter Trixie? | Ja, ohne eigene Trixie-Umgebung. Er lädt PipeWire oder PulseAudio erst zur Laufzeit |
| Native PipeWire oder Pulse-Schicht? | Soloist nutzt von selbst das **native PipeWire-Backend**. Stream `spotify`, F32, 44,1 kHz |
| Was bewirkt die App-Lautstärke? | Software-Lautstärke am PipeWire-Stream, kubisch: 50 % in der App = 0,125 am Stream. Dazu ein `volume_changed`-Ereignis |
| Lässt sich das sperren? | **Ja:** `channelmix.lock-volumes = true` per Client-Regel. Bei 50 % in der App bleibt der Stream auf 1,0 |
| `pause` oder `deactivate` zum Abgeben? | **`pause`.** Bei `deactivate` springt die App aufs Handy und zeigt einen hängenden Titel ohne Fortschritt. Bei `pause` bleibt das Gerät gewählt |
| Bit-genau? | **Nein:** Soloist normalisiert die Lautheit immer auf −14 LUFS, auch wenn „Lautstärke normalisieren“ in der App aus ist. Sonst unverändert. Wird als Eigenschaft der Quelle hingenommen (Entscheidung 3.12.2026) |

## Sperre der Lautstärke

[`setup/etc/pipewire/client.conf.d/10-takefive.conf`](../../setup/etc/pipewire/client.conf.d/10-takefive.conf)
setzt für den Stream von Soloist `channelmix.lock-volumes = true`. Die Regel muss
auf Eigenschaften des Streams passen (`node.name = "spotify"`,
`application.name = "Spotify"`). Mit `application.process.binary` greift sie
nicht, das ist nur eine Eigenschaft des Clients.

| Soloist-Lautstärke | ohne Sperre: Stream | ohne Sperre: Pegel | mit Sperre: Stream | mit Sperre: Pegel |
| --- | --- | --- | --- | --- |
| 100 | 1,0 | 0,89 FS | 1,0 | 0,79 FS |
| 50 | 0,125 | 0,11 FS | 1,0 | 0,88 FS |
| 20 | 0,008 | 0,002 FS | | |

Die Pegel schwanken mit der Musik. Entscheidend ist der Wert am Stream.

## Normalisierung

- Spotify liefert bei „Verlustfrei“ wirklich **FLAC 24 Bit/44,1 kHz**
  (`codec: flac` im ausführlichen Log). Soloist dekodiert in 32-Bit-Float.
- Am DAC-Ersatz liegen die Samples auf einem Raster: Alle Werte sind ganzzahlige
  Vielfache eines festen Faktors, gemessen in 24-Bit-Schritten. Der Faktor ist
  die Verstärkung:

  | Titel | Lautheit laut Log | Faktor im Mitschnitt | entspricht |
  | --- | --- | --- | --- |
  | Chilly Gonzales, „Oregano – Live“ | −12,93 LUFS | 0,8838 | −1,07 dB |
  | Peter Gabriel, „Been Undone“ | −7,03 LUFS | 0,4484 | −6,97 dB |

  Beides passt genau zu einer Normalisierung auf −14 LUFS.
- So geprüft: Die kleinsten Beträge im Mitschnitt, in 24-Bit-Schritten, sind
  zum Beispiel 2,242, 3,141, 5,832, 10,76 und 11,21. Das ist 5, 7, 13, 24 und
  25 × 0,4484.
- Ohne Wirkung blieben:
  - „Lautstärke normalisieren“ in der App aus, auch nach erneutem Übertragen
    aufs Gerät und An- und Ausschalten während der Wiedergabe
  - `audio.normalize_v2=false` in `settings/prefs`. Soloist überschreibt die
    Datei beim Start.
- Die Doku von Soloist nennt keinen Schalter dafür (Kommandozeile, WebSocket,
  Einstellungen). Im Programm stehen Namen wie `supports_remote_normalization`
  und `audio.normalization_migrated_to_ps`. Die Normalisierung wird also
  irgendwo gesteuert, aber nicht von außen erreichbar.
- Leise Titel werden nicht angehoben, nur laute abgesenkt (bisher gesehen:
  −1 bis −7 dB). Gegen Übersteuern schützt die Normalisierung also nicht, sie
  senkt nur.

## Weitere Beobachtungen

- **API-Schlüssel:** `soloist setup-api-key` liest ihn von stdin und speichert
  ihn in `credentials/api_key`. So steht er nicht auf der Kommandozeile und
  nicht in der Prozessliste (beim Volumio-Plugin: `-k`). Soloist legt die
  Datei mit der umask des Benutzers an, bei `takefive` also 664. Deshalb
  `UMask=0077` im Dienst und `umask 077` beim Speichern.
- **`--initial-volume`** ist ohne Angabe 40. Mit Sperre spielt das keine Rolle
  mehr. `-i 100` bleibt trotzdem gesetzt, damit die App 100 % zeigt.
- **Pause:** Der Stream bleibt bestehen, aber im Zustand „idle“. Er hält die
  Rate nicht fest. Nach etwa 5 s schließt PipeWire den DAC-Ersatz.
- **Neustart von Soloist:** Die Sitzung bleibt erhalten. `soloist ctl activate`
  und `play` setzen die Wiedergabe ohne die App fort.
- **Build läuft ab:** „client expires in 89 days“ beim Start.
- **`soloist ctl`** spricht die WebSocket-API und ist zum Testen bequem: `now`,
  `trace`, `volume`, `pause`, `activate`, `deactivate`.
