#!/bin/bash
# Brings takefive onto a device (the Pi or the test VM): the programs built
# by scripts/build.sh, the setup/ directory, the Soloist API key and the
# Cloudflare token for HTTPS. On the device setup/install.sh then installs
# what differs, stores the key if none is stored yet, and restarts the
# services whose program or configuration changed.
#
# SOLOIST_KEY_FILE (default ~/.config/soloist/api-key.env) and
# CLOUDFLARE_ENV_FILE (default ~/.config/takefive/cloudflare.env) name the
# files with those secrets; /dev/null leaves one out (the test VM, say).
#
#   scripts/deploy.sh [user@]host
#
# sudo on the device may ask for the password (the Imager sets one up); the
# SSH session gets a terminal for it when this script runs in one.
# DEPLOY_KEY: the SSH key (default: ssh's own); scripts/dev.local.env may set
# it (template scripts/dev.env.example).
# EXTRA_PACKAGES adds packages on top of the programs' runtime packages
# (used by scripts/test/provision.sh for the test tools).
#
# A read-only root (tf-readonly, S10.3) must be writable for the install:
# after a question, this script switches it off, restarts the device,
# installs, switches it on and restarts again. Playback stops twice.
#
# What is installed: /usr/local/lib/takefive/versions on the device.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
HOST="${1:?usage: scripts/deploy.sh [user@]host}"
# shellcheck source=/dev/null
[ -f "$ROOT/scripts/dev.local.env" ] && . "$ROOT/scripts/dev.local.env"
KEY=()
[ -n "${DEPLOY_KEY:-}" ] && KEY=(-i "$DEPLOY_KEY")
# Without a terminal (BatchMode) for everything but install.sh, which may
# need one for sudo's password.
SSH=(ssh ${KEY[@]+"${KEY[@]}"} -o BatchMode=yes "$HOST")
SSH_TTY=(ssh ${KEY[@]+"${KEY[@]}"} "$HOST")
[ -t 0 ] && SSH_TTY=(ssh -t ${KEY[@]+"${KEY[@]}"} "$HOST")

# Restarts the device and waits until it answers again.
restart() {
  "${SSH_TTY[@]}" 'sudo systemctl reboot' || true
  sleep 15
  for _ in $(seq 1 60); do
    ssh ${KEY[@]+"${KEY[@]}"} -o BatchMode=yes -o ConnectTimeout=5 "$HOST" true 2>/dev/null && return
    sleep 5
  done
  echo "$HOST does not answer after the restart" >&2
  exit 1
}
readonly_root=0
if "${SSH[@]}" "grep -q 'overlayroot=' /proc/cmdline"; then
  readonly_root=1
  [ -t 0 ] || { echo "$HOST: root is read-only; run this in a terminal to confirm two restarts" >&2; exit 1; }
  read -rp "$HOST: root is read-only. Switch it off, restart, install, switch it on, restart? [y/N] " yes
  [ "$yes" = y ] || exit 1
  "${SSH_TTY[@]}" 'sudo tf-readonly off'
  restart
fi

# The bundle: setup/, bin/, packages, versions (scripts/bundle.sh).
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
# shellcheck disable=SC2086 # a list of package names
"$ROOT/scripts/bundle.sh" "$stage" ${EXTRA_PACKAGES:-}
# Soloist's API key, if there is one on this computer
# (SOLOIST_KEY_FILE, a line SOLOIST_API_KEY="..."). install.sh stores it; the
# bundle is removed right after. The stage directory is only readable by us.
keyfile="${SOLOIST_KEY_FILE:-$HOME/.config/soloist/api-key.env}"
if [ -f "$keyfile" ]; then
  (umask 077 && sed -n 's/^SOLOIST_API_KEY="\{0,1\}\([^"]*\)"\{0,1\}$/\1/p' "$keyfile" >"$stage/soloist-api-key")
  [ -s "$stage/soloist-api-key" ] || rm -f "$stage/soloist-api-key"
fi
# The Cloudflare token for HTTPS, if there is one on this computer
# (CLOUDFLARE_ENV_FILE, lines CF_DNS_API_TOKEN="..." and CF_DNS_API_EMAIL="...",
# the address for the Let's Encrypt account). install.sh uses it only when
# the device's configuration asks for HTTPS (tls_cert).
cffile="${CLOUDFLARE_ENV_FILE:-$HOME/.config/takefive/cloudflare.env}"
if [ -f "$cffile" ]; then
  (umask 077; grep -E '^CF_DNS_API_(TOKEN|EMAIL)=' "$cffile" >"$stage/cloudflare.env") || true
  [ -s "$stage/cloudflare.env" ] || rm -f "$stage/cloudflare.env"
fi

echo "deploy to $HOST:"
sed 's/^/  /' "$stage/versions"
COPYFILE_DISABLE=1 tar --no-mac-metadata --no-xattrs -C "$stage" -cf - . \
  | "${SSH[@]}" 'rm -rf /tmp/takefive-deploy && mkdir -m 700 /tmp/takefive-deploy && tar -C /tmp/takefive-deploy -xf -'
# shellcheck disable=SC2016 # $rc is meant for the device's shell
if ! "${SSH_TTY[@]}" 'sudo /tmp/takefive-deploy/setup/install.sh; rc=$?; rm -rf /tmp/takefive-deploy; exit $rc'; then
  # A failed install leaves root writable, to look and fix.
  [ "$readonly_root" = 1 ] && echo "$HOST: root stays writable; when fixed: sudo tf-readonly on && sudo reboot" >&2
  exit 1
fi
if [ "$readonly_root" = 1 ]; then
  "${SSH_TTY[@]}" 'sudo tf-readonly on'
  restart
  echo "$HOST: root is read-only again"
fi
