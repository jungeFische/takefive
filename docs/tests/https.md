# HTTPS (Phase 13)

## In der VM mit selbst signiertem Zertifikat

Am 14.12.2026 in der Entwicklungs-VM (`takefive-dev`, Debian Trixie arm64),
Kern auf dem Stand von S13.2, mit einem selbst signierten Zertifikat
(`openssl req -x509`, P-256) für `takefive-dev.example.org`. Das echte
Zertifikat von Let's Encrypt und sein Erneuern folgen in S13.3, die Abnahme
auf dem Pi in S13.4.

**Ergebnis: bestanden.**

### Einrichtung

In `/etc/takefive/takefive.toml`:

```toml
[http]
listen = "[::]:80"
hosts = ["takefive-dev.example.org"]
tls_cert = "/etc/takefive/tls/cert.pem"
tls_key = "/etc/takefive/tls/key.pem"
```

Zertifikat 644, Schlüssel 640, beide Gruppe `takefive`, Verzeichnis 750.
Beim Start meldet der Kern:

```
https: certificate for takefive-dev.example.org, valid for 29 more days
local interface on [::]:80
local interface over HTTPS on [::]:443
```

### Prüfungen

Mit `curl` auf der VM, der Name per `--resolve` auf `127.0.0.1`.

| Prüfung | Ergebnis |
| --- | --- |
| `https://takefive-dev.example.org/` | 200, Zertifikat geprüft, TLS 1.3 |
| `url` in `/api/state` | `https://takefive-dev.example.org/` (QR-Code im Kiosk) |
| `http://takefive-dev.example.org/api/state?x=1` | 308 nach `https://takefive-dev.example.org/api/state?x=1` |
| `http://` mit Host `takefive-dev.local`, `localhost`, `127.0.0.1` | 200, keine Umleitung |
| `POST /api/wake` über HTTPS mit `Origin: https://…` | 204 |
| dasselbe mit `Origin: http://…` | 403 |
| HTTPS mit fremdem Host (`evil.example`) | 403 |
| neues Zertifikat (90 Tage) per Umbenennen, wie lego es schreibt | nach der nächsten Prüfung ausgeliefert, ohne Neustart (gleiche PID), Meldung „valid for 89 more days“ |
| halb geschriebene Zertifikatsdatei | abgelehnt, das bisherige bleibt im Einsatz: „cannot read …/cert.pem: incomplete, the END line is missing; keeping the certificate in use“ |

Der erste Versuch, den Austausch zu prüfen, war falsch aufgebaut: Das
Skript schrieb die kaputte Datei, bevor die minütliche Prüfung das neue
gültige Zertifikat gesehen hatte. Der Kern hat korrekt nur die kaputte
Datei gesehen und abgelehnt. Wiederholt mit Warten bis zur Prüfung.

### Größe

Release-Build für arm64 im Container: 1 840 088 Byte vorher, 2 757 608 Byte
mit rustls, tokio-rustls und ring (+0,9 MB). Laufzeit-Pakete unverändert
(`libc6`, `libgcc-s1`).

### Tests

Unit-Tests (`cargo test`): Laden, Namen im Zertifikat, fremder Schlüssel,
halbe Datei, Austausch, abgelaufenes Zertifikat, Warnung vor dem Ablauf
einmal täglich, Lesen des Ablaufdatums (UTCTime und GeneralizedTime), ein
echter TLS-Handshake gegen ein Testzertifikat, Umleitung nur für Namen mit
Zertifikat, `Origin` je Schema.

## Auf t1000 mit einem Zertifikat von Let's Encrypt

Vorgezogen aus S13.4 am 15.12.2026, bevor S13.2 eingecheckt wurde. Der
Name im DNS des Heimnetzes steht hier als `t1000.example.org`.

- **Zertifikat:** von Hand mit certbot 4.0.0 aus Debian und
  `python3-certbot-dns-cloudflare` (DNS-Validierung, Token nur für die
  Zone). Erst `--dry-run` gegen die Testumgebung, dann echt: Aussteller
  Let's Encrypt YE2, nur `DNS:t1000.example.org`, 90 Tage. Kopie für den
  Kern in `/etc/takefive/tls/`.
- **lego** aus Debian (4.9.1) schied aus: Debian baut es ohne den
  Cloudflare-Provider („unrecognized DNS provider: cloudflare“), obwohl
  `lego dnshelp` ihn aufführt.
- **Kern:** neu verteilt, `tls_cert` und `tls_key` in der Konfiguration.
  Er meldet „certificate for t1000.example.org, valid for 89 more days“
  und lauscht auf 443.

| Prüfung (vom Mac) | Ergebnis |
| --- | --- |
| `https://t1000.example.org/` | 200, Zertifikat von macOS geprüft, TLS 1.3 |
| `http://t1000.example.org/` | 308 nach `https://t1000.example.org/` |
| `http://t1000.local/` | 200, keine Umleitung |
| `url` im Zustand (QR-Code im Kiosk) | `https://t1000.example.org/` |
| Wiedergabe (Qobuz, 176,4 kHz) während des Neustarts | lief weiter, danach wieder auf dem DAC |

## Erneuern auf t1000 (S13.3)

Am 15.12.2026 nach dem Verteilen von S13.3 (`install.sh` legt den Hook
`/etc/letsencrypt/renewal-hooks/deploy/takefive` an; Token, Pakete und
Zertifikat waren schon da):

| Schritt | Ergebnis |
| --- | --- |
| `certbot renew --dry-run` (Testumgebung) | erfolgreich |
| `certbot renew --force-renewal` (echt) | neues Zertifikat, Hook: „certificate … copied to /etc/takefive/tls“ |
| Kern | liefert das neue Zertifikat binnen einer Minute aus, gleiche PID, „valid for 89 more days“ |
| `certbot renew` ohne Fälligkeit (wie `certbot.timer` zweimal täglich) | keine einzige Verbindung nach außen („not yet due“) |

`certbot renew` ohne Terminal wartet vorher zufällig bis zu acht Minuten;
`certbot.timer` schaltet das mit `--no-random-sleep-on-renew` ab und
verteilt selbst.

In der VM (ohne Token, `CLOUDFLARE_ENV_FILE=/dev/null`) ließ `install.sh`
certbot unberührt; der Hook, mit einem nachgestellten Verzeichnis von
certbot aufgerufen, legte das Paar mit den richtigen Rechten ab (750, 640,
Gruppe `takefive`), und der Kern nahm es ohne Neustart.

## Abnahme auf t1000 (S13.4)

Am 15.12.2026, während Qobuz spielte (pibuz, 44,1 kHz).

**Ergebnis: bestanden.**

| Prüfung | Ergebnis |
| --- | --- |
| Handy (WLAN zu Hause) öffnet `https://t1000.example.org/` | ohne Warnung, die Anzeige folgt Titelwechseln (Server-Sent Events über HTTPS) |
| Mac: `/api/events` über HTTPS | erste Zustandsmeldung sofort |
| Kiosk | zeigt weiter `http://localhost/` (cog) |
| QR-Code | `https://t1000.example.org/` (`url` im Zustand), `/api/qr.svg` über HTTPS 200 |
| `certbot renew --force-renewal` während der Wiedergabe | neues Zertifikat binnen einer Minute ausgeliefert, Kern nicht neu gestartet; Route unverändert, keine Meldungen von PipeWire, WirePlumber oder pibuz; beim Hören kein Stocken |

### Mitschnitt der Verbindungen

Mit `tcpdump` (vorübergehend installiert, danach entfernt) während
`certbot renew --dry-run`: DNS, neue TCP-Verbindungen (IPv4 und IPv6) und
UDP auf 443.

| Was | Ziel |
| --- | --- |
| DNS-Anfragen (über den Router) | `acme-staging-v02.api.letsencrypt.org`, `api.cloudflare.com` (je A und AAAA) |
| neue Verbindungen | 172.65.46.172:443 (Let's Encrypt, Testumgebung), 104.19.192.175:443 und 104.19.192.177:443 (API von Cloudflare) |
| QUIC | keine |

Beim echten Erneuern dieselbe Abfolge mit `acme-v02.api.letsencrypt.org`
(172.65.32.248, mit `ss` während `--force-renewal` gesehen). Ein
`certbot renew` ohne fälliges Zertifikat, wie `certbot.timer` es zweimal
täglich startet, verbindet sich gar nicht.

Ein erster Versuch nur mit `ss` (alle 0,1 s) sah die Aufrufe an Cloudflare
nicht: Sie sind kürzer. certbot selbst protokolliert nur die Verbindungen
zu Let's Encrypt.

Für die Tests sind diese Woche vier Zertifikate für den Namen entstanden;
Let's Encrypt erlaubt fünf gleiche pro Woche.
