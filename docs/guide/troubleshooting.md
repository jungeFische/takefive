# Troubleshooting

Most checks run on the player: `ssh admin@player.local`.

## The player does not show up in an app

- Is it on the network? `ping player.local` from your computer. If the name
  does not resolve, try the IP address from your router.
- Apps find the player through mDNS (Bonjour). Phone and player must be in
  the same network; guest networks and some mesh or "AP isolation" settings
  block it.
- **Wi-Fi band steering:** some routers move a device between 2.4 and 5 GHz
  shortly after it connects, and the device drops off the network for
  minutes. Fix the connection to 5 GHz:

  ```sh
  nmcli connection show                       # name of the Wi-Fi connection
  sudo nmcli connection modify "name" 802-11-wireless.band a
  ```

  Without 5 GHz there is then no fallback to 2.4 GHz.
- Restart the player.

## No sound

- Is the amplifier on, on the right input, and turned up?
- Does the player see the DAC? `aplay -l` should list it.
- What does takefive think is playing? `curl -s http://localhost/api/state`
  on the player shows the active source.
- PipeWire's view, as the user `takefive`:

  ```sh
  sudo -u takefive XDG_RUNTIME_DIR=/run/user/$(id -u takefive) wpctl status
  ```

  The DAC should be listed as a sink next to `takefive-park`.

## Reading the logs

The services run as the user `takefive`. Their messages since the last
start:

```sh
sudo journalctl -b _SYSTEMD_USER_UNIT=takefive.service   # the core
sudo journalctl -b _SYSTEMD_USER_UNIT=pibuz.service      # Qobuz
sudo journalctl -b _SYSTEMD_USER_UNIT=soloist.service    # Spotify
sudo journalctl -b _SYSTEMD_USER_UNIT=shairport-sync.service
sudo journalctl -b _SYSTEMD_USER_UNIT=mpv.service        # internet radio
```

Add `-f` to follow new messages.

## Checking the audio chain

On the player, run:

```sh
sudo tf-check
```

It shows in one go the sample rates, the default sink, the DAC profile,
dither, every volume and the realtime priority of the audio threads, one
line per check, so you can see whether the chain is bit-perfect. Any
`FAIL` line names what is off. "DAC sink present" fails while the DAC is
switched off or unplugged.

## Still stuck?

Open an issue on GitHub with what you did, what you expected, and the log
messages.
