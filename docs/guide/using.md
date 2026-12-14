# Everyday use

## The web page

Open `http://player.local/` on any phone or computer in your network. The
page shows what is playing, with cover and source, and the radio stations
below. It updates by itself. From there you can:

- start internet radio,
- stop whatever plays, from any source: the app then shows it as paused,
- switch the player off or restart it, after a confirmation.

There is no login: everyone in your home network can use the page, just as
everyone can use the apps. If your router gives the player its own name in
your network's DNS, for example `player.example.org`, add that name in
`/etc/takefive/takefive.toml` on the player, otherwise the page refuses it:

```toml
[http]
hosts = ["player.example.org"]
```

Then restart the player, or run
`sudo -u takefive XDG_RUNTIME_DIR=/run/user/$(id -u takefive) systemctl --user restart takefive`.

## The touch display

With the official 7" display connected, the player shows the same page on
it. When nothing plays, it shows a QR code that opens the page on your
phone.

The display goes dark after five minutes without music and lights up when
something plays. Touching the dark display only wakes it; the touch does
not press anything. Change the time in `/etc/takefive/takefive.toml`:

```toml
[display]
sleep_after = 300   # seconds; 0: never
```

## Volume

Use the volume control of your amplifier or active speakers. The DAC stays
at 0 dB, and no app changes the level.

## Switching off

Use the button on the web page, or `ssh admin@player.local sudo poweroff`.
Wait until the green LED of the Pi stops flashing before you unplug it.
