#!/bin/bash
# Create the test VM "takefive-dev" in UTM through its AppleScript interface:
# Debian 13 generic cloud image for arm64 (runs natively on Apple silicon),
# set up on first boot by cloud-init from a small seed ISO.
#
#   scripts/vm/create.sh
#
# Environment: VM_NAME (takefive-dev), VM_DIR (~/VMs/takefive-dev),
# VM_USER (your Mac user name), VM_KEY (~/.ssh/id_ed25519.pub),
# VM_DOMAIN (none; the domain of the VM's fully qualified name),
# VM_IFACE (the interface of the default route), VM_DISK_MB (20480),
# VM_SERIAL_PORT (4555; a second VM needs another one).
# The VM gets a bridged network so phones and apps find it via mDNS.
set -euo pipefail

# Personal defaults (key, domain): scripts/dev.local.env, template
# scripts/dev.env.example.
# shellcheck source=/dev/null
[ -f "$(dirname "$0")/../dev.local.env" ] && . "$(dirname "$0")/../dev.local.env"
NAME="${VM_NAME:-takefive-dev}"
DIR="${VM_DIR:-$HOME/VMs/takefive-dev}"
USER_NAME="${VM_USER:-$USER}"
KEY="${VM_KEY:-$HOME/.ssh/id_ed25519.pub}"
FQDN=""
[ -n "${VM_DOMAIN:-}" ] && FQDN="fqdn: $NAME.$VM_DOMAIN"
IFACE="${VM_IFACE:-$(route -n get default | awk '/interface:/ {print $2}')}"
DISK_MB="${VM_DISK_MB:-20480}"
SERIAL="${VM_SERIAL_PORT:-4555}"
BASE=https://cloud.debian.org/images/cloud/trixie/latest
IMAGE=debian-13-generic-arm64.qcow2

mkdir -p "$DIR"
cd "$DIR"

if osascript -e "tell application \"UTM\" to get name of virtual machine \"$NAME\"" >/dev/null 2>&1; then
  echo "UTM already has a VM named $NAME" >&2
  exit 1
fi

# Image, verified against Debian's checksum list.
curl -fsSL -o SHA512SUMS "$BASE/SHA512SUMS"
[ -f "$IMAGE" ] || curl -fsSL -o "$IMAGE" "$BASE/$IMAGE"
grep " $IMAGE\$" SHA512SUMS | shasum -a 512 -c -

# cloud-init seed: hostname, one sudo user with the SSH key, no passwords.
SEED=$(mktemp -d)
trap 'rm -rf "$SEED"' EXIT
cat >"$SEED/meta-data" <<EOF
instance-id: $NAME-1
local-hostname: $NAME
EOF
cat >"$SEED/user-data" <<EOF
#cloud-config
hostname: $NAME
$FQDN
timezone: Europe/Berlin
users:
  - name: $USER_NAME
    groups: [sudo]
    sudo: "ALL=(ALL) NOPASSWD:ALL"
    shell: /bin/bash
    lock_passwd: true
    ssh_authorized_keys:
      - $(cat "$KEY")
ssh_pwauth: false
packages: [avahi-daemon]
EOF
rm -f seed.iso
hdiutil makehybrid -quiet -iso -joliet -default-volume-name cidata -o seed.iso "$SEED"

# Notes on UTM's scripting interface (UTM 5):
# - The seed ISO must be a removable SCSI drive: VirtIO drives cannot be
#   removable, and on USB cloud-init did not find the seed.
# - Some configuration properties ("serial ports", "drives") collide with
#   class names inside record literals, so they are set by their raw codes and
#   merged into the existing configuration.
# - The cloud image has no display; a serial console on 127.0.0.1:$SERIAL shows
#   the boot and the login prompt instead.
osascript <<EOF
tell application "UTM"
  set img to POSIX file "$DIR/$IMAGE"
  set seed to POSIX file "$DIR/seed.iso"
  set vm to make new virtual machine with properties {backend:qemu, configuration:{name:"$NAME", architecture:"aarch64", memory:4096, cpu cores:4, hypervisor:true, uefi:true, drives:{{source:img}, {removable:true, interface:SCSI, source:seed}}, network interfaces:{{mode:bridged, host interface:"$IFACE"}}}}
  set config to configuration of vm
  set d1 to {guest size:$DISK_MB} & (item 1 of drives of config)
  set d2 to item 2 of drives of config
  set config to {«class DrVs»:{d1, d2}, «class SrPt»:{{interface:tcp, port:$SERIAL, index:0}}} & config
  update configuration of vm with config
  start vm
end tell
EOF
echo "$NAME started (bridged to $IFACE), waiting for its address"

# UTM's "query ip" does not reach the guest agent in this configuration, so
# wait for avahi (installed by cloud-init) to announce the VM via mDNS.
for _ in $(seq 1 60); do
  IP=$(ping -c1 -t2 "$NAME.local" 2>/dev/null | sed -n 's/^PING [^(]*(\([0-9.]*\)).*/\1/p' || true)
  if [ -n "$IP" ]; then
    echo "$NAME: ssh -i ${KEY%.pub} $USER_NAME@$NAME.local ($IP)"
    exit 0
  fi
  sleep 5
done
echo "no address after 5 minutes; check the console: nc 127.0.0.1 $SERIAL" >&2
exit 1
