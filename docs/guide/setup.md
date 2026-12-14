# Setting up

Plan about an hour; the first build takes longest.

## 1. Write the SD card

In Raspberry Pi Imager:

1. Optional but recommended: switch off telemetry in the Imager's settings.
2. Device **Raspberry Pi 4**, operating system **Raspberry Pi OS Lite
   (64-bit)**, based on Debian Trixie.
3. Edit the settings before writing:
   - **Hostname:** the name your player will have in the apps, for example
     `player`. Use letters, digits and hyphens.
   - **Username and password:** for example `admin`. You need the password
     once, for `sudo` during the setup.
   - **Wi-Fi** with your country, unless you use Ethernet.
   - **SSH:** on, "Allow public-key authentication only", with your public
     key (for example `~/.ssh/id_ed25519.pub`). Required: takefive switches
     off password login and refuses to do so if your user has no key.
   - Time zone and keyboard layout.

## 2. Start the Pi

Put in the card, connect the DAC (USB) and, if you have it, the display,
then switch on. After a minute or two this should work:

```sh
ssh admin@player.local
```

## 3. Build the programs

On your computer:

```sh
git clone https://github.com/jungeFische/takefive.git
cd takefive
scripts/build.sh
```

This builds the takefive core and, from pinned sources, pibuz (Qobuz
Connect), shairport-sync and nqptp (AirPlay 2). The results go to
`build/out/`. The first run downloads the container image and sources and
takes a while; later runs are faster. `scripts/build.sh takefive` builds
only the core.

## 4. Optional: your Soloist API key

For Spotify, create a key in the Spotify for Developers dashboard under
"Spotify Soloist API Key" (needs Spotify Premium) and store it on your
computer:

```sh
mkdir -p ~/.config/soloist
read -rs KEY    # paste the key, press Enter; nothing is shown
(umask 077; printf 'SOLOIST_API_KEY="%s"\n' "$KEY" > ~/.config/soloist/api-key.env)
unset KEY
```

The next step stores it on the player if the player has none yet. Keep the
key private. You can also add it later, see [Sources](sources.md#spotify).

## 5. Install

```sh
scripts/deploy.sh admin@player.local
```

If your SSH key is not ssh's default, pass it with
`DEPLOY_KEY=~/.ssh/other_key`. To keep such settings, copy
`scripts/dev.env.example` to `scripts/dev.local.env` and adjust it; git
ignores that file.

`deploy.sh` copies the programs and `setup/` to the player and runs
`setup/install.sh` there. `sudo` asks for your password. The script lists
every change; running it again changes nothing. On the first run it also
downloads Soloist from Spotify.

When it ends with `reboot to apply all changes`, restart the player:

```sh
ssh admin@player.local sudo reboot
```

After the restart, onboard and HDMI audio are off and the USB DAC is the
only output.

## 6. Check

Open `http://player.local/` in a browser on your phone or computer. When
nothing plays, the page tells you which apps can play to the player. Then
continue with [Sources](sources.md).

If you connect the display later, run `scripts/deploy.sh` again so that it
sets up the kiosk.

## Optional: HTTPS under your own domain

If your home network's DNS gives the player a name under a domain of yours,
say `player.example.org`, the player can serve its page over HTTPS with a
certificate from Let's Encrypt. It fetches and renews the certificate
itself (certbot, DNS validation). This works with domains whose DNS is at
Cloudflare. `player.local`, `localhost` and IP addresses keep using HTTP.

Before you start, know that:

- the name `player.example.org` will be listed in the public Certificate
  Transparency logs (its address will not);
- the Cloudflare token lives on the player, and it can change every record
  of the domain.

1. In Cloudflare, create an API token with the permissions *Zone · Zone ·
   Read* and *Zone · DNS · Edit*, for this zone only. On your computer, put
   it into `~/.config/takefive/cloudflare.env`, readable only by you:

   ```sh
   CF_DNS_API_TOKEN="..."
   CF_DNS_API_EMAIL="you@example.org"   # optional: contact for Let's Encrypt
   ```

   ```sh
   chmod 600 ~/.config/takefive/cloudflare.env
   ```

2. On the player, in `/etc/takefive/takefive.toml`, under `[http]`:

   ```toml
   hosts = ["player.example.org"]
   tls_cert = "/etc/takefive/tls/cert.pem"
   tls_key = "/etc/takefive/tls/key.pem"
   ```

3. Run `scripts/deploy.sh admin@player.local` again. It installs certbot,
   fetches the certificate for the first name under `hosts` and restarts
   the takefive core.

4. Open `https://player.example.org/`. A request over HTTP for that name is
   redirected to HTTPS.

certbot renews the certificate on its own about every 60 days; the core
takes the new one within a minute, without a restart. From 14 days before
the end of a certificate the core warns in its log.
