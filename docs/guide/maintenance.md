# Maintenance

## Updates

- **System packages:** `ssh admin@player.local 'sudo apt update && sudo apt full-upgrade'`.
  Before a larger upgrade, take a copy of the SD card (below).
- **takefive and the programs it builds:** in your copy of the repository,
  `git pull`, `scripts/build.sh`, then `scripts/deploy.sh admin@player.local`.
  The setup replaces only what changed and restarts only the affected
  services. `/usr/local/lib/takefive/versions` on the player lists what is
  installed.
- **Soloist** updates itself, see [Sources](sources.md#spotify).

## Renaming the player

The host name is the name in all apps. To change it:

```sh
ssh admin@player.local
sudo hostnamectl set-hostname newname
sudo sed -i 's/\bplayer\b/newname/' /etc/hosts   # the 127.0.1.1 line
```

Then run `scripts/deploy.sh admin@newname.local` from your computer and
restart the player.

## Backing up the SD card

You do not need to: the setup is reproducible. A new card written with the
Imager, followed by `deploy.sh`, gives the same player (`deploy.sh` also
brings the Soloist API key if it is stored on your computer). Only a few
things are left to redo:

- your own names under `[http] hosts` in `/etc/takefive/takefive.toml`
  (the setup creates this file once and never replaces it),
- Spotify: choose the player in the app once, Soloist signs in again,
- Qobuz: the player has a new device ID, pair it in the app again,
- remove the player's old host key from `~/.ssh/known_hosts` on your
  computer.

An image of the card would keep all of this, but it also holds every
secret on the player (Wi-Fi password, Soloist key and session, SSH host
keys). If you make one anyway, keep it somewhere private.

## Settings

`/etc/takefive/takefive.toml` on the player holds the settings of the
takefive core, with comments. The setup creates it once and never
overwrites it. Restart the player after a change.
