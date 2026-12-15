# Build environment for takefive and the programs it builds from source:
# Debian trixie on arm64, the base of Raspberry Pi OS Lite (64-bit). On an
# Apple silicon Mac and on GitHub's arm64 runner the container runs natively,
# so nothing is cross-compiled. The base is pinned by digest (S12.3): Rust
# 1.100.1, as of 4.12.2026. A new one deliberately, with the digest of the
# multi-platform index of rust:1-trixie.
FROM rust:1-trixie@sha256:df62ac7989cb1de3fe91497ed50fdb5148534baafcb75bdabef0a5f7b965f7a2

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
