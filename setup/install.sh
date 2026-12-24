#!/bin/bash
# Sets up a takefive device: the base system, device operation and security
# (SECURITY.md), the sources and the core. Runs on the device as root, from
# the bundle scripts/deploy.sh copies there, or from a copy of the
# repository's setup/ directory:
#
#   sudo setup/install.sh [extra package...]
#
# Next to setup/, the bundle may hold bin/ (the programs from build/out),
# packages (their runtime packages), versions (what deploy.sh built) and
# soloist-api-key (the Soloist API key, mode 600) and cloudflare.env (the
# DNS token for HTTPS, mode 600). The script is idempotent:
# it only changes what differs and lists what it changed; a second run
# reports no change. At the end it restarts the services whose program or
# configuration changed, if they run.
#
# Works on the Raspberry Pi (Raspberry Pi OS Lite, Trixie) and in the test VM
# (Debian Trixie); Pi-only parts are marked. It also runs in a chroot of the
# Raspberry Pi OS image (Phase 12), without a running systemd and without the
# device: it then only sets things up, starts nothing, and leaves what depends
# on the device (display, DAC, Wi-Fi, name, Soloist) to the device's start.
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
BUNDLE="$(dirname "$HERE")"
[ "$(id -u)" = 0 ] || { echo "run as root (sudo)" >&2; exit 1; }
export DEBIAN_FRONTEND=noninteractive
# Running on the device, or in a chroot of the image (no systemd running).
ONLINE=0
[ -d /run/systemd/system ] && ONLINE=1
# Raspberry Pi OS, also in a chroot of its image.
PI=0
[ -f /boot/firmware/config.txt ] && PI=1
# systemctl enable with --now on the device, without in a chroot.
now=()
[ "$ONLINE" = 1 ] && now=(--now)

changes=()
changed() { changes+=("$1"); echo "  changed: $1"; }
reboot_needed=0
# Services to restart at the end: user units of takefive, system units.
declare -A restart_user=() restart_system=()

# --- Not on a read-only root (tf-readonly) ----------------------------------
# Every change would be gone at the next start.
if [ "$ONLINE" = 1 ] && grep -q 'overlayroot=' /proc/cmdline; then
  echo "root is read-only: sudo tf-readonly off, reboot, then run this again" >&2
  exit 1
fi

# --- Safety first: never lock the admin out --------------------------------
# sshd will accept keys only. The user who called sudo must have one. In the
# image there is no admin yet: the Imager sets one up, with the key the guide
# asks for.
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
  mpv python3
  "$@"
)
# The kiosk browser on every Pi; it starts only with a display (kiosk.service).
# libgles2 is only a recommendation of cog, but its renderer crashes without
# it (S8.1). overlayroot for a read-only root (tf-readonly, S10.2); it needs
# busybox's mount in the initramfs, klibc's lacks --move and the start ends
# in a kernel panic (tested in the VM).
[ "$PI" = 1 ] && packages+=(cog libgles2 overlayroot busybox)
[ -f "$BUNDLE/packages" ] && mapfile -t -O "${#packages[@]}" packages < <(grep -v '^$' "$BUNDLE/packages")
missing=()
for p in "${packages[@]}"; do
  dpkg-query -W -f='${Status}' "$p" 2>/dev/null | grep -q "install ok installed" || missing+=("$p")
done
if [ "${#missing[@]}" -gt 0 ]; then
  apt-get update -qq
  apt-get install -y -qq --no-install-recommends "${missing[@]}" >/dev/null
  changed "packages: ${missing[*]}"
fi

# --- Programs from the bundle (deploy.sh) ----------------------------------
declare -A service_of=(
  [shairport-sync]=shairport-sync.service
  [pibuz]=pibuz.service
  [takefive]=takefive.service
)
if [ -d "$BUNDLE/bin" ]; then
  for f in "$BUNDLE"/bin/*; do
    name=$(basename "$f")
    dest=/usr/local/bin/$name
    cmp -s "$f" "$dest" && continue
    # A new file, then rename: a running program keeps its old binary.
    install -m 755 "$f" "$dest.new"
    mv -f "$dest.new" "$dest"
    changed "$dest"
    if [ -n "${service_of[$name]:-}" ]; then
      restart_user[${service_of[$name]}]=1
    fi
  done
fi
if [ -f "$BUNDLE/versions" ] && ! cmp -s "$BUNDLE/versions" /usr/local/lib/takefive/versions; then
  install -D -m 644 "$BUNDLE/versions" /usr/local/lib/takefive/versions
  changed "/usr/local/lib/takefive/versions"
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
      /etc/rpi/*) touched[rpi]=1 ;;
    esac
    case "$2" in
      /etc/systemd/system/*.service) restart_system[$(basename "$2")]=1 ;;
      /etc/systemd/user/*.service) restart_user[$(basename "$2")]=1 ;;
      /etc/shairport-sync.conf) restart_user[shairport-sync.service]=1 ;;
      /etc/takefive/*) restart_user[takefive.service]=1 ;;
      /etc/avahi/*) restart_system[avahi-daemon.service]=1 ;;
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
# Commands for the admin, all with sudo: tf-check checks that the audio chain
# is bit-perfect, tf-soloist-key stores the Soloist API key, tf-readonly
# switches root to read-only and back.
for cmd in tf-check tf-soloist-key tf-readonly; do
  if [ "$(readlink "/usr/local/bin/$cmd")" != "/usr/local/lib/takefive/$cmd" ]; then
    ln -sfn "/usr/local/lib/takefive/$cmd" "/usr/local/bin/$cmd"
    changed "/usr/local/bin/$cmd"
  fi
done

# Replaced by systemd/journald.conf.d/60-takefive.conf.
if [ -e /etc/systemd/journald.conf.d/takefive-test.conf ]; then
  rm /etc/systemd/journald.conf.d/takefive-test.conf
  changed "removed journald.conf.d/takefive-test.conf"
  touched[journald]=1
fi

mkdir -p /var/log/journal
# In the image all of this takes effect at the first start. sshd -t needs the
# host keys, which the device makes at its first start.
if [ "$ONLINE" = 1 ]; then
  [ -n "${touched[sysctl]:-}" ] && sysctl -q --system
  [ -n "${touched[journald]:-}" ] && systemctl restart systemd-journald
  if [ -n "${touched[sshd]:-}" ]; then
    sshd -t
    systemctl reload ssh
  fi
  [ -n "${touched[udev]:-}" ] && udevadm control --reload
  [ -n "${touched[system]:-}" ] && systemctl daemon-reload
fi
# A new PipeWire configuration means a new audio stack, and the sources and
# the core lose their streams with it: all of them start anew.
if [ -n "${touched[pipewire]:-}" ]; then
  for u in pipewire.service pipewire-pulse.service wireplumber.service pibuz.service \
    soloist.service shairport-sync.service takefive.service; do
    restart_user[$u]=1
  done
fi

# --- File system: few writes to the SD card --------------------------------
if awk '$2 == "/" && $1 !~ /^#/ && $4 !~ /noatime/ {found=1} END {exit !found}' /etc/fstab; then
  sed -i -E '/^[^#]\S*\s+\/\s/ { /noatime/! s/^(\S+\s+\/\s+\S+\s+)(\S+)/\1\2,noatime/ }' /etc/fstab
  changed "/etc/fstab: / with noatime"
fi
if [ "$ONLINE" = 1 ] && ! findmnt -no OPTIONS / | tr ',' '\n' | grep -qx noatime; then
  mount -o remount,noatime /
  changed "/ mounted with noatime"
fi
if [ "$(systemctl is-enabled tmp.mount 2>/dev/null)" = masked ] \
  || { [ "$ONLINE" = 1 ] && [ "$(findmnt -no FSTYPE /tmp)" != tmpfs ]; }; then
  systemctl unmask -q tmp.mount
  systemctl enable -q tmp.mount
  changed "/tmp in memory (tmp.mount, after reboot)"
  reboot_needed=1
fi
# Swap in RAM only (etc/rpi/swap.conf.d): rpi-swap reads it at boot.
[ -n "${touched[rpi]:-}" ] && [ "$PI" = 1 ] && reboot_needed=1
# cloud-init has set up the system on its first boot (Raspberry Pi Imager,
# the test VM) but still runs at every boot, rewriting /etc/hosts and its
# own state and log. Off once it has finished, so that an image built
# before its first boot (Phase 12) still gets set up.
if [ -e /var/lib/cloud/instance/boot-finished ] && [ ! -e /etc/cloud/cloud-init.disabled ]; then
  touch /etc/cloud/cloud-init.disabled
  changed "cloud-init off (/etc/cloud/cloud-init.disabled)"
fi

# --- Time ------------------------------------------------------------------
# The time zone is the Imager's (cloud-init), not this script's.
if ! systemctl is-enabled -q systemd-timesyncd 2>/dev/null; then
  systemctl enable -q "${now[@]}" systemd-timesyncd
  changed "systemd-timesyncd enabled"
fi

# --- Name in the network ---------------------------------------------------
if ! systemctl is-enabled -q avahi-daemon; then
  systemctl enable -q "${now[@]}" avahi-daemon
  changed "avahi-daemon enabled"
fi

# --- DAC at 0 dB: the amplifier sets the level (risk test R1) --------------
# alsa-restore.service would store the mixer at shutdown and restore it at
# boot, after the udev rule. The rule alone decides: every USB card comes up
# at 0 dB. Cards plugged in now are set here; in the image there are none.
for unit in alsa-restore.service alsa-state.service; do
  if [ "$(systemctl is-enabled "$unit" 2>/dev/null)" != masked ]; then
    systemctl mask -q "$unit"
    changed "$unit masked"
  fi
done
for c in /proc/asound/card[0-9]*; do
  [ "$ONLINE" = 1 ] || break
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
# Group pipewire: Debian's /etc/security/limits.d/25-pw-rlimits.conf grants
# it realtime priority (rtprio 95). Without a login session rtkit refuses, so
# PipeWire and pibuz's output thread would run at normal priority and drop
# out under load (T2.3.4). pam_limits applies it when the user manager
# starts, so a change needs a reboot (or a restart of user@<uid>).
# Group video, on the Pi: with a display the core switches the backlight off
# and on (/sys/class/backlight/*/brightness belongs to video, S8.3).
groups=(audio pipewire)
[ "$PI" = 1 ] && groups+=(video)
for group in "${groups[@]}"; do
  if ! id -nG takefive | tr ' ' '\n' | grep -qx "$group"; then
    usermod -aG "$group" takefive
    changed "takefive in group $group"
    reboot_needed=1
  fi
done
# Linger: what loginctl writes, and on the device it also starts takefive's
# user manager.
if [ ! -e /var/lib/systemd/linger/takefive ]; then
  if [ "$ONLINE" = 1 ]; then
    loginctl enable-linger takefive
  else
    install -D -m 644 /dev/null /var/lib/systemd/linger/takefive
  fi
  changed "linger for takefive"
fi
uid=$(id -u takefive)
home=$(getent passwd takefive | cut -d: -f6)
# As takefive, with its own HOME: runuser keeps the caller's, and sudo does
# not always reset it (GitHub's runner keeps /home/runner).
if [ "$ONLINE" = 1 ]; then
  for _ in $(seq 1 20); do [ -S "/run/user/$uid/bus" ] && break; sleep 0.5; done
  T() { runuser -u takefive -- env HOME="$home" XDG_RUNTIME_DIR="/run/user/$uid" \
    DBUS_SESSION_BUS_ADDRESS="unix:path=/run/user/$uid/bus" "$@"; }
else
  # Without a user manager systemctl --user works on the unit files only.
  T() { runuser -u takefive -- env HOME="$home" SYSTEMD_OFFLINE=1 "$@"; }
fi

# --- Data partition (S10.2) --------------------------------------------------
# Only with a partition labelled takefive-data, as the image has it behind
# root: what must last while root is read-only (tf-readonly) goes there, each
# directory bound to its usual place. Without it (t1000's first card, the
# test VM) nothing changes. In the image's chroot make-image.sh has mounted
# it; the bind mounts are made at once, so that what follows writes there.
# name, place, owner, mode
data_dirs=(
  "soloist $home/.local/share/soloist takefive 700"
  "opt-soloist /opt/soloist takefive 755"
  "pibuz $home/.local/share/pibuz takefive 755"
  "timesync /var/lib/systemd/timesync systemd-timesync 755"
  "journal /var/log/journal root:systemd-journal 2755"
)
if blkid -L takefive-data >/dev/null 2>&1; then
  line="LABEL=takefive-data /data ext4 defaults,noatime 0 2"
  if ! grep -qxF "$line" /etc/fstab; then
    echo "$line" >>/etc/fstab
    changed "/etc/fstab: /data (takefive-data)"
  fi
  mkdir -p /data
  mountpoint -q /data || mount /data
  for d in "${data_dirs[@]}"; do
    read -r name place owner mode <<<"$d"
    line="/data/$name $place none bind 0 0"
    grep -qxF "$line" /etc/fstab && continue
    # What is there already moves along, then the place is the mount point.
    # Places in takefive's home with parents of takefive's own.
    case "$place" in "$home"/*) runuser -u takefive -- mkdir -p "$place" ;; esac
    install -d -o "${owner%%:*}" -g "${owner#*:}" -m "$mode" "/data/$name" "$place"
    cp -a "$place/." "/data/$name/"
    find "$place" -mindepth 1 -delete
    echo "$line" >>/etc/fstab
    mount --bind "/data/$name" "$place"
    changed "$place on the data partition"
    # Running services keep their old files open until they restart.
    reboot_needed=1
  done
fi

# Units of earlier versions in takefive's home would hide those in /etc.
for old in pibuz.service pibuz.service.d soloist.service; do
  # A link to /dev/null is a mask (off on purpose), not an old unit.
  [ "$(readlink "$home/.config/systemd/user/$old" 2>/dev/null)" = /dev/null ] && continue
  if [ -e "$home/.config/systemd/user/$old" ]; then
    rm -rf "$home/.config/systemd/user/$old"
    changed "removed $home/.config/systemd/user/$old"
    touched[user]=1
  fi
done
[ "$ONLINE" = 1 ] && [ -n "${touched[user]:-}" ] && T systemctl --user daemon-reload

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

# --- Sources and the core (S3.3) -------------------------------------------
# The programs come from deploy.sh (build/out), Soloist from soloist-update.
# Each part is set up once its program is there. The device name everywhere
# is the host name, taken when the source starts: shairport-sync ("%H"),
# Soloist ("-n %H") and pibuz (qconnect.device_name, pibuz.service). After
# renaming the host: reboot.

# Earlier versions ran nqptp for AirPlay 2; classic AirPlay needs none.
if [ -e /etc/systemd/system/nqptp.service ]; then
  systemctl disable -q "${now[@]}" nqptp.service
  rm -f /etc/systemd/system/nqptp.service /usr/local/bin/nqptp
  [ "$ONLINE" = 1 ] && systemctl daemon-reload
  changed "removed nqptp"
fi

if [ -x /usr/local/bin/pibuz ]; then
  # The control API on loopback only; pibuz's default is every interface.
  tmp=$(mktemp)
  printf '# takefive: the control API on loopback only.\n[server]\nbind = "127.0.0.1"\n' >"$tmp"
  if ! cmp -s "$tmp" "$home/.config/pibuz/pibuz.toml"; then
    install -D -o takefive -g takefive -m 644 "$tmp" "$home/.config/pibuz/pibuz.toml"
    changed "$home/.config/pibuz/pibuz.toml"
  fi
  rm -f "$tmp"
  pibuz_set() {
    [ "$(T pibuz settings show | awk -v k="$1" '$1 == k {print $3}')" = "$2" ] && return
    T pibuz settings set "$1" "$2" >/dev/null
    changed "pibuz $1 = $2"
  }
  pibuz_set audio.backend pipewire
  # The core owns clock.force-rate and the default sink (R5).
  pibuz_set audio.skip_sink_switch true
  # The cache in memory, not on the SD card.
  pibuz_set audio.cache_to_disk false
  # The amplifier sets the level; the app's slider changes nothing.
  pibuz_set qconnect.volume_mode external
fi

# Soloist: /opt/soloist belongs to takefive, so soloist-update can swap the
# binary (S5.2). The first download happens here, never in the image: Soloist
# may not be passed on.
if [ "$(stat -c %U /opt/soloist 2>/dev/null)" != takefive ]; then
  install -d -o takefive -g takefive /opt/soloist
  chown -R takefive:takefive /opt/soloist
  changed "/opt/soloist owned by takefive"
fi
if [ "$ONLINE" = 1 ] && [ ! -x /opt/soloist/soloist ]; then
  T /usr/local/lib/takefive/soloist-update
  changed "Soloist downloaded"
fi
# Caches that now live in memory (soloist.service, kiosk.service); the old
# ones on the SD card go (S10.1).
# pibuz's playback cache is from before audio.cache_to_disk = false.
for old in "$home/.cache/soloist" /var/lib/kiosk/.cache /var/lib/kiosk/.local/share/wpe \
  "$home/.cache/pibuz/playback"; do
  if [ -d "$old" ]; then
    rm -rf "$old"
    changed "removed $old"
  fi
done
# Soloist's API key, if the bundle brings one (deploy.sh) and none is stored
# yet: tf-soloist-key reads it on stdin, never shown, never on a command
# line. A stored key stays; to replace it: sudo tf-soloist-key.
if [ "$ONLINE" = 1 ] && [ -s "$BUNDLE/soloist-api-key" ] && [ -x /opt/soloist/soloist ] \
  && [ ! -f "$home/.local/share/soloist/credentials/api_key" ]; then
  if /usr/local/lib/takefive/tf-soloist-key >/dev/null <"$BUNDLE/soloist-api-key"; then
    changed "Soloist API key stored"
  else
    echo "install.sh: storing the Soloist API key failed" >&2
  fi
fi

# soloist.service also without Soloist: it waits for its program and key
# (the unit's conditions), the image ships neither.
declare -A program=(
  [pibuz.service]=/usr/local/bin/pibuz
  [soloist.service]=/usr/local/lib/takefive/soloist-update
  [soloist-update.timer]=/usr/local/lib/takefive/soloist-update
  [shairport-sync.service]=/usr/local/bin/shairport-sync
  [takefive.service]=/usr/local/bin/takefive
  [mpv.service]=/usr/bin/mpv
)
# A masked unit is off on purpose (for example pibuz in the test VM while the
# Pi holds the Qobuz account) and stays as it is.
for unit in "${!program[@]}"; do
  [ -x "${program[$unit]}" ] || continue
  state=$(T systemctl --user is-enabled "$unit" 2>/dev/null || true)
  [ "$state" = masked ] && continue
  if [ "$state" != enabled ]; then
    T systemctl --user enable -q "${now[@]}" "$unit"
    changed "$unit enabled"
  fi
done

# --- HTTPS: a certificate from Let's Encrypt (Phase 13) ---------------------
# Only when the configuration asks for it (tls_cert set, a name under hosts)
# and a Cloudflare token came with deploy.sh or was stored before. certbot
# from Debian fetches the certificate for the first name under hosts by DNS
# validation and renews it with its own timer (certbot.timer); the hook
# tls-deploy copies it for the core, which takes it within a minute. hosts
# must be written on one line, as in the shipped configuration.
cfg=/etc/takefive/takefive.toml
tls_name=$(sed -n 's/^hosts *= *\[ *"\([^"]*\)".*/\1/p' "$cfg" 2>/dev/null | head -1)
if grep -qE '^tls_cert *= *"[^"]+"' "$cfg" 2>/dev/null && [ -n "$tls_name" ] \
  && { [ -s "$BUNDLE/cloudflare.env" ] || [ -s /etc/takefive/cloudflare.ini ]; }; then
  # A value from the bundle's cloudflare.env, quotes removed; never shown.
  cf() { sed -n "s/^$1=\"\{0,1\}\([^\"]*\)\"\{0,1\}\$/\1/p" "$BUNDLE/cloudflare.env" | head -1; }
  email=""
  if [ -s "$BUNDLE/cloudflare.env" ]; then
    email=$(cf CF_DNS_API_EMAIL)
    ini=$(mktemp)
    printf 'dns_cloudflare_api_token = %s\n' "$(cf CF_DNS_API_TOKEN)" >"$ini"
    if ! cmp -s "$ini" /etc/takefive/cloudflare.ini; then
      install -m 600 -o root -g root "$ini" /etc/takefive/cloudflare.ini
      changed "/etc/takefive/cloudflare.ini (Cloudflare token for certbot)"
    fi
    rm -f "$ini"
  fi
  missing=()
  for p in certbot python3-certbot-dns-cloudflare; do
    dpkg-query -W -f='${Status}' "$p" 2>/dev/null | grep -q "install ok installed" || missing+=("$p")
  done
  if [ "${#missing[@]}" -gt 0 ]; then
    apt-get install -y -qq --no-install-recommends "${missing[@]}" >/dev/null
    changed "packages: ${missing[*]}"
  fi
  hook=/etc/letsencrypt/renewal-hooks/deploy/takefive
  if [ "$(readlink "$hook")" != /usr/local/lib/takefive/tls-deploy ]; then
    mkdir -p "$(dirname "$hook")"
    ln -sfn /usr/local/lib/takefive/tls-deploy "$hook"
    changed "$hook"
  fi
  lineage=/etc/letsencrypt/live/$tls_name
  if [ ! -d "$lineage" ]; then
    account=(--register-unsafely-without-email)
    [ -n "$email" ] && account=(-m "$email")
    # The Cloudflare library in Debian warns about its own version at length.
    if PYTHONWARNINGS=ignore certbot certonly --quiet --non-interactive --agree-tos "${account[@]}" \
      --dns-cloudflare --dns-cloudflare-credentials /etc/takefive/cloudflare.ini \
      --dns-cloudflare-propagation-seconds 30 -d "$tls_name"; then
      changed "certificate for $tls_name from Let's Encrypt"
    else
      echo "install.sh: no certificate for $tls_name; see /var/log/letsencrypt/letsencrypt.log" >&2
    fi
  fi
  if [ -d "$lineage" ] && ! cmp -s "$lineage/fullchain.pem" /etc/takefive/tls/cert.pem; then
    RENEWED_LINEAGE=$lineage /usr/local/lib/takefive/tls-deploy >/dev/null
    changed "/etc/takefive/tls (certificate for the core)"
    # The first certificate usually comes with tls_cert just set, which the
    # core reads at start. Renewals need no restart.
    restart_user[takefive.service]=1
  fi
fi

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
  # ones may carry their own value. The image has none yet.
  if [ "$ONLINE" = 1 ] && command -v nmcli >/dev/null; then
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

# --- Kiosk on the 7" display (S8.2) -----------------------------------------
# On every Pi; it starts only with a display on the DSI connector
# (kiosk.service). A masked unit stays off. Started without waiting: it waits
# for the core itself. Its own system user, so that the browser sees nothing
# of takefive.
if [ "$PI" = 1 ]; then
  if ! id kiosk >/dev/null 2>&1; then
    useradd --system --user-group --home-dir /var/lib/kiosk --no-create-home \
      --shell /usr/sbin/nologin --groups video,render,input kiosk
    changed "user kiosk"
  fi
  state=$(systemctl is-enabled kiosk.service 2>/dev/null || true)
  if [ "$state" != masked ] && [ "$state" != enabled ]; then
    systemctl enable -q "${now[@]}" --no-block kiosk.service
    changed "kiosk.service enabled"
  fi
fi

# --- Restart what changed --------------------------------------------------
# try-restart: a service that does not run stays off. Nothing runs in the
# image.
[ "$ONLINE" = 1 ] || { restart_system=(); restart_user=(); reboot_needed=0; }
for u in "${!restart_system[@]}"; do
  systemctl try-restart "$u" && echo "  restarted: $u"
done
if [ "${#restart_user[@]}" -gt 0 ]; then
  T systemctl --user try-restart "${!restart_user[@]}"
  echo "  restarted (if running): ${!restart_user[*]}"
fi
# The web UI is built into the core: after a new core the kiosk loads the
# page again, or it keeps showing the old one. Only now, after the core.
if [ -n "${restart_user[takefive.service]:-}" ] && systemctl -q is-active kiosk.service; then
  systemctl try-restart --no-block kiosk.service && echo "  restarted: kiosk.service"
fi

# --- Summary ---------------------------------------------------------------
if [ "${#changes[@]}" = 0 ]; then
  echo "install.sh: no change"
else
  echo "install.sh: ${#changes[@]} change(s)"
fi
[ "$reboot_needed" = 1 ] && echo "install.sh: reboot to apply all changes"
exit 0
