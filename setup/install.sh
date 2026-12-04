#!/bin/bash
# Sets up a takefive device: the base system, device operation and security
# (README, "Grundsystem", "Gerätebetrieb", "Sicherheit"). Runs on the device
# as root, from a copy of the repository's setup/ directory:
#
#   sudo setup/install.sh [extra package...]
#
# Extra packages are the runtime packages of the self-built programs
# (build/out/*/runtime-packages.txt). The script is idempotent: it only
# changes what differs and lists what it changed. A second run reports no
# change.
#
# Works on the Raspberry Pi (Raspberry Pi OS Lite, Trixie) and in the test VM
# (Debian Trixie); Pi-only parts are marked.
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
[ "$(id -u)" = 0 ] || { echo "run as root (sudo)" >&2; exit 1; }
export DEBIAN_FRONTEND=noninteractive
PI=0
grep -q "Raspberry Pi" /proc/device-tree/model 2>/dev/null && PI=1

changes=()
changed() { changes+=("$1"); echo "  changed: $1"; }
reboot_needed=0

# --- Safety first: never lock the admin out --------------------------------
# sshd will accept keys only. The user who called sudo must have one.
admin="${SUDO_USER:-}"
if [ -n "$admin" ] && [ "$admin" != root ]; then
  keys="$(getent passwd "$admin" | cut -d: -f6)/.ssh/authorized_keys"
  if ! grep -q -E '^(ssh-|ecdsa-|sk-)' "$keys" 2>/dev/null; then
    echo "$admin has no SSH key in $keys; refusing to switch off password login" >&2
    exit 1
  fi
fi

# --- Packages --------------------------------------------------------------
packages=(
  pipewire pipewire-pulse pipewire-alsa pipewire-bin wireplumber
  pulseaudio-utils rtkit dbus-user-session alsa-utils avahi-daemon curl
  "$@"
)
missing=()
for p in "${packages[@]}"; do
  dpkg-query -W -f='${Status}' "$p" 2>/dev/null | grep -q "install ok installed" || missing+=("$p")
done
if [ "${#missing[@]}" -gt 0 ]; then
  apt-get update -qq
  apt-get install -y -qq --no-install-recommends "${missing[@]}" >/dev/null
  changed "packages: ${missing[*]}"
fi

# --- Files: setup/etc is mirrored into /etc, setup/lib into /usr/local/lib --
# Only files that differ are copied. Remembered per area, so that only the
# affected parts are reloaded.
declare -A touched=()
put() { # source destination mode
  if ! cmp -s "$1" "$2"; then
    install -D -m "$3" "$1" "$2"
    changed "$2"
    case "$2" in
      /etc/sysctl.d/*) touched[sysctl]=1 ;;
      /etc/systemd/journald.conf.d/*) touched[journald]=1 ;;
      /etc/ssh/*) touched[sshd]=1 ;;
      /etc/udev/*) touched[udev]=1 ;;
      /etc/NetworkManager/*) touched[nm]=1 ;;
      /etc/systemd/system/*) touched[system]=1 ;;
      /etc/systemd/user/*) touched[user]=1 ;;
      /etc/pipewire/* | /etc/wireplumber/*) touched[pipewire]=1 ;;
    esac
  fi
}
while IFS= read -r -d '' f; do
  dest="/etc/${f#"$HERE/etc/"}"
  # The configuration of the core is the user's: created once, never replaced.
  [ "$dest" = /etc/takefive/takefive.toml ] && [ -e "$dest" ] && continue
  put "$f" "$dest" 644
done < <(find "$HERE/etc" -type f -print0)
while IFS= read -r -d '' f; do
  put "$f" "/usr/local/lib/takefive/${f#"$HERE/lib/"}" 755
done < <(find "$HERE/lib" -type f -print0)

# Replaced by systemd/journald.conf.d/60-takefive.conf.
if [ -e /etc/systemd/journald.conf.d/takefive-test.conf ]; then
  rm /etc/systemd/journald.conf.d/takefive-test.conf
  changed "removed journald.conf.d/takefive-test.conf"
  touched[journald]=1
fi

[ -n "${touched[sysctl]:-}" ] && sysctl -q --system
if [ -n "${touched[journald]:-}" ]; then
  mkdir -p /var/log/journal
  systemctl restart systemd-journald
fi
if [ -n "${touched[sshd]:-}" ]; then
  sshd -t
  systemctl reload ssh
fi
if [ -n "${touched[udev]:-}" ]; then
  udevadm control --reload
fi
[ -n "${touched[system]:-}" ] && systemctl daemon-reload
[ -n "${touched[pipewire]:-}" ] && echo "install.sh: PipeWire configuration changed; restart PipeWire of takefive to apply"

# --- File system: few writes to the SD card --------------------------------
if ! findmnt -no OPTIONS / | tr ',' '\n' | grep -qx noatime; then
  if awk '$2 == "/" && $1 !~ /^#/ {found=1} END {exit !found}' /etc/fstab; then
    sed -i -E '/^[^#]\S*\s+\/\s/ { /noatime/! s/^(\S+\s+\/\s+\S+\s+)(\S+)/\1\2,noatime/ }' /etc/fstab
  fi
  mount -o remount,noatime /
  changed "/ mounted with noatime"
fi
if [ "$(findmnt -no FSTYPE /tmp)" != tmpfs ]; then
  systemctl unmask -q tmp.mount
  systemctl enable -q tmp.mount
  changed "/tmp in memory (tmp.mount, after reboot)"
  reboot_needed=1
fi

# --- Time ------------------------------------------------------------------
if [ "$(timedatectl show -p Timezone --value)" != Europe/Berlin ]; then
  timedatectl set-timezone Europe/Berlin
  changed "time zone Europe/Berlin"
fi
if ! systemctl is-enabled -q systemd-timesyncd 2>/dev/null; then
  systemctl enable -q --now systemd-timesyncd
  changed "systemd-timesyncd enabled"
fi

# --- Name in the network ---------------------------------------------------
if ! systemctl is-enabled -q avahi-daemon; then
  systemctl enable -q --now avahi-daemon
  changed "avahi-daemon enabled"
fi

# --- DAC at 0 dB (README, "Lautstärke"; R1) ---------------------------------
# alsa-restore.service would store the mixer at shutdown and restore it at
# boot, after the udev rule. The rule alone decides: every USB card comes up
# at 0 dB.
for unit in alsa-restore.service alsa-state.service; do
  if [ "$(systemctl is-enabled "$unit" 2>/dev/null)" != masked ]; then
    systemctl mask -q "$unit"
    changed "$unit masked"
  fi
done
for c in /proc/asound/card[0-9]*; do
  [ -e "$c/usbid" ] || continue
  n="${c##*card}"
  before="$(amixer -c "$n" contents 2>/dev/null | md5sum)"
  /usr/local/lib/takefive/dac-0db "$n"
  [ "$before" = "$(amixer -c "$n" contents 2>/dev/null | md5sum)" ] \
    || changed "card $n ($(cat "$c/id")) set to 0 dB"
done

# --- Service user ----------------------------------------------------------
# Everything audio runs as "takefive", without a login session: linger, and
# the audio group because logind hands out no device rights without one.
if ! id takefive >/dev/null 2>&1; then
  useradd -m -s /bin/bash -G audio takefive
  changed "user takefive"
fi
if ! id -nG takefive | tr ' ' '\n' | grep -qx audio; then
  usermod -aG audio takefive
  changed "takefive in group audio"
fi
if [ ! -e /var/lib/systemd/linger/takefive ]; then
  loginctl enable-linger takefive
  changed "linger for takefive"
fi
uid=$(id -u takefive)
for i in $(seq 1 20); do [ -S "/run/user/$uid/bus" ] && break; sleep 0.5; done
T() { runuser -u takefive -- env XDG_RUNTIME_DIR="/run/user/$uid" \
  DBUS_SESSION_BUS_ADDRESS="unix:path=/run/user/$uid/bus" "$@"; }
[ -n "${touched[user]:-}" ] && T systemctl --user daemon-reload

# --- PipeWire for takefive only --------------------------------------------
# Debian enables PipeWire for every user. An SSH session of the admin would
# start a second instance that may grab the DAC.
pw_units=(pipewire.socket pipewire.service pipewire-pulse.socket pipewire-pulse.service wireplumber.service)
for unit in "${pw_units[@]}" filter-chain.service; do
  if [ "$(systemctl --global is-enabled "$unit" 2>/dev/null)" = enabled ]; then
    systemctl --global disable -q "$unit"
    changed "$unit no longer enabled for every user"
  fi
done
# Disabling for everyone does not stop running instances, so takefive keeps
# playing while its own enablement is put in place.
for unit in "${pw_units[@]}"; do
  if [ "$(T systemctl --user is-enabled "$unit" 2>/dev/null)" != enabled ]; then
    T systemctl --user enable -q "$unit"
    changed "$unit enabled for takefive"
  fi
done

# --- Raspberry Pi only -----------------------------------------------------
if [ "$PI" = 1 ]; then
  # The USB DAC is the only output: onboard and HDMI audio off (next boot).
  cfg=/boot/firmware/config.txt
  if grep -q '^dtparam=audio=on' "$cfg" || ! grep -q '^dtparam=audio=off' "$cfg"; then
    sed -i 's/^dtparam=audio=on/dtparam=audio=off/' "$cfg"
    grep -q '^dtparam=audio=off' "$cfg" || echo 'dtparam=audio=off' >>"$cfg"
    changed "$cfg: dtparam=audio=off"
    reboot_needed=1
  fi
  if grep -q '^dtoverlay=vc4-kms-v3d$' "$cfg"; then
    sed -i 's/^dtoverlay=vc4-kms-v3d$/dtoverlay=vc4-kms-v3d,noaudio/' "$cfg"
    changed "$cfg: vc4-kms-v3d,noaudio"
    reboot_needed=1
  fi
  # Wi-Fi power saving: the default above covers new connections; existing
  # ones may carry their own value.
  if command -v nmcli >/dev/null; then
    [ -n "${touched[nm]:-}" ] && nmcli general reload conf
    while IFS=: read -r name type; do
      [ "$type" = 802-11-wireless ] || continue
      if ! nmcli -g 802-11-wireless.powersave connection show "$name" | grep -q -E '^(2|disable)'; then
        nmcli connection modify "$name" 802-11-wireless.powersave 2
        changed "Wi-Fi power saving off for $name"
      fi
    done < <(nmcli -t -f NAME,TYPE connection show)
  fi
fi

# --- Summary ---------------------------------------------------------------
if [ "${#changes[@]}" = 0 ]; then
  echo "install.sh: no change"
else
  echo "install.sh: ${#changes[@]} change(s)"
fi
[ "$reboot_needed" = 1 ] && echo "install.sh: reboot to apply all changes"
exit 0
