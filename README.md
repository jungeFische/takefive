# takefive

A lean, bit-perfect music streamer for the Raspberry Pi: Raspberry Pi OS
Lite, PipeWire and a small core service in Rust.

takefive turns a Raspberry Pi with a DAC into a network player for Qobuz
Connect, Spotify Connect, AirPlay 2 and internet radio. One source plays at a
time, and its samples reach the DAC unchanged: no resampling, no software
volume, no mixing. The DAC stays at 0 dB; the volume is set on the amplifier.

**Status:** work in progress, not released. In daily use on one Raspberry
Pi 4 with a USB DAC and the official 7" touch display. A user guide and
ready-made images are planned.

## How it works

- **Sources:** [pibuz](https://github.com/PhilipVinc/pibuz) (Qobuz Connect,
  an unofficial client), Spotify's Soloist (Spotify Connect; not included,
  needs your own API key under the Spotify Developer Terms),
  [shairport-sync](https://github.com/mikebrady/shairport-sync) (AirPlay 2)
  and mpv (internet radio).
- **Core** (`src/`): sees in PipeWire which source plays, moves only that
  stream to the DAC at the stream's own sample rate and pauses the others.
  It serves a small web UI, which the touch display shows as a kiosk.
- **Device setup:** `scripts/build.sh` builds the core and the third-party
  programs from pinned sources, `scripts/deploy.sh <host>` brings them to the
  device, where `setup/install.sh` sets up the system.

Test reports, in German, are in [`docs/tests/`](docs/tests/), for example
the bit-perfect check of the audio chain.

## Notes

- takefive is not affiliated with Qobuz, Spotify, Apple or Raspberry Pi.
  All trademarks belong to their owners.
- pibuz is an unofficial Qobuz Connect client.
- Soloist is not part of this repository. The device downloads it from
  Spotify; using it needs your own API key and acceptance of the Spotify
  Developer Terms.

## Contributing and security

See [CONTRIBUTING.md](CONTRIBUTING.md). Please report vulnerabilities
privately, as described in [SECURITY.md](SECURITY.md).

## License

[MIT](LICENSE) for takefive itself. The third-party programs keep their own
licenses.
