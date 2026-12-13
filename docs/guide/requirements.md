# What you need

## Hardware

- **Raspberry Pi 4** with its official power supply. Other models are
  untested.
- **microSD card**, 16 GB or more.
- **A USB DAC**, class compliant (no driver needed under Linux). takefive
  sends the samples to it unchanged and keeps its volume control at 0 dB.
- **An amplifier or active speakers with their own volume control.**
  takefive does not change the volume (see below).
- **Network:** Ethernet, or Wi-Fi. With Wi-Fi, 5 GHz works best.
- **Optional:** the official Raspberry Pi 7" touch display (DSI). takefive
  shows its web page on it. Connect it only while the Pi is switched off and
  unplugged.

## Your computer

The programs are built on your computer and copied to the Pi:

- **macOS on Apple silicon** (tested) **or Linux.** The build runs in an
  arm64 container. On Apple silicon it runs natively; on an x86 machine
  Docker needs arm64 emulation (QEMU, `binfmt`), which is much slower.
- **Docker** (Docker Desktop on a Mac), **git** and **ssh**.
- **An SSH key**, for example `~/.ssh/id_ed25519`. takefive switches off
  password login on the Pi.
- **[Raspberry Pi Imager](https://www.raspberrypi.com/software/)** to write
  the SD card.

## Accounts

- **Qobuz:** a subscription. No login on the device; any Qobuz account in
  your home can play to it.
- **Spotify:** Premium, and your own Soloist API key from Spotify (see
  [Sources](sources.md#spotify)).
- **AirPlay and internet radio:** none.

## What takefive does not do

takefive does one thing: play one source at a time, unchanged, to your DAC.
It deliberately leaves out:

- **Volume control.** The volume sliders in the apps have no effect. Turn
  the volume on your amplifier.
- **A music library**, local files, playlists or a network share.
- **Multiroom**, Bluetooth, and services other than Qobuz, Spotify,
  AirPlay and internet radio. Tidal and Apple Music can play via AirPlay.
- **Mixing.** When a second source starts, the first one pauses.

Some limits come from the sources themselves:

- **Spotify** (Soloist) always normalises loudness to -14 LUFS, even when
  normalisation is off in the app. Lossless Spotify arrives as up to
  24 bit/44.1 kHz.
- **AirPlay** adjusts to the sender's clock by occasionally adding or
  dropping a single frame, and depending on the sender it may arrive as AAC.
  For Qobuz, use Qobuz Connect instead.
