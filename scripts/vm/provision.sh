#!/bin/bash
# Set up the audio test stack in the test VM (S0.2), idempotent:
# PipeWire as user services of "takefive" (lingering, no login session),
# snd-aloop as stand-in DAC, the programs from build/out in /usr/local/bin.
# This is a precursor of the real setup script (S3.1), kept to the minimum
# the risk tests need.
#
#   scripts/vm/provision.sh [user@host]   (default: $USER@takefive-dev.local)
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
HOST="${1:-$USER@takefive-dev.local}"
KEY="${VM_KEY:-$HOME/.ssh/id_ed25519}"
SSH=(ssh -i "$KEY" -o BatchMode=yes "$HOST")

# Runtime packages of the programs built by scripts/build.sh.
RUNTIME=$(cat "$ROOT"/build/out/*/runtime-packages.txt 2>/dev/null | sort -u | tr '\n' ' ')

"${SSH[@]}" "sudo bash -euo pipefail -s" <<EOF
export DEBIAN_FRONTEND=noninteractive
apt-get update -qq
apt-get install -y -qq --no-install-recommends \
  pipewire pipewire-pulse pipewire-alsa pipewire-bin wireplumber \
  pulseaudio-utils rtkit dbus-user-session alsa-utils sox $RUNTIME >/dev/null

# Stand-in DAC: the ALSA loopback. What is played to hw:Loopback,0 can be
# recorded from hw:Loopback,1 bit for bit. One substream keeps it simple.
echo snd-aloop >/etc/modules-load.d/snd-aloop.conf
echo "options snd-aloop index=0 id=Loopback pcm_substreams=1" >/etc/modprobe.d/snd-aloop.conf
lsmod | grep -q '^snd_aloop' || modprobe snd-aloop

# Service user for everything audio, running without a login session.
id takefive >/dev/null 2>&1 || useradd -m -s /bin/bash -G audio takefive
loginctl enable-linger takefive

# The capture side of the loopback is read directly with arecord, so
# PipeWire must not open it.
conf=/home/takefive/.config/wireplumber/wireplumber.conf.d
install -d -o takefive -g takefive "\$conf"
cat >"\$conf/50-loopback.conf" <<'CONF'
# Test VM: the ALSA loopback stands in for the DAC. Its capture side is read
# directly with arecord, so PipeWire must not open it.
monitor.alsa.rules = [
  {
    matches = [ { node.name = "~alsa_input.platform-snd_aloop.*" } ]
    actions = { update-props = { node.disabled = true } }
  }
]
CONF
chown takefive:takefive "\$conf/50-loopback.conf"
EOF

# Programs from build/out.
for name in nqptp shairport-sync pibuz; do
  bin="$ROOT/build/out/$name/bin/$name"
  [ -f "$bin" ] || continue
  scp -q -i "$KEY" -o BatchMode=yes "$bin" "$HOST:/tmp/$name"
  "${SSH[@]}" "sudo install -m755 /tmp/$name /usr/local/bin/$name && rm /tmp/$name"
done

"${SSH[@]}" 'bash -euo pipefail -s' <<'EOF'
uid=$(id -u takefive)
as_takefive() { sudo -u takefive XDG_RUNTIME_DIR=/run/user/$uid DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/$uid/bus "$@"; }
for i in $(seq 1 20); do as_takefive systemctl --user is-active -q pipewire wireplumber && break; sleep 1; done
echo "pipewire: $(as_takefive systemctl --user is-active pipewire) wireplumber: $(as_takefive systemctl --user is-active wireplumber) pipewire-pulse: $(as_takefive systemctl --user is-active pipewire-pulse)"
as_takefive wpctl status | sed -n '/^Audio/,/^Video/p' | sed -n '/Sinks:/,/Sources:/p'
for b in nqptp shairport-sync pibuz; do
  case $b in pibuz) arg=--version ;; *) arg=-V ;; esac
  command -v $b >/dev/null && echo "$b: $($b $arg 2>&1 | head -1)"
done
EOF
