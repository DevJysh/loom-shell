//! `loom-launcher` — Standalone entrypoint for the Loom Shell launcher.

use std::env;
use std::process::ExitCode;

use loom_core::DEFAULT_PALETTE;
use loom_launcher::{LauncherConfig, LauncherMode};

fn main() -> ExitCode {
    let mut args = env::args().skip(1);
    let mut config = LauncherConfig::default();

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--dmenu" => config.mode = LauncherMode::Dmenu,
            "--mode" | "-m" => {
                let Some(mode_str) = args.next() else {
                    eprintln!("missing value for {arg}");
                    return ExitCode::FAILURE;
                };
                let Some(mode) = LauncherMode::parse(&mode_str) else {
                    eprintln!("unknown launcher mode: {mode_str}");
                    return ExitCode::FAILURE;
                };
                config.mode = mode;
            }
            "--version" | "-V" => {
                println!("loom-launcher {}", env!("CARGO_PKG_VERSION"));
                return ExitCode::SUCCESS;
            }
            "--help" | "-h" => {
                println!("loom-launcher {}", env!("CARGO_PKG_VERSION"));
                println!("Usage: loom-launcher [--mode <MODE>] [--dmenu]");
                println!(
                    "Modes: drun, run, window, ssh, filebrowser, clipboard, calc, emoji, dmenu"
                );
                return ExitCode::SUCCESS;
            }
            other => {
                eprintln!("unknown argument: {other}");
                return ExitCode::FAILURE;
            }
        }
    }

    let version = env!("CARGO_PKG_VERSION");
    let mode = config.mode;
    println!("loom-launcher {version} (mode={mode}, palette={DEFAULT_PALETTE})");
    ExitCode::SUCCESS
}
