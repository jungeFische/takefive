#!/bin/bash
# Set up the audio test stack on the test VM or the Pi test card, idempotent:
# - PipeWire as user services of "takefive" (lingering, no login session)
#   with the takefive configuration from setup/etc
# - VM: snd-aloop as stand-in DAC. Pi: onboard and HDMI audio off, so the USB
#   DAC is the only output; Wi-Fi power saving off
# - persistent journal, so logs of earlier boots survive (cold start tests)
# - the programs from build/out in /usr/local/bin, pibuz, Soloist,
#   shairport-sync and the takefive core as user services, nqptp as system
#   service
# - the test tools from tools/bitcheck (bitcheck, probe, tf-route)
# This is a precursor of the real setup script (S3.1), kept to the minimum
# the risk tests need.
#
#   scripts/test/provision.sh [user@host]   (default: $USER@takefive-dev.local)
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
HOST="${1:-$USER@takefive-dev.local}"
KEY="${TEST_KEY:-$HOME/.ssh/id_ed25519}"
SSH=(ssh -i "$KEY" -o BatchMode=yes "$HOST")

# Runtime packages of the programs built by scripts/build.sh.
RUNTIME=$(cat "$ROOT"/build/out/*/runtime-packages.txt 2>/dev/null | sort -u | tr '\n' ' ')

# Configuration and test tools travel as one tar stream into /tmp/takefive.
COPYFILE_DISABLE=1 tar --no-mac-metadata --no-xattrs -C "$ROOT" -cf - setup/etc tools/bitcheck \
  | "${SSH[@]}" 'rm -rf /tmp/takefive && mkdir -p /tmp/takefive && tar -C /tmp/takefive -xf -'

"${SSH[@]}" "sudo bash -euo pipefail -s" <<EOF
export DEBIAN_FRONTEND=noninteractive
if grep -q "Raspberry Pi" /proc/device-tree/model 2>/dev/null; then PI=1; else PI=0; fi
apt-get update -qq
apt-get install -y -qq --no-install-recommends \
  pipewire pipewire-pulse pipewire-alsa pipewire-bin wireplumber \
  pulseaudio-utils rtkit dbus-user-session alsa-utils avahi-daemon sox curl \
  python3-numpy $RUNTIME >/dev/null

# takefive's configuration: PipeWire, WirePlumber, shairport-sync, units.
cp -r /tmp/takefive/setup/etc/. /etc/
install -m755 /tmp/takefive/tools/bitcheck/bitcheck.py /usr/local/bin/bitcheck
install -m755 /tmp/takefive/tools/bitcheck/probe.py /usr/local/bin/probe
install -m755 /tmp/takefive/tools/bitcheck/route.py /usr/local/bin/tf-route
# Port 80 for the core's local interface without extra capabilities.
sysctl -q -p /etc/sysctl.d/60-takefive.conf

# Keep the journal across boots.
mkdir -p /etc/systemd/journald.conf.d
printf '[Journal]\nStorage=persistent\n' >/etc/systemd/journald.conf.d/takefive-test.conf
mkdir -p /var/log/journal
systemctl restart systemd-journald

# Service user for everything audio, running without a login session.
id takefive >/dev/null 2>&1 || useradd -m -s /bin/bash -G audio takefive
loginctl enable-linger takefive

if [ "\$PI" = 0 ]; then
  # Stand-in DAC: the ALSA loopback. What is played to hw:Loopback,0 can be
  # recorded from hw:Loopback,1 bit for bit. One substream keeps it simple.
  echo snd-aloop >/etc/modules-load.d/snd-aloop.conf
  echo "options snd-aloop index=0 id=Loopback pcm_substreams=1" >/etc/modprobe.d/snd-aloop.conf
  lsmod | grep -q '^snd_aloop' || modprobe snd-aloop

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
else
  # The USB DAC is the only output: onboard audio and HDMI audio off. Takes
  # effect after the next reboot.
  cfg=/boot/firmware/config.txt
  sed -i 's/^dtparam=audio=on/dtparam=audio=off/' "\$cfg"
  grep -q '^dtparam=audio=off' "\$cfg" || echo 'dtparam=audio=off' >>"\$cfg"
  sed -i 's/^dtoverlay=vc4-kms-v3d\$/dtoverlay=vc4-kms-v3d,noaudio/' "\$cfg"
  # Wi-Fi power saving off: it delays mDNS answers and AirPlay traffic.
  for con in \$(nmcli -t -f NAME,TYPE connection show | awk -F: '\$2 == "802-11-wireless" {print \$1}'); do
    nmcli connection modify "\$con" 802-11-wireless.powersave 2
  done
fi
EOF

# Programs from build/out.
for name in nqptp shairport-sync pibuz takefive; do
  bin="$ROOT/build/out/$name/bin/$name"
  [ -f "$bin" ] || continue
  # Not /tmp/$name: shairport-sync keeps a directory of that name for covers.
  scp -q -i "$KEY" -o BatchMode=yes "$bin" "$HOST:/tmp/takefive-bin-$name"
  "${SSH[@]}" "sudo install -m755 /tmp/takefive-bin-$name /usr/local/bin/$name && rm /tmp/takefive-bin-$name"
done

# nqptp needs ports 319 and 320 and runs as a system service.
"${SSH[@]}" 'sudo systemctl daemon-reload && sudo systemctl enable -q nqptp && sudo systemctl restart nqptp'

"${SSH[@]}" 'bash -euo pipefail -s' <<'EOF'
uid=$(id -u takefive)
T() { sudo -u takefive XDG_RUNTIME_DIR=/run/user/$uid DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/$uid/bus "$@"; }
for i in $(seq 1 20); do T systemctl --user is-active -q pipewire wireplumber && break; sleep 1; done

# pibuz: control API on loopback only, PipeWire output, volume left to the
# amplifier. The core owns clock.force-rate, so pibuz must not set or reset
# it (audio.skip_sink_switch; it also leaves the default sink alone).
home=/home/takefive
T mkdir -p "$home/.config/pibuz" "$home/.config/systemd/user/pibuz.service.d"
printf '[server]\nbind = "127.0.0.1"\n' | T tee "$home/.config/pibuz/pibuz.toml" >/dev/null
T sh -c "pibuz service systemd > $home/.config/systemd/user/pibuz.service"
printf '[Unit]\nAfter=pipewire.service wireplumber.service pipewire-pulse.service\n' \
  | T tee "$home/.config/systemd/user/pibuz.service.d/takefive.conf" >/dev/null
T pibuz settings set audio.backend pipewire >/dev/null
T pibuz settings set qconnect.volume_mode external >/dev/null
T pibuz settings set audio.skip_sink_switch true >/dev/null
T pibuz settings set qconnect.device_name "$(hostname)" >/dev/null
# Soloist: Spotify's binary build, the API key stored by Soloist itself (not
# on the command line), full volume at start, WebSocket on loopback.
if [ ! -x /opt/soloist/soloist ]; then
  curl -fsSL -o /tmp/soloist.tar.gz https://soloist-builds.spotifycdn.com/soloist_release_arm64.tar.gz
  sudo mkdir -p /opt/soloist && sudo tar -C /opt/soloist -xzf /tmp/soloist.tar.gz
fi
T tee "$home/.config/systemd/user/soloist.service" >/dev/null <<'UNIT'
[Unit]
Description=Spotify Soloist (Spotify Connect receiver)
After=pipewire.service wireplumber.service pipewire-pulse.service

[Service]
# The API key is stored in the data dir (soloist setup-api-key), not on the
# command line. -i 100: start at full volume; the amplifier sets the level.
ExecStart=/opt/soloist/soloist -n %H -w 127.0.0.1:9876 -i 100
UMask=0077
Restart=on-failure
RestartSec=5
# 10 = build expired; a restart does not help, a new build is needed.
RestartPreventExitStatus=10

[Install]
WantedBy=default.target
UNIT

T systemctl --user daemon-reload
T systemctl --user enable -q pibuz soloist shairport-sync takefive
T systemctl --user restart pipewire wireplumber pipewire-pulse pibuz soloist shairport-sync takefive

sleep 3
for s in pipewire wireplumber pipewire-pulse pibuz soloist shairport-sync takefive; do echo -n "$s: $(T systemctl --user is-active $s)  "; done; echo
T wpctl status | sed -n '/^Audio/,/^Video/p' | sed -n '/Sinks:/,/Sources:/p'
for b in nqptp shairport-sync pibuz takefive; do
  case $b in pibuz | takefive) arg=--version ;; *) arg=-V ;; esac
  command -v $b >/dev/null && echo "$b: $($b $arg 2>&1 | head -1)"
done
EOF

# Soloist's API key, if there is one on the Mac and none on the target yet.
# It is piped to "soloist setup-api-key" and never shown.
KEYFILE="${SOLOIST_KEY_FILE:-$HOME/.config/soloist/api-key.env}"
if [ -f "$KEYFILE" ] && "${SSH[@]}" 'sudo test ! -f /home/takefive/.local/share/soloist/credentials/api_key' \
  && "${SSH[@]}" 'test -x /opt/soloist/soloist'; then
  sed -n 's/^SOLOIST_API_KEY="\{0,1\}\([^"]*\)"\{0,1\}$/\1/p' "$KEYFILE" \
    | "${SSH[@]}" 'sudo -u takefive sh -c "umask 077; /opt/soloist/soloist setup-api-key"'
  "${SSH[@]}" 'uid=$(id -u takefive); sudo -u takefive XDG_RUNTIME_DIR=/run/user/$uid systemctl --user restart soloist'
fi

if "${SSH[@]}" 'grep -q "Raspberry Pi" /proc/device-tree/model 2>/dev/null'; then
  echo "Pi: reboot once so that onboard and HDMI audio are off (config.txt)."
fi
