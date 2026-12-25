#!/bin/bash
# Makes the takefive image from the Raspberry Pi OS image (S12.1): loads the
# base (base.env) and checks it, makes the root partition larger, adds the
# data partition (S10.2), and runs
# setup/install.sh from a bundle (scripts/bundle.sh) in a chroot, twice: the
# second run must report no change. What install.sh leaves to the device's
# start (display, DAC, Wi-Fi, name, Soloist) stays open.
#
# Images are published, so only the programs in ALLOWED may be in one: no
# pibuz (an unofficial Qobuz client, T12.3.7) and no Soloist (Spotify forbids
# passing it on). A bundle with anything else is refused (make one with
# bundle.sh --public), and the finished image is searched for both.
#
#   sudo scripts/image/make-image.sh BUNDLE DIR NAME
#
# Writes to DIR: NAME.img.xz (the image, checked with xz -t), NAME.versions
# (the bundle's versions and the base) and NAME.packages (every Debian
# package in the image, with its version).
#
# Runs as root on Linux arm64 (the test VM, GitHub's ubuntu-24.04-arm), so
# that the chroot runs without emulation. Needs curl, xz, sfdisk, e2fsprogs.
# CACHE (default /var/cache/takefive-image) keeps the downloaded base;
# ROOT_GROW_MB (default 2048) is what the root partition gains, DATA_MB
# (default 512) the size of the data partition.
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
usage="usage: make-image.sh BUNDLE DIR NAME"
BUNDLE="$(cd "${1:?$usage}" && pwd)"
DIR="${2:?$usage}"
NAME="${3:?$usage}"
[ "$(id -u)" = 0 ] || { echo "run as root (sudo)" >&2; exit 1; }
[ "$(uname -m)" = aarch64 ] || { echo "runs on arm64 only" >&2; exit 1; }
[ -x "$BUNDLE/setup/install.sh" ] || { echo "$BUNDLE is no bundle (scripts/bundle.sh)" >&2; exit 1; }
ALLOWED=(shairport-sync takefive)
for f in "$BUNDLE"/bin/*; do
  name=$(basename "$f")
  [[ " ${ALLOWED[*]} " == *" $name "* ]] \
    || { echo "$name must not be in an image, only: ${ALLOWED[*]} (scripts/bundle.sh --public)" >&2; exit 1; }
done
# shellcheck source=base.env
. "$HERE/base.env"
CACHE="${CACHE:-/var/cache/takefive-image}"
GROW="${ROOT_GROW_MB:-2048}"
DATA="${DATA_MB:-512}"

# --- The base, checked -----------------------------------------------------
base="$CACHE/$(basename "$BASE_URL")"
mkdir -p "$CACHE" "$DIR"
OUT="$DIR/$NAME.img"
if ! echo "$BASE_SHA256  $base" | sha256sum -c --status 2>/dev/null; then
  echo "loading $(basename "$BASE_URL")"
  curl -fsSL -o "$base.part" "$BASE_URL"
  echo "$BASE_SHA256  $base.part" | sha256sum -c --quiet
  mv "$base.part" "$base"
fi
echo "unpacking to $OUT"
xz -dc "$base" >"$OUT"

# --- Partitions: root larger, the data partition behind it -----------------
# Root keeps this size: the device must not grow it to the end of the card
# at its first start (" resize" in cmdline.txt, below), or there would be no
# room behind it. The data partition holds what must last while root is
# read-only (S10.2); install.sh mounts it as /data.
truncate -s +"$GROW"M "$OUT"
echo ', +' | sfdisk -q --no-reread -N 2 "$OUT"
truncate -s +"$DATA"M "$OUT"
# Right behind root: --append alone takes the first gap, the one before boot.
read -r start size < <(sfdisk -d "$OUT" | sed -n 's/^.*2 : start= *\([0-9]*\), size= *\([0-9]*\).*/\1 \2/p')
echo "start=$((start + size)), type=83" | sfdisk -q --no-reread --append "$OUT"
loop=$(losetup -P --show -f "$OUT")
mnt=$(mktemp -d)
cleanup() {
  if mountpoint -q "$mnt"; then umount -R "$mnt"; fi
  losetup -d "$loop"
  rmdir "$mnt"
}
trap cleanup EXIT
e2fsck -fy "${loop}p2" >/dev/null || [ $? -le 1 ]
resize2fs "${loop}p2" >/dev/null 2>&1
mkfs.ext4 -q -L takefive-data "${loop}p3"

# --- chroot: the image's own system, nothing of the host's /run -----------
mount "${loop}p2" "$mnt"
mount "${loop}p1" "$mnt/boot/firmware"
mkdir -p "$mnt/data"
mount "${loop}p3" "$mnt/data"
sed -i 's/ resize\b//' "$mnt/boot/firmware/cmdline.txt"
mount -t proc proc "$mnt/proc"
mount -t sysfs sys "$mnt/sys"
mount --bind /dev "$mnt/dev"
mount --bind /dev/pts "$mnt/dev/pts"
# An empty /run: install.sh sees no running systemd and works offline.
mount -t tmpfs tmpfs "$mnt/run"
# Names for apt, only during the build; the image keeps its own link.
resolv=$(readlink "$mnt/etc/resolv.conf" || true)
rm -f "$mnt/etc/resolv.conf"
cp -L /etc/resolv.conf "$mnt/etc/resolv.conf"
# Package scripts must not start services in the chroot.
printf '#!/bin/sh\nexit 101\n' >"$mnt/usr/sbin/policy-rc.d"
chmod 755 "$mnt/usr/sbin/policy-rc.d"

rm -rf "$mnt/tmp/takefive-image"
cp -R "$BUNDLE" "$mnt/tmp/takefive-image"
for run in 1 2; do
  echo "install.sh, run $run:"
  # As root of the image, with nothing of the caller's environment (HOME,
  # SUDO_USER: the admin who called sudo here does not exist there).
  chroot "$mnt" env -i PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin HOME=/root LANG=C.UTF-8 \
    /tmp/takefive-image/setup/install.sh | tee "$mnt/tmp/install-$run.log"
done
tail -1 "$mnt/tmp/install-2.log" | grep -qx "install.sh: no change" \
  || { echo "the second run of install.sh changed something" >&2; exit 1; }

# --- Clean up: nothing of the build, nothing that must be the device's own --
rm -rf "$mnt/tmp/takefive-image" "$mnt"/tmp/install-*.log "$mnt/usr/sbin/policy-rc.d"
rm -f "$mnt/etc/resolv.conf"
if [ -n "$resolv" ]; then ln -s "$resolv" "$mnt/etc/resolv.conf"; fi
chroot "$mnt" apt-get clean
rm -rf "$mnt"/var/lib/apt/lists/*
# The device makes these at its first start (T12.2.5).
problems=()
# "uninitialized" (as in the base): systemd's mark for the first start.
grep -qvx uninitialized "$mnt/etc/machine-id" && problems+=("/etc/machine-id is set")
compgen -G "$mnt/etc/ssh/ssh_host_*" >/dev/null && problems+=("SSH host keys in /etc/ssh")
[ -e "$mnt/var/lib/cloud/instance" ] && problems+=("cloud-init has run")
[ -e "$mnt/etc/cloud/cloud-init.disabled" ] && problems+=("cloud-init is off")
# Programs that must not be passed on (ALLOWED, above), wherever they came from.
while read -r f; do
  problems+=("${f#"$mnt"} must not be in an image")
done < <(find "$mnt" "$mnt/data" -xdev -type f \( -name pibuz -o -name soloist \))
if [ "${#problems[@]}" -gt 0 ]; then
  printf 'image: %s\n' "${problems[@]}" >&2
  exit 1
fi
# --- What is in it ----------------------------------------------------------
# shellcheck disable=SC2016 # a dpkg-query format, not a shell expansion
chroot "$mnt" dpkg-query -W -f '${Package} ${Version}\n' >"$DIR/$NAME.packages"
{
  cat "$BUNDLE/versions"
  echo "base: $(basename "$BASE_URL") (sha256 ${BASE_SHA256:0:12})"
} >"$DIR/$NAME.versions"
df -h "$mnt" | tail -1 | awk '{print "root: " $3 " used, " $4 " free"}'
df -h "$mnt/data" | tail -1 | awk '{print "data: " $2 ", " $3 " used"}'
grep -q ' resize' "$mnt/boot/firmware/cmdline.txt" && { echo "cmdline.txt still resizes root" >&2; exit 1; }

# --- Pack: free blocks as holes, so that they pack to nothing ---------------
fstrim "$mnt"
fstrim "$mnt/data"
cleanup
trap - EXIT
echo "packing $NAME.img.xz"
xz -T0 -6 -f "$OUT"
xz -t "$OUT.xz"
echo "image: $OUT.xz, $(stat -c %s "$OUT.xz") bytes"
