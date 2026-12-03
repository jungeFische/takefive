#!/bin/bash
# Build takefive and the programs it needs from source, for arm64 (Debian
# trixie).
#
#   scripts/build.sh [takefive|pibuz|shairport-sync|nqptp|all]   (default: all)
#
# takefive is built from this repository. The other sources are cloned to
# ~/.cache/takefive/src at the versions pinned in build/versions.env. The build runs in the container from build/Dockerfile.
# Results go to build/out/<name>/:
#   bin/                  the program
#   VERSION               what the program reports about itself
#   runtime-packages.txt  Debian packages providing the shared libraries it needs
# shairport-sync and nqptp are not installed with `make install`, because that
# creates users and system services; the setup script installs them instead.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SRC="${TAKEFIVE_SRC:-$HOME/.cache/takefive/src}"
OUT="$ROOT/build/out"
IMAGE=takefive-build:trixie
WHAT="${1:-all}"

# shellcheck source=../build/versions.env
source "$ROOT/build/versions.env"

# Docker Desktop keeps its credential helper here; without it pulls fail.
export PATH="/Applications/Docker.app/Contents/Resources/bin:$PATH"

case "$WHAT" in
  takefive | pibuz | shairport-sync | nqptp) NAMES=("$WHAT") ;;
  all) NAMES=(nqptp shairport-sync pibuz takefive) ;;
  *) echo "usage: $0 [takefive|pibuz|shairport-sync|nqptp|all]" >&2; exit 1 ;;
esac

# Clone or update a source tree and check out the pinned ref.
fetch() {
  local name=$1 repo=$2 ref=$3 commit=$4 dir="$SRC/$1"
  if [ ! -d "$dir/.git" ]; then
    git clone -q "$repo" "$dir"
  fi
  if ! git -C "$dir" rev-parse -q --verify "$ref^{commit}" >/dev/null; then
    git -C "$dir" fetch -q --tags origin
  fi
  git -C "$dir" checkout -q --detach "$ref"
  local head
  head=$(git -C "$dir" rev-parse HEAD)
  if [ "$head" != "$commit" ]; then
    echo "$name: $ref is $head, expected $commit" >&2
    exit 1
  fi
  if [ -n "$(git -C "$dir" status --porcelain)" ]; then
    echo "$name: $dir has local changes" >&2
    exit 1
  fi
  echo "$name: $ref ($commit)"
}

mkdir -p "$SRC" "$OUT"
for name in "${NAMES[@]}"; do
  case "$name" in
    pibuz) fetch pibuz "$PIBUZ_REPO" "$PIBUZ_REF" "$PIBUZ_COMMIT" ;;
    shairport-sync) fetch shairport-sync "$SHAIRPORT_SYNC_REPO" "$SHAIRPORT_SYNC_REF" "$SHAIRPORT_SYNC_COMMIT" ;;
    nqptp) fetch nqptp "$NQPTP_REPO" "$NQPTP_REF" "$NQPTP_COMMIT" ;;
    takefive) echo "takefive: $(git -C "$ROOT" describe --always --dirty)" ;;
  esac
done

docker build -q --platform linux/arm64 -t "$IMAGE" "$ROOT/build" >/dev/null

for name in "${NAMES[@]}"; do
  echo "building $name"
  rm -rf "${OUT:?}/$name"
  mkdir -p "$OUT/$name/bin"
  src="$SRC/$name"
  [ "$name" = takefive ] && src="$ROOT"
  docker run --rm --platform linux/arm64 \
    -e NAME="$name" \
    -v "$src":/src:ro -v "$OUT/$name":/out \
    -v takefive-cargo-registry:/usr/local/cargo/registry \
    -v takefive-rustup:/usr/local/rustup \
    -v "takefive-target-$name":/target \
    "$IMAGE" bash -euo pipefail -c '
      jobs=$(nproc)
      case "$NAME" in
        nqptp)
          cp -a /src /work && cd /work
          autoreconf -fi >/dev/null 2>&1
          ./configure -q
          make -s -j"$jobs"
          install -m755 nqptp /out/bin/
          sed "s|@prefix@|/usr/local|" nqptp.service.in >/out/nqptp.service
          ./nqptp -V >/out/VERSION
          ;;
        shairport-sync)
          cp -a /src /work && cd /work
          autoreconf -fi >/dev/null 2>&1
          ./configure -q --sysconfdir=/etc --with-airplay-2 --with-pipewire \
            --with-avahi --with-ssl=openssl --with-metadata \
            --with-dbus-interface --with-mpris-interface
          make -s -j"$jobs"
          install -m755 shairport-sync /out/bin/
          install -m644 scripts/shairport-sync.conf /out/shairport-sync.conf.sample
          install -m644 scripts/shairport-sync.user.service /out/shairport-sync.user.service.sample
          ./shairport-sync -V >/out/VERSION
          ;;
        pibuz)
          cd /src
          CARGO_TARGET_DIR=/target cargo build -q --locked --release -p pibuz
          install -m755 /target/release/pibuz /out/bin/
          /out/bin/pibuz --version >/out/VERSION
          ;;
        takefive)
          cd /src
          CARGO_TARGET_DIR=/target cargo build -q --locked --release
          install -m755 /target/release/takefive /out/bin/
          /out/bin/takefive --version >/out/VERSION
          ;;
      esac
      # Map the shared libraries the program links to Debian packages.
      for bin in /out/bin/*; do
        objdump -p "$bin" | awk "/NEEDED/ {print \$2}" | while read -r lib; do
          path=$(ldconfig -p | awk -v l="$lib" "\$1 == l && /AArch64/ {print \$NF; exit}")
          dpkg -S "$(readlink -f "$path")" 2>/dev/null | cut -d: -f1
        done
      done | sort -u >/out/runtime-packages.txt
      echo "needs $(objdump -T /out/bin/* | grep -o "GLIBC_[0-9.]*" | sort -uV | tail -1)"
    '
  echo "$name: $(head -1 "$OUT/$name/VERSION")"
done
