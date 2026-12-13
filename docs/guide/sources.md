# Sources

The player appears under its host name in every app. Only one source plays
at a time: when you start another, takefive pauses the one that was
playing.

## Qobuz

In the Qobuz app, open the output selection (Qobuz Connect) and choose your
player. There is no login on the player; every Qobuz account in your home
can use it. The app's volume slider has no effect.

Qobuz plays bit-perfect up to 192 kHz, at each track's own sample rate,
within what your DAC supports.

## Spotify

Spotify runs through Soloist, Spotify's own Spotify Connect receiver. It
needs your own API key:

1. In the Spotify for Developers dashboard, create a "Spotify Soloist API
   Key". This needs Spotify Premium and accepting the Spotify Developer
   Terms. Keep the key private.
2. Store it on the player. Either put it on your computer as described in
   [Setting up](setup.md#4-optional-your-soloist-api-key) and run
   `scripts/deploy.sh` again, or log in with `ssh admin@player.local` and
   run:

   ```sh
   T="sudo -u takefive XDG_RUNTIME_DIR=/run/user/$(id -u takefive)"
   read -rs KEY    # paste the key, press Enter; nothing is shown
   $T systemctl --user stop soloist    # a running Soloist locks its data
   printf '%s\n' "$KEY" | $T sh -c 'umask 077; /opt/soloist/soloist setup-api-key'
   unset KEY
   $T systemctl --user start soloist
   ```

   The key never appears on the command line or in the shell history.
   `deploy.sh` stores a key only if the player has none yet. To replace
   one, first remove the stored one with
   `sudo rm /home/takefive/.local/share/soloist/credentials/api_key`, then
   use these commands.

Then choose the player in the Spotify app under "Devices". Soloist is not
part of takefive: the player downloads it from Spotify and checks daily for
a new version, because each build expires after 90 days. A new version is
installed when Spotify is not playing.

## AirPlay

Choose the player as an AirPlay output on an iPhone, iPad or Mac. AirPlay 2
is supported. The volume on the sender has no effect.

## Internet radio

The web page shows the stations as tiles; tap one to play it. The list is
`setup/etc/takefive/stations.toml` in your copy of the repository:

```toml
[[station]]
name = "Shown in the web page"
url = "https://example.org/stream.mp3"   # MP3, AAC, Ogg, FLAC or HLS
```

The order in the file is the order on the page. Edit it and run
`scripts/deploy.sh` again; the setup copies the file every time. Each
station sees your IP address when it plays.
