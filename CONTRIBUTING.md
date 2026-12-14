# Contributing

Thanks for your interest. takefive is open source, but for now it does not
take pull requests: the code is written and reviewed by its author alone.
Pull requests are closed without review. Issues are very welcome:

- **Bug reports,** especially from hardware other than a Raspberry Pi 4
  with a USB DAC: what you did, what you expected, what happened. Add the
  output of `sudo tf-check` and the relevant log messages
  ([troubleshooting](docs/guide/troubleshooting.md)).
- **Ideas and questions.**

Before posting logs, check them for things you do not want to share, such
as host names, network names or account details. Never post the Soloist
API key.

Vulnerabilities go privately, not into an issue: see
[SECURITY.md](SECURITY.md).

## What guides the project

takefive has two goals, in this order:

1. **Bit-perfect audio.** The samples reach the DAC unchanged: no
   resampling, no software volume, no mixing. Volume is set in hardware.
2. **A simple architecture comes before features.** Few moving parts, few
   services, little own code. When in doubt, leave a feature out.

So some good ideas will be declined because they would weaken one of
them.

## Your own version

The license (GPL-3.0-or-later) lets you fork takefive and change it as you
like; if you pass your version on, it stays under the same license. The
checks that CI runs:

```sh
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
shellcheck -x -P SCRIPTDIR scripts/*.sh scripts/*/*.sh setup/install.sh setup/lib/dac-0db setup/lib/soloist-update setup/lib/tls-deploy
```

The core is Rust (edition 2024) without native dependencies; it talks to
PipeWire through its command line tools. `scripts/build.sh` builds it and
the third-party programs for arm64 in a container.
