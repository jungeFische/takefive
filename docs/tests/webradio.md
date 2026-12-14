# Abnahme Webradio (S7.1)

In der Test-VM ([vm.md](vm.md)) am 13.12.2026, mpv 0.40.0 aus Debian Trixie,
Kern nach `deploy.sh`. Sender: die drei Platzhalter aus
[`stations.toml`](../../setup/etc/takefive/stations.toml) (Deutschlandfunk,
Kultur, Nova, je MP3 128 kbit/s, 48 kHz).

## Urteil

**Bestanden.** Webradio ist die vierte Quelle. Der Kern behandelt sie wie die
anderen: Ob sie spielt, zeigt mpvs Stream in PipeWire.

| Prüfung | Ergebnis |
| --- | --- |
| `curl -X POST /api/webradio/play/1` | 204. Nach etwa 1 s routet der Kern mpv mit 48 kHz zum DAC. Im Zustand stehen Station, Name und ICY-Titel |
| Lautstärke | Stream 1,0 (`tf-check`), mpv mit `--volume=100 --volume-max=100` |
| Webradio spielt, Spotify startet | Kern stoppt mpv (`stop`), routet Spotify mit 44,1 kHz. `webradio` im Zustand leer |
| Spotify spielt, Sender startet | Kern pausiert Soloist, routet mpv mit 48 kHz. Am DAC hängt jeweils nur ein Stream (`pw-link`) |
| `POST /api/webradio/stop` | 204, Kern parkt alles, Zustand leer. Seit S7.5 ersetzt durch `POST /api/stop` für jede Quelle ([stopp.md](stopp.md)) |
| mpv neu gestartet | Der Kern verbindet sich nach spätestens 5 s neu, der nächste Sender startet normal |
| Fremder `Origin` bei `POST` | 403 (Test im Kern) |

## Auf dem Pi (13.12.2026)

t1000 nach `deploy.sh` (installiert mpv). Qobuz spielte mit 96 kHz,
Deutschlandfunk Kultur über `POST /api/webradio/play/1` gestartet.

| Prüfung | Ergebnis |
| --- | --- |
| Wechsel Qobuz → Webradio | Kern pausiert pibuz, routet mpv mit 48 kHz. `hw_params` des DAC `S32_LE`, 48000 Hz |
| Zustand | Name und ICY-Titel nach wenigen Sekunden |
| `tf-check` | grün, mpv-Stream 1,0, Regler des DAC 127 |
| Hören | sauber, ohne Aussetzer (Nutzer) |
| Speicher | mpv im Leerlauf etwa 50 MB, über 3 GB frei. Karte 20 % belegt (vorher 18 %) |

## mpv

- Im Leerlauf hat mpv keinen Stream in PipeWire, erst beim Abspielen.
- Der Stream läuft mit der Rate des Senders (`node.rate 1/48000`), Format
  F32. Der Kern setzt `clock.force-rate` darauf, es wird nichts umgerechnet.
- mpv legt den Socket mit Rechten 600 an.
- Erkannt wird mpv wie die anderen Quellen am Programm des Clients
  (`application.process.binary = mpv`).
- Der Titel kommt als `icy-title` in der Eigenschaft `metadata`, die URL in
  `path`. Beides beobachtet der Kern über eine offene Verbindung.

## Paketgröße

mpv bringt unter Trixie 88 Pakete mit, zusammen 281 MB (darunter LLVM,
Mesa, X11, Vulkan, die für Ton nicht gebraucht werden). Verglichen wurden
mpg123 (12 Pakete, 6 MB, nur MP3) und GStreamer (34 Pakete, 65 MB, mit AAC
101 MB mehr, ohne Steuerkanal). **Entscheidung (13.12.2026): mpv**, wegen
aller Formate, des Wiederverbindens und der einfachen Steuerung.

## Datenschutz

Die Deutschlandfunk-Adressen leiten auf das Verteilnetz der ARD
(`*.rndfnk.com`) weiter, mit Sitzungs-ID und Token in der URL. Jeder Sender
sieht IP-Adresse und User-Agent von mpv.
