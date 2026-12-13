//! `loom` — Command-line control plane for Loom Shell IPC, theming, wallpaper crafting,
//! plugin checks, and live diagnostics.

use std::env;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::{Command, ExitCode};
use std::time::Duration;

use clap::{Parser, Subcommand};
use loom_accel::discover_niri_socket;
use loom_accel::wallpaper::craft_comic_editions;
use loom_core::config::LoomConfig;
use loom_core::ipc::{
    socket_path, AudioCommand, BrightnessCommand, IpcRequest, IpcResponse, MediaCommand, PanelKind,
    SessionCommand,
};
use loom_core::palette::Palette;
use loom_core::templates::{sync_templates, TemplateTarget};
use loom_core::{BarEdge, ThemeMode, VisualStyle, DEFAULT_PALETTE};
use loom_hub_schema::validate_plugin_dir;

#[derive(Debug, Parser)]
#[command(
    name = "loom",
    version,
    about = "Command-line control plane for Loom Shell"
)]
struct Cli {
    #[command(subcommand)]
    command: TopCommand,
}

#[derive(Debug, Subcommand, PartialEq, Eq)]
enum TopCommand {
    /// Start the `loom-shell` Wayland daemon.
    Run,
    /// Send a live IPC message to a running `loom-shell` instance.
    Msg {
        #[command(subcommand)]
        action: MsgCommand,
    },
    /// Apply a dual-polarity color palette (e.g. Anastasya).
    Theme {
        /// Palette name (case-insensitive).
        name: String,
        /// Color polarity (`dark` or `light`).
        #[arg(long)]
        mode: Option<String>,
    },
    /// Switch global visual style preset (`ligne-claire`, `nocturne-ink`, `washi-paper`, `quiet-glass`).
    Style {
        /// Target style preset.
        style: String,
    },
    /// Configure bar anchor edge (`top`, `bottom`, `left`, `right`).
    Bar {
        #[command(subcommand)]
        action: BarCommand,
    },
    /// Craft and manage curated comic wallpaper editions.
    Wallpaper {
        #[command(subcommand)]
        action: WallpaperCommand,
    },
    /// Validate or inspect Loom Hub plugins.
    Hub {
        #[command(subcommand)]
        action: HubCommand,
    },
    /// Inspect Niri IPC, Wayland state, defaults, and live shell memory.
    Doctor {
        /// Include process RSS, surface count, arena nodes, and texture cache usage.
        #[arg(long)]
        mem: bool,
        /// Emphasize Wayland / Niri session socket checks.
        #[arg(long)]
        wayland: bool,
        /// Emit machine-readable JSON output.
        #[arg(long)]
        json: bool,
    },
}

#[derive(Debug, Subcommand, PartialEq, Eq)]
enum MsgCommand {
    /// Ping the running shell daemon.
    Ping,
    /// Toggle a shell surface panel (`launcher`, `control-center`, `wallpaper`, `session`, `settings`, `notifications`, `window-switcher`, `files`).
    PanelToggle { panel: String },
    /// Toggle the Visual Settings Studio.
    SettingsToggle,
    /// Trigger a session command (`lock`, `logout`, `suspend`, `reboot`, `shutdown`).
    Session { action: String },
    /// Increase speaker volume (+5%).
    VolumeUp,
    /// Decrease speaker volume (-5%).
    VolumeDown,
    /// Toggle speaker mute.
    VolumeMute,
    /// Toggle microphone mute.
    MicMute,
    /// Increase display backlight (+5%).
    BrightnessUp,
    /// Decrease display backlight (-5%).
    BrightnessDown,
    /// Control active MPRIS media player (`play`, `play-pause`, `stop`, `next`, `previous`).
    Media { action: String },
    /// Toggle Night Light tint.
    NightLightToggle,
    /// Toggle Notification Do-Not-Disturb mode.
    DndToggle,
    /// Toggle Desktop Canvas grid edit mode.
    DesktopEditToggle,
    /// Reload config TOMLs and sandboxed plugins from disk.
    Reload,
    /// Cleanly exit the running `loom-shell` daemon.
    Quit,
}

#[derive(Debug, Subcommand, PartialEq, Eq)]
enum BarCommand {
    /// Switch primary bar anchor edge (`top`, `bottom`, `left`, `right`).
    Edge { edge: String },
}

#[derive(Debug, Subcommand, PartialEq, Eq)]
enum WallpaperCommand {
    /// Crop, frame, and compose 2560x1440 Loom-Edition comic wallpapers into a destination folder without altering source images.
    Craft {
        /// Directory containing source wallpapers.
        src_dir: PathBuf,
        /// Destination directory (defaults to `<src_dir>/Loom-Edition`).
        #[arg(long)]
        out: Option<PathBuf>,
    },
}

#[derive(Debug, Subcommand, PartialEq, Eq)]
enum HubCommand {
    /// Validate a plugin directory manifest and asset limits.
    Check { dir: PathBuf },
    /// List installed plugins under `~/.config/loom/plugins`.
    List,
}

fn send_ipc(req: &IpcRequest) -> Result<IpcResponse, String> {
    let sock = socket_path();
    let mut stream = UnixStream::connect(&sock).map_err(|err| {
        format!(
            "cannot reach loom-shell at {} ({err}); start it with `loom run`",
            sock.display()
        )
    })?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));

    let mut payload = serde_json::to_string(req)
        .map_err(|err| format!("failed serializing IPC request: {err}"))?;
    payload.push('\n');
    stream
        .write_all(payload.as_bytes())
        .map_err(|err| format!("failed sending IPC request: {err}"))?;
    let _ = stream.flush();

    let mut line = String::new();
    let mut reader = BufReader::new(stream);
    reader
        .read_line(&mut line)
        .map_err(|err| format!("failed reading IPC response: {err}"))?;

    serde_json::from_str::<IpcResponse>(line.trim())
        .map_err(|err| format!("invalid IPC response from shell: {err}"))
}

fn build_msg_request(cmd: &MsgCommand) -> Result<IpcRequest, String> {
    match cmd {
        MsgCommand::Ping => Ok(IpcRequest::Ping),
        MsgCommand::PanelToggle { panel } => PanelKind::parse(panel)
            .map(|p| IpcRequest::PanelToggle { panel: p })
            .ok_or_else(|| format!("unknown panel `{panel}`")),
        MsgCommand::SettingsToggle => Ok(IpcRequest::SettingsToggle),
        MsgCommand::Session { action } => {
            let parsed = match action.trim().to_ascii_lowercase().as_str() {
                "lock" => SessionCommand::Lock,
                "logout" => SessionCommand::Logout,
                "suspend" => SessionCommand::Suspend,
                "reboot" => SessionCommand::Reboot,
                "shutdown" | "poweroff" => SessionCommand::Shutdown,
                _ => return Err(format!("unknown session action `{action}`")),
            };
            Ok(IpcRequest::Session { action: parsed })
        }
        MsgCommand::VolumeUp => Ok(IpcRequest::Audio {
            action: AudioCommand::VolumeUp,
        }),
        MsgCommand::VolumeDown => Ok(IpcRequest::Audio {
            action: AudioCommand::VolumeDown,
        }),
        MsgCommand::VolumeMute => Ok(IpcRequest::Audio {
            action: AudioCommand::VolumeMute,
        }),
        MsgCommand::MicMute => Ok(IpcRequest::Audio {
            action: AudioCommand::MicMute,
        }),
        MsgCommand::BrightnessUp => Ok(IpcRequest::Brightness {
            action: BrightnessCommand::Up,
        }),
        MsgCommand::BrightnessDown => Ok(IpcRequest::Brightness {
            action: BrightnessCommand::Down,
        }),
        MsgCommand::Media { action } => {
            let parsed = match action.trim().to_ascii_lowercase().as_str() {
                "play" | "play-pause" | "pause" | "toggle" => MediaCommand::PlayPause,
                "stop" => MediaCommand::Stop,
                "next" => MediaCommand::Next,
                "previous" | "prev" => MediaCommand::Previous,
                _ => return Err(format!("unknown media action `{action}`")),
            };
            Ok(IpcRequest::Media { action: parsed })
        }
        MsgCommand::NightLightToggle => Ok(IpcRequest::NightLightToggle),
        MsgCommand::DndToggle => Ok(IpcRequest::DndToggle),
        MsgCommand::DesktopEditToggle => Ok(IpcRequest::DesktopEditToggle),
        MsgCommand::Reload => Ok(IpcRequest::ReloadConfig),
        MsgCommand::Quit => Ok(IpcRequest::Quit),
    }
}

fn find_loom_shell_bin() -> PathBuf {
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            let sibling = dir.join("loom-shell");
            if sibling.is_file() {
                return sibling;
            }
        }
    }
    PathBuf::from("loom-shell")
}

fn print_ipc_response(resp: IpcResponse) -> ExitCode {
    match resp {
        IpcResponse::Ok { message } => {
            println!("{message}");
            ExitCode::SUCCESS
        }
        IpcResponse::Error { error } => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
        IpcResponse::Doctor { report } => {
            println!("{report:?}");
            ExitCode::SUCCESS
        }
    }
}

fn run_doctor(mem: bool, wayland: bool, json: bool) -> ExitCode {
    let wayland_display = env::var("WAYLAND_DISPLAY").unwrap_or_else(|_| "not set".to_owned());
    let niri_socket = discover_niri_socket().map_or_else(
        || "not detected".to_owned(),
        |path| path.display().to_string(),
    );

    if let Ok(IpcResponse::Doctor { report }) = send_ipc(&IpcRequest::Doctor) {
        if json {
            if let Ok(serialized) = serde_json::to_string_pretty(&report) {
                println!("{serialized}");
            }
            return ExitCode::SUCCESS;
        }
        println!("Loom Shell Doctor");
        println!("  version        : {}", report.version);
        println!("  wayland        : {wayland_display}");
        println!("  niri socket    : {niri_socket}");
        println!(
            "  niri live      : {} outputs · {} workspaces · {} windows",
            report.outputs, report.workspaces, report.windows
        );
        println!("  active bar     : {}", report.bar_edge);
        println!("  active style   : {}", report.style);
        println!("  active theme   : {} ({})", report.palette, report.mode);
        if mem || !wayland {
            #[allow(clippy::cast_precision_loss)]
            let rss_mib = (report.memory.rss_kib as f64) / 1024.0;
            println!(
                "  memory RSS     : {} KiB ({:.1} MiB)",
                report.memory.rss_kib, rss_mib
            );
            println!(
                "  ui surfaces    : {} surfaces · {} arena nodes",
                report.memory.active_surfaces, report.memory.arena_nodes
            );
            println!(
                "  texture cache  : {} / {} bytes",
                report.memory.cache_used_bytes, report.memory.cache_max_bytes
            );
            println!(
                "  plugins/notifs : {} plugins · {} stored notifications",
                report.memory.active_plugins, report.memory.stored_notifications
            );
        }
        return ExitCode::SUCCESS;
    }

    if json {
        let offline = serde_json::json!({
            "version": env!("CARGO_PKG_VERSION"),
            "daemon": "offline",
            "wayland_display": wayland_display,
            "niri_socket": niri_socket,
            "default_bar": BarEdge::default().as_str(),
            "default_style": VisualStyle::default().as_str(),
            "default_palette": DEFAULT_PALETTE,
        });
        println!("{offline}");
        return ExitCode::SUCCESS;
    }

    println!("Loom Shell Doctor (daemon offline)");
    println!("  version        : {}", env!("CARGO_PKG_VERSION"));
    println!("  wayland        : {wayland_display}");
    println!("  niri socket    : {niri_socket}");
    println!("  default bar    : {}", BarEdge::default());
    println!("  default style  : {}", VisualStyle::default());
    println!("  default palette: {DEFAULT_PALETTE}");
    ExitCode::SUCCESS
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.command {
        TopCommand::Run => {
            let bin = find_loom_shell_bin();
            match Command::new(&bin).status() {
                Ok(st) if st.success() => ExitCode::SUCCESS,
                Ok(st) => {
                    eprintln!("loom-shell exited with status {st}");
                    ExitCode::FAILURE
                }
                Err(err) => {
                    eprintln!("failed launching {}: {err}", bin.display());
                    ExitCode::FAILURE
                }
            }
        }
        TopCommand::Msg { action } => match build_msg_request(&action) {
            Ok(req) => match send_ipc(&req) {
                Ok(resp) => print_ipc_response(resp),
                Err(err) => {
                    eprintln!("{err}");
                    ExitCode::FAILURE
                }
            },
            Err(err) => {
                eprintln!("{err}");
                ExitCode::FAILURE
            }
        },
        TopCommand::Theme { name, mode } => {
            let parsed_mode = if let Some(raw) = mode.as_deref() {
                if let Some(m) = ThemeMode::parse(raw) {
                    Some(m)
                } else {
                    eprintln!("unknown theme mode `{raw}` (expected `dark` or `light`)");
                    return ExitCode::FAILURE;
                }
            } else {
                None
            };
            let req = IpcRequest::ApplyPalette {
                name: name.clone(),
                mode: parsed_mode,
            };
            if let Ok(resp) = send_ipc(&req) {
                print_ipc_response(resp)
            } else {
                let mut cfg = LoomConfig::load_or_default().unwrap_or_default();
                cfg.theme.theme.palette.clone_from(&name);
                if let Some(m) = parsed_mode {
                    cfg.theme.theme.mode = m;
                }
                let pal = Palette::load_by_name(&name);
                let scheme = pal.scheme(cfg.theme.theme.mode);
                let targets = TemplateTarget::parse_list(&cfg.theme.theme.templates.targets);
                let _ = sync_templates(scheme, cfg.theme.theme.mode, &targets);
                if let Err(err) = cfg.save() {
                    eprintln!("failed saving config: {err}");
                    return ExitCode::FAILURE;
                }
                println!("saved theme `{name}` ({})", cfg.theme.theme.mode);
                ExitCode::SUCCESS
            }
        }
        TopCommand::Style { style } => {
            let Some(st) = VisualStyle::parse(&style) else {
                eprintln!("unknown visual style `{style}`");
                return ExitCode::FAILURE;
            };
            if let Ok(resp) = send_ipc(&IpcRequest::SetStyle { style: st }) {
                print_ipc_response(resp)
            } else {
                let mut cfg = LoomConfig::load_or_default().unwrap_or_default();
                cfg.shell.shell.style = st;
                if let Err(err) = cfg.save() {
                    eprintln!("failed saving style: {err}");
                    return ExitCode::FAILURE;
                }
                println!("saved visual style `{st}`");
                ExitCode::SUCCESS
            }
        }
        TopCommand::Bar { action } => match action {
            BarCommand::Edge { edge } => {
                let Some(parsed) = BarEdge::parse(&edge) else {
                    eprintln!("unknown bar edge `{edge}` (expected top, bottom, left, right)");
                    return ExitCode::FAILURE;
                };
                if let Ok(resp) = send_ipc(&IpcRequest::SetBarEdge { edge: parsed }) {
                    print_ipc_response(resp)
                } else {
                    let mut cfg = LoomConfig::load_or_default().unwrap_or_default();
                    cfg.bar.primary.position = parsed;
                    if let Err(err) = cfg.save() {
                        eprintln!("failed saving bar edge: {err}");
                        return ExitCode::FAILURE;
                    }
                    println!("saved primary bar edge `{parsed}`");
                    ExitCode::SUCCESS
                }
            }
        },
        TopCommand::Wallpaper { action } => match action {
            WallpaperCommand::Craft { src_dir, out } => {
                let dest = out.unwrap_or_else(|| src_dir.join("Loom-Edition"));
                match craft_comic_editions(&src_dir, &dest) {
                    Ok(paths) => {
                        if paths.is_empty() {
                            println!(
                                "no matching landscape wallpapers found in {}",
                                src_dir.display()
                            );
                        } else {
                            println!(
                                "crafted {} Loom-Edition wallpapers in {}:",
                                paths.len(),
                                dest.display()
                            );
                            for p in paths {
                                println!("  {}", p.display());
                            }
                        }
                        ExitCode::SUCCESS
                    }
                    Err(err) => {
                        eprintln!("failed crafting comic wallpapers: {err}");
                        ExitCode::FAILURE
                    }
                }
            }
        },
        TopCommand::Hub { action } => match action {
            HubCommand::Check { dir } => match validate_plugin_dir(&dir) {
                Ok(manifest) => {
                    println!(
                        "valid plugin `{}` v{} ({:?})",
                        manifest.id, manifest.version, manifest.kind
                    );
                    ExitCode::SUCCESS
                }
                Err(err) => {
                    eprintln!("plugin validation failed: {err}");
                    ExitCode::FAILURE
                }
            },
            HubCommand::List => {
                let plugins_dir = LoomConfig::config_dir().join("plugins");
                let Ok(entries) = fs::read_dir(&plugins_dir) else {
                    println!("no plugins directory at {}", plugins_dir.display());
                    return ExitCode::SUCCESS;
                };
                let mut found = 0_usize;
                for entry in entries.flatten() {
                    let p = entry.path();
                    if p.is_dir() && p.join("plugin.toml").is_file() {
                        match validate_plugin_dir(&p) {
                            Ok(m) => {
                                println!("  {} v{} [{:?}]", m.id, m.version, m.kind);
                                found += 1;
                            }
                            Err(e) => {
                                println!("  {} (invalid: {e})", p.display());
                            }
                        }
                    }
                }
                if found == 0 {
                    println!("no plugins installed in {}", plugins_dir.display());
                }
                ExitCode::SUCCESS
            }
        },
        TopCommand::Doctor { mem, wayland, json } => run_doctor(mem, wayland, json),
    }
}

#[cfg(test)]
mod tests {
    use super::{build_msg_request, Cli, TopCommand, WallpaperCommand};
    use clap::Parser;
    use loom_core::ipc::{
        AudioCommand, BrightnessCommand, IpcRequest, MediaCommand, PanelKind, SessionCommand,
    };

    #[test]
    fn parses_all_keybind_ipc_commands() {
        let cases: &[(&[&str], IpcRequest)] = &[
            (
                &["loom", "msg", "panel-toggle", "launcher"],
                IpcRequest::PanelToggle {
                    panel: PanelKind::Launcher,
                },
            ),
            (
                &["loom", "msg", "panel-toggle", "control-center"],
                IpcRequest::PanelToggle {
                    panel: PanelKind::ControlCenter,
                },
            ),
            (
                &["loom", "msg", "settings-toggle"],
                IpcRequest::SettingsToggle,
            ),
            (
                &["loom", "msg", "panel-toggle", "wallpaper"],
                IpcRequest::PanelToggle {
                    panel: PanelKind::Wallpaper,
                },
            ),
            (
                &["loom", "msg", "session", "lock"],
                IpcRequest::Session {
                    action: SessionCommand::Lock,
                },
            ),
            (
                &["loom", "msg", "panel-toggle", "session"],
                IpcRequest::PanelToggle {
                    panel: PanelKind::Session,
                },
            ),
            (
                &["loom", "msg", "volume-up"],
                IpcRequest::Audio {
                    action: AudioCommand::VolumeUp,
                },
            ),
            (
                &["loom", "msg", "volume-down"],
                IpcRequest::Audio {
                    action: AudioCommand::VolumeDown,
                },
            ),
            (
                &["loom", "msg", "volume-mute"],
                IpcRequest::Audio {
                    action: AudioCommand::VolumeMute,
                },
            ),
            (
                &["loom", "msg", "mic-mute"],
                IpcRequest::Audio {
                    action: AudioCommand::MicMute,
                },
            ),
            (
                &["loom", "msg", "media", "next"],
                IpcRequest::Media {
                    action: MediaCommand::Next,
                },
            ),
            (
                &["loom", "msg", "media", "previous"],
                IpcRequest::Media {
                    action: MediaCommand::Previous,
                },
            ),
            (
                &["loom", "msg", "media", "play"],
                IpcRequest::Media {
                    action: MediaCommand::PlayPause,
                },
            ),
            (
                &["loom", "msg", "media", "stop"],
                IpcRequest::Media {
                    action: MediaCommand::Stop,
                },
            ),
            (
                &["loom", "msg", "brightness-up"],
                IpcRequest::Brightness {
                    action: BrightnessCommand::Up,
                },
            ),
            (
                &["loom", "msg", "brightness-down"],
                IpcRequest::Brightness {
                    action: BrightnessCommand::Down,
                },
            ),
            (
                &["loom", "msg", "night-light-toggle"],
                IpcRequest::NightLightToggle,
            ),
            (&["loom", "msg", "dnd-toggle"], IpcRequest::DndToggle),
            (&["loom", "msg", "reload"], IpcRequest::ReloadConfig),
            (&["loom", "msg", "quit"], IpcRequest::Quit),
        ];

        for (argv, expected) in cases {
            let cli = Cli::try_parse_from(*argv).expect("valid cli args");
            let TopCommand::Msg { action } = cli.command else {
                panic!("expected Msg command");
            };
            let req = build_msg_request(&action).expect("build request");
            assert_eq!(&req, expected);
        }
    }

    #[test]
    fn parses_wallpaper_craft_command() {
        let cli = Cli::try_parse_from([
            "loom",
            "wallpaper",
            "craft",
            "/tmp/wallpapers",
            "--out",
            "/tmp/out",
        ])
        .expect("parse wallpaper craft");
        match cli.command {
            TopCommand::Wallpaper {
                action: WallpaperCommand::Craft { src_dir, out },
            } => {
                assert_eq!(src_dir.to_string_lossy(), "/tmp/wallpapers");
                assert_eq!(out.expect("out dir").to_string_lossy(), "/tmp/out");
            }
            _ => panic!("expected Wallpaper Craft"),
        }
    }
}
