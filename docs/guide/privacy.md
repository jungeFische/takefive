# Privacy

takefive has no telemetry and needs no account of its own. These are the
connections the player makes:

| Component | Connects to |
| --- | --- |
| pibuz (Qobuz) | Qobuz, for streaming. takefive pins pibuz 2.8.1, because later versions report every played track to Qobuz. |
| Soloist (Spotify) | Spotify, for streaming and covers, and crash reports to Spotify. The Spotify Developer Terms do not allow blocking its telemetry. |
| Soloist updates | a request to `soloist-builds.spotifycdn.com` a few minutes after each start and once a day; a download when there is a new version (and on a new player) |
| takefive core | cover images from Qobuz (`static.qobuz.com`) and Spotify (`i.scdn.co`), only when a browser shows them. Browsers connect only to the player. |
| AirPlay | only within your network |
| Internet radio (mpv) | only the stations in your list; they see your IP address |
| Kiosk browser (cog) | only the local page |
| HTTPS (optional) | certbot: Let's Encrypt and Cloudflare's API, only when the certificate is fetched or renewed (about every 60 days). The player's name appears in the public Certificate Transparency logs. |
| System | package updates from Debian and Raspberry Pi, time via NTP, DNS via your router. NetworkManager's connectivity check is off. |

Building on your computer downloads from crates.io, the Rust project,
Docker Hub, Debian mirrors and GitHub (sources of pibuz, shairport-sync and
nqptp).
