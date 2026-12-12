//! `loom` — Command-line control plane for Loom Shell.

use std::env;
use std::process::ExitCode;

use loom_accel::discover_niri_socket;
use loom_core::{DEFAULT_PALETTE, ShellFamily, VisualStyle};

fn print_usage() {
    println!("loom {}", env!("CARGO_PKG_VERSION"));
    println!("A calming presence for Niri — built in pure Rust.");
    println!();
    println!("USAGE:");
    println!("  loom <COMMAND>");
    println!();
    println!("COMMANDS:");
    println!("  doctor     Check Niri IPC socket, Wayland session, and defaults");
    println!("  version    Print version information");
    println!("  help       Print this message");
}

fn run_doctor() {
    let wayland_display = env::var("WAYLAND_DISPLAY").unwrap_or_else(|_| "not set".to_owned());
    let niri_socket = discover_niri_socket().map_or_else(
        || "not detected".to_owned(),
        |path| path.display().to_string(),
    );

    println!("Loom Shell Doctor");
    println!("  version        : {}", env!("CARGO_PKG_VERSION"));
    println!("  wayland        : {wayland_display}");
    println!("  niri socket    : {niri_socket}");
    println!("  default family : {}", ShellFamily::default());
    println!("  default style  : {}", VisualStyle::default());
    println!("  default palette: {DEFAULT_PALETTE}");
}

fn main() -> ExitCode {
    let mut args = env::args().skip(1);
    match args.next().as_deref() {
        Some("doctor") => {
            run_doctor();
            ExitCode::SUCCESS
        }
        Some("version" | "--version" | "-V") => {
            println!("loom {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Some("help" | "--help" | "-h") | None => {
            print_usage();
            ExitCode::SUCCESS
        }
        Some(other) => {
            eprintln!("unknown command: {other}");
            eprintln!("run `loom help` for available commands");
            ExitCode::FAILURE
        }
    }
}
