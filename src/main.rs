//! takefive: the core of a lean network player.
//!
//! It keeps the sources (pibuz, Soloist, shairport-sync) together: exactly one
//! of them reaches the DAC at a time, at its own rate. See README.md.

mod config;

use std::path::PathBuf;
use std::process::ExitCode;

use log::{error, info};

const VERSION: &str = env!("CARGO_PKG_VERSION");

const USAGE: &str = "\
usage: takefive [--config PATH] [--check]

  --config PATH  configuration file (default: /etc/takefive/takefive.toml)
  --check        read the configuration, report and exit
  --version      print the version
  --help         print this help
";

struct Args {
    config: Option<PathBuf>,
    check: bool,
}

enum Parsed {
    Run(Args),
    Exit(ExitCode),
}

fn parse_args(mut args: impl Iterator<Item = String>) -> Parsed {
    let mut parsed = Args {
        config: None,
        check: false,
    };
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--config" => match args.next() {
                Some(p) => parsed.config = Some(PathBuf::from(p)),
                None => {
                    eprint!("--config needs a path\n{USAGE}");
                    return Parsed::Exit(ExitCode::from(2));
                }
            },
            "--check" => parsed.check = true,
            "--version" => {
                println!("takefive {VERSION}");
                return Parsed::Exit(ExitCode::SUCCESS);
            }
            "--help" | "-h" => {
                print!("{USAGE}");
                return Parsed::Exit(ExitCode::SUCCESS);
            }
            other => {
                eprint!("unknown argument {other}\n{USAGE}");
                return Parsed::Exit(ExitCode::from(2));
            }
        }
    }
    Parsed::Run(parsed)
}

/// Log to stderr without timestamps: the journal adds them. RUST_LOG works as
/// usual; the default level is info.
fn init_logging() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info"))
        .format_timestamp(None)
        .format_target(false)
        .init();
}

/// Resolves on SIGTERM (systemd stop) or SIGINT (Ctrl-C).
async fn shutdown_signal() {
    use tokio::signal::unix::{SignalKind, signal};
    let mut term = signal(SignalKind::terminate()).expect("SIGTERM handler");
    tokio::select! {
        _ = term.recv() => info!("SIGTERM received"),
        _ = tokio::signal::ctrl_c() => info!("SIGINT received"),
    }
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let args = match parse_args(std::env::args().skip(1)) {
        Parsed::Run(a) => a,
        Parsed::Exit(code) => return code,
    };
    init_logging();

    let (cfg, source) = match config::load(args.config.as_deref()) {
        Ok(loaded) => loaded,
        Err(e) => {
            error!("{e}");
            return ExitCode::FAILURE;
        }
    };
    info!(
        "takefive {VERSION}, configuration: {source}, device name \"{}\"",
        cfg.device_name()
    );
    if args.check {
        info!("{cfg:?}");
        return ExitCode::SUCCESS;
    }

    shutdown_signal().await;
    info!("stopped");
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Parsed {
        parse_args(list.iter().map(|s| s.to_string()))
    }

    #[test]
    fn no_arguments_run_with_defaults() {
        match args(&[]) {
            Parsed::Run(a) => assert!(a.config.is_none() && !a.check),
            Parsed::Exit(_) => panic!("should run"),
        }
    }

    #[test]
    fn config_and_check() {
        match args(&["--config", "/tmp/x.toml", "--check"]) {
            Parsed::Run(a) => {
                assert_eq!(a.config, Some(PathBuf::from("/tmp/x.toml")));
                assert!(a.check);
            }
            Parsed::Exit(_) => panic!("should run"),
        }
    }

    #[test]
    fn bad_arguments_exit() {
        assert!(matches!(args(&["--config"]), Parsed::Exit(_)));
        assert!(matches!(args(&["--frobnicate"]), Parsed::Exit(_)));
    }
}
