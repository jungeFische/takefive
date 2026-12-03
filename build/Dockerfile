# Build environment for takefive and the programs it builds from source:
# Debian trixie on arm64, the base of Raspberry Pi OS Lite (64-bit). On an
# Apple silicon Mac the container runs natively, so nothing is cross-compiled.
FROM rust:1-trixie

RUN apt-get update \
 && apt-get install -y --no-install-recommends \
      autoconf automake libtool pkg-config xxd git \
      libpopt-dev libconfig-dev libavahi-client-dev libssl-dev \
      libplist-dev libplist-utils libsodium-dev uuid-dev libgcrypt20-dev \
      libavutil-dev libavcodec-dev libavformat-dev libswresample-dev \
      libpipewire-0.3-dev libglib2.0-dev \
      libasound2-dev cmake clang \
 && rm -rf /var/lib/apt/lists/* \
 && git config --system --add safe.directory '*'
