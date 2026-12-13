# Contributing

Thanks for your interest. takefive is a small project with two goals, in
this order:

1. **Bit-perfect audio.** The samples reach the DAC unchanged: no
   resampling, no software volume, no mixing. Volume is set in hardware.
2. **A simple architecture comes before features.** Few moving parts, few
   services, little own code. When in doubt, leave a feature out.

A change that weakens either goal needs a good reason; please say so in the
pull request. For anything larger than a fix, open an issue first.

## Checks

Every pull request runs the same checks as CI:

```sh
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
shellcheck -x -P SCRIPTDIR scripts/*.sh scripts/*/*.sh setup/install.sh setup/lib/*
```

The core is Rust (edition 2024) without native dependencies; it talks to
PipeWire through its command line tools. `scripts/build.sh` builds it and the
third-party programs for arm64 in a container.

## Privacy

- No telemetry, no accounts, no data to third parties.
- A new outgoing connection of any component needs a reason and goes into
  the documentation.
- Third-party programs are built from source at pinned versions; read their
  install scripts before using them.

## Conventions

- Code, comments and commit messages in English. The test reports under
  `docs/tests/` are in German.
- [pibuz](https://github.com/PhilipVinc/pibuz) is a separate project:
  problems are solved in takefive, changes to pibuz go upstream.
- Tested hardware: Raspberry Pi 4 with a USB DAC and the official 7" touch
  display.
