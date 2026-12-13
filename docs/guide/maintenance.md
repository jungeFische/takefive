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

The setup is reproducible: a new card with `deploy.sh` gives the same
player, except for what you would have to redo: the Soloist API key, the
Spotify session (choose the player in the app again) and your
`/etc/takefive/takefive.toml`. To keep everything, switch the player off,
put the card into your computer and copy the whole card into an image file
with a tool of your choice, for example `dd`.

## Settings

`/etc/takefive/takefive.toml` on the player holds the settings of the
takefive core, with comments. The setup creates it once and never
overwrites it. Restart the player after a change.
