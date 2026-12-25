<img src="docs/logo.svg" width="96" alt="takefive logo: five equal bars in a ring">

# takefive

A lean, bit-perfect music streamer for the Raspberry Pi: Raspberry Pi OS
Lite, PipeWire and a small core service in Rust.

takefive turns a Raspberry Pi with a USB DAC into a network player for Qobuz
Connect, Spotify Connect, AirPlay and internet radio. One source plays at a
time, and its samples reach the DAC unchanged: no resampling, no software
volume, no mixing. The DAC stays at 0 dB; the volume is set on the amplifier.

**Status:** work in progress, not released. In daily use on a Raspberry Pi 4
with a USB DAC and the official 7" touch display. Ready-made SD card images
are planned.

## Goals

In this order; when they conflict, the first one wins:

1. **Bit-perfect audio.** From the source to the DAC nothing changes the
   samples. Where a source brings its own limits, they stay the source's:
   AirPlay adjusts to the sender's clock, Spotify normalises loudness,
   internet radio is lossy.
2. **A simple architecture comes before features.** Few moving parts, few
   services, little own code. When in doubt, a feature is left out.

## What you get

- Play from the official Qobuz and Spotify apps, from any AirPlay sender,
  or pick an internet radio station on the web page.
- A web page for phones and computers: what is playing, with cover, radio
  stations, switching off. The optional touch display shows the same page
  and goes dark when nothing plays.
- No volume control, no music library, no multiroom: see
  [what takefive does not do](docs/guide/requirements.md#what-takefive-does-not-do).

## Getting started

You need a Raspberry Pi 4, a USB DAC, an amplifier and a Mac (Apple silicon)
or Linux computer with Docker. The [user guide](docs/guide/README.md) walks
through writing the SD card, building and installing, the sources and
everyday use.

## How it works

- **Sources:** [pibuz](https://github.com/PhilipVinc/pibuz) (Qobuz Connect),
  Spotify's Soloist (Spotify Connect),
  [shairport-sync](https://github.com/mikebrady/shairport-sync)
  (AirPlay) and mpv (internet radio). All of them play into PipeWire.
- **Core** (`src/`): new streams start in a silent sink. The core sees in
  PipeWire which source plays, moves only that stream to the DAC at the
  stream's own sample rate and pauses the others. It serves the web page.
- **Device setup:** `scripts/build.sh` builds the core and the third-party
  programs from pinned sources in an arm64 container,
  `scripts/deploy.sh <host>` copies them to the Pi, where `setup/install.sh`
  sets up the system: PipeWire without resampling, dither or software
  volume, the services, SSH with keys only.

Test reports, in German, are in [`docs/tests/`](docs/tests/), for example
the bit-perfect check of the audio chain.

## Privacy

No telemetry, no account of its own. The player connects only to what the
sources need (Qobuz, Spotify, the radio stations), to Spotify for Soloist
updates, and to Debian and Raspberry Pi for system updates. With the
optional HTTPS, it also talks to Let's Encrypt and Cloudflare about every 60
days. Browsers connect only to the player. Details: [Privacy](docs/guide/privacy.md).

## Notes

- takefive is not affiliated with Qobuz, Spotify, Apple or Raspberry Pi.
  All trademarks belong to their owners.
- pibuz is an unofficial Qobuz Connect client. takefive hands out no builds
  of it, neither as a download nor in an image.
- Soloist is not part of this repository. The device downloads it from
  Spotify; using it needs your own API key and acceptance of the Spotify
  Developer Terms.

## Issues and security

Bug reports and ideas are welcome as issues; for now takefive takes no pull
requests ([CONTRIBUTING.md](CONTRIBUTING.md)). Please report
vulnerabilities privately, as described in [SECURITY.md](SECURITY.md).

## License

Copyright (C) 2026 Theo Thomas Weiss

takefive is free software: you can redistribute it and/or modify it under
the terms of the GNU General Public License as published by the Free
Software Foundation, either version 3 of the License, or (at your option)
any later version. It is distributed in the hope that it will be useful,
but WITHOUT ANY WARRANTY; without even the implied warranty of
MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See [LICENSE](LICENSE)
for details.

The third-party programs keep their own licenses.
