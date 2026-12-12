//! `loom-files` — Standalone entrypoint for the Loom Shell native file explorer.

use std::env;
use std::path::PathBuf;
use std::process::ExitCode;

use loom_core::DEFAULT_PALETTE;
use loom_files::ExplorerConfig;

fn main() -> ExitCode {
    let mut args = env::args().skip(1);
    let mut config = ExplorerConfig::default();

    if let Some(arg) = args.next() {
        match arg.as_str() {
            "--version" | "-V" => {
                println!("loom-files {}", env!("CARGO_PKG_VERSION"));
                return ExitCode::SUCCESS;
            }
            "--help" | "-h" => {
                println!("loom-files {}", env!("CARGO_PKG_VERSION"));
                println!("Usage: loom-files [PATH]");
                return ExitCode::SUCCESS;
            }
            path => config.initial_path = PathBuf::from(path),
        }
    }

    let version = env!("CARGO_PKG_VERSION");
    let view = config.view;
    let path = config.initial_path.display();
    println!("loom-files {version} (path={path}, view={view}, palette={DEFAULT_PALETTE})");
    ExitCode::SUCCESS
}
