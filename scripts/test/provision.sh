#!/bin/bash
# Set up the test VM or the Pi test card, idempotent: scripts/deploy.sh (the
# same as for the real device), plus what only tests need:
# - the test tools from tools/bitcheck (bitcheck, probe, tf-route, tf-check)
#   and the packages they need
# - VM: snd-aloop as stand-in DAC, its capture side hidden from PipeWire
#
#   scripts/test/provision.sh [user@host]   (default: $USER@takefive-dev.local)
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
HOST="${1:-$USER@takefive-dev.local}"
# The SSH key as for deploy.sh: DEPLOY_KEY, or scripts/dev.local.env.
# shellcheck source=/dev/null
[ -f "$ROOT/scripts/dev.local.env" ] && . "$ROOT/scripts/dev.local.env"
KEY=()
[ -n "${DEPLOY_KEY:-}" ] && KEY=(-i "$DEPLOY_KEY")
SSH=(ssh ${KEY[@]+"${KEY[@]}"} -o BatchMode=yes "$HOST")

EXTRA_PACKAGES="sox python3-numpy" DEPLOY_KEY="${DEPLOY_KEY:-}" "$ROOT/scripts/deploy.sh" "$HOST"

COPYFILE_DISABLE=1 tar --no-mac-metadata --no-xattrs -C "$ROOT" -cf - tools/bitcheck \
  | "${SSH[@]}" 'rm -rf /tmp/takefive-tools && mkdir -p /tmp/takefive-tools && tar -C /tmp/takefive-tools -xf -'

"${SSH[@]}" 'sudo bash -euo pipefail -s' <<'EOF2'
t=/tmp/takefive-tools/tools/bitcheck
install -m755 $t/bitcheck.py /usr/local/bin/bitcheck
install -m755 $t/probe.py /usr/local/bin/probe
install -m755 $t/route.py /usr/local/bin/tf-route
install -m755 $t/check.py /usr/local/bin/tf-check
rm -rf /tmp/takefive-tools

if ! grep -q "Raspberry Pi" /proc/device-tree/model 2>/dev/null; then
  # Stand-in DAC: the ALSA loopback. What is played to hw:Loopback,0 can be
  # recorded from hw:Loopback,1 bit for bit. One substream keeps it simple.
  echo snd-aloop >/etc/modules-load.d/snd-aloop.conf
  echo "options snd-aloop index=0 id=Loopback pcm_substreams=1" >/etc/modprobe.d/snd-aloop.conf
  lsmod | grep -q '^snd_aloop' || modprobe snd-aloop

  # The capture side of the loopback is read directly with arecord, so
  # PipeWire must not open it.
  conf=/home/takefive/.config/wireplumber/wireplumber.conf.d
  install -d -o takefive -g takefive "$conf"
  rule=$(mktemp)
  cat >"$rule" <<'CONF'
# Test VM: the ALSA loopback stands in for the DAC. Its capture side is read
# directly with arecord, so PipeWire must not open it.
monitor.alsa.rules = [
  {
    matches = [ { node.name = "~alsa_input.platform-snd_aloop.*" } ]
    actions = { update-props = { node.disabled = true } }
  }
]
CONF
  if ! cmp -s "$rule" "$conf/50-loopback.conf"; then
    install -o takefive -g takefive -m 644 "$rule" "$conf/50-loopback.conf"
    uid=$(id -u takefive)
    runuser -u takefive -- env XDG_RUNTIME_DIR=/run/user/$uid systemctl --user try-restart wireplumber
    echo "loopback rule installed, WirePlumber restarted"
  fi
  rm -f "$rule"
fi

uid=$(id -u takefive)
T() { runuser -u takefive -- env XDG_RUNTIME_DIR=/run/user/$uid "$@"; }
for s in pipewire wireplumber pibuz soloist shairport-sync takefive; do
  echo -n "$s: $(T systemctl --user is-active $s)  "
done
echo
cat /usr/local/lib/takefive/versions
EOF2

if "${SSH[@]}" 'grep -q "Raspberry Pi" /proc/device-tree/model 2>/dev/null'; then
  echo "Pi: after the first run reboot once (onboard and HDMI audio off)."
fi
