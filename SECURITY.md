# Security

## Reporting a vulnerability

Please report security issues privately through GitHub: on the repository's
**Security** tab, choose **Report a vulnerability**. Do not open a public
issue for them. Only the current `main` branch is supported.

## Security model

takefive trusts the home network it runs in. In short:

- **Web UI without login.** Anyone in the home network can control playback
  and switch the device off or restart it, just as anyone can with the
  streaming apps.
- **Requests are checked.** The core accepts a request only if its `Host` is
  an IP address, `localhost`, the device's host name, a `.local` name or a
  name listed in the configuration (`[http] hosts`), and if its `Origin` is
  missing or matches that `Host`. This protects against other web pages in a
  browser on the network (CSRF, DNS rebinding). Changes need `POST`. The UI
  sends a Content Security Policy that only allows the device itself.
- **Optional HTTPS.** With a certificate for a name under `[http] hosts`
  (`tls_cert`, `tls_key`), the core also answers over HTTPS and redirects
  requests over HTTP for that name. `localhost`, `.local` names and IP
  addresses stay with HTTP: no public certificate can cover them.
- **Local services stay local.** The control interfaces of pibuz and
  Soloist listen on the loopback interface only; mpv's socket is readable
  only by its user.
- **SSH with keys only.** `setup/install.sh` switches off password login and
  refuses to do so if the admin user has no key. Root cannot log in.
- **Secrets stay on the device.** The Soloist API key and the Qobuz login
  are stored with mode 600 and are not part of this repository.
- **Soloist** is downloaded over HTTPS from Spotify's servers. There is no
  published checksum; the update script checks that the file is an ELF
  program.

Ports reachable in the network: 22 (SSH), 80 (web UI), 7000 (AirPlay),
319 and 320/udp (PTP for AirPlay), 8183 (pairing with the Qobuz app), a
random port of Soloist (Spotify Connect) and 5353/udp (mDNS).
