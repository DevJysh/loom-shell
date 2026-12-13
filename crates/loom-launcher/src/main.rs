//! `loom-launcher` — Standalone pure-Rust Wayland modal launcher and `dmenu` replacement.

use std::cell::RefCell;
use std::io::{self, BufRead, IsTerminal};
use std::process::ExitCode;
use std::rc::Rc;

use clap::Parser;
use loom_core::config::LoomConfig;
use loom_core::palette::{Palette, PaletteScheme};
use loom_core::spring::{Spring, SpringConfig};
use loom_launcher::{LauncherConfig, LauncherEngine, LauncherMode};
use loom_qs::wayland::{
    run_wayland_app, Anchor, KeyboardInteractivity, Keysym, Layer, LayerSpec, RenderFrame,
    RuntimeEvent, WaylandApp, WaylandCtx,
};

#[derive(Debug, Parser)]
#[command(
    name = "loom-launcher",
    version,
    about = "Pure-Rust comic application launcher for Loom Shell"
)]
struct Args {
    /// Initial launcher mode (drun, run, window, ssh, filebrowser, clipboard, calc, emoji, dmenu).
    #[arg(long, short, default_value = "drun")]
    mode: String,

    /// Read items from stdin and output the selected choice to stdout (rofi/dmenu compatible).
    #[arg(long)]
    dmenu: bool,

    /// Optional header prompt text.
    #[arg(long, short)]
    prompt: Option<String>,
}

struct StandaloneLauncherApp {
    engine: LauncherEngine,
    scheme: PaletteScheme,
    reveal: Spring,
    dmenu_choice: Rc<RefCell<Option<String>>>,
}

impl WaylandApp for StandaloneLauncherApp {
    fn on_event(&mut self, ctx: &mut WaylandCtx, event: RuntimeEvent) {
        match event {
            RuntimeEvent::Started => {
                ctx.ensure_layer(
                    "launcher",
                    LayerSpec {
                        namespace: "loom-launcher".to_owned(),
                        layer: Layer::Overlay,
                        anchor: Anchor::empty(),
                        width: 760,
                        height: 440,
                        exclusive_zone: -1,
                        margin: (0, 0, 0, 0),
                        keyboard: KeyboardInteractivity::Exclusive,
                        output_name: None,
                    },
                );
            }
            RuntimeEvent::Tick { dt_secs } => {
                self.reveal.step(dt_secs);
                ctx.mark_dirty("launcher");
            }
            RuntimeEvent::Click {
                action: Some(act), ..
            } => {
                if let Some(mode_str) = act.strip_prefix("launcher:mode:") {
                    if let Some(m) = LauncherMode::parse(mode_str) {
                        self.engine.set_mode(m);
                        ctx.mark_dirty("launcher");
                    }
                } else if let Some(idx_str) = act.strip_prefix("launcher:pick:") {
                    if let Ok(idx) = idx_str.parse::<usize>() {
                        let out = self.engine.activate(Some(idx));
                        *self.dmenu_choice.borrow_mut() = out;
                        ctx.exit();
                    }
                }
            }
            RuntimeEvent::KeyPress {
                keysym,
                utf8,
                modifiers,
                ..
            } => {
                if keysym == Keysym::Escape {
                    ctx.exit();
                } else if keysym == Keysym::Return || keysym == Keysym::KP_Enter {
                    let out = self.engine.activate(None);
                    *self.dmenu_choice.borrow_mut() = out;
                    ctx.exit();
                } else if keysym == Keysym::Up || (modifiers.ctrl && keysym == Keysym::k) {
                    self.engine.move_selection(-1);
                    ctx.mark_dirty("launcher");
                } else if keysym == Keysym::Down || (modifiers.ctrl && keysym == Keysym::j) {
                    self.engine.move_selection(1);
                    ctx.mark_dirty("launcher");
                } else if keysym == Keysym::Tab {
                    self.engine.cycle_mode(!modifiers.shift);
                    ctx.mark_dirty("launcher");
                } else if keysym == Keysym::ISO_Left_Tab {
                    self.engine.cycle_mode(false);
                    ctx.mark_dirty("launcher");
                } else if keysym == Keysym::BackSpace {
                    self.engine.pop_char();
                    ctx.mark_dirty("launcher");
                } else if let Some(text) = utf8 {
                    if !modifiers.ctrl && !modifiers.alt && text.chars().all(|c| !c.is_control()) {
                        self.engine.push_input(&text);
                        ctx.mark_dirty("launcher");
                    }
                }
            }
            _ => {}
        }
    }

    fn render_surface(
        &mut self,
        _ctx: &WaylandCtx,
        _key: &str,
        width: u32,
        height: u32,
    ) -> RenderFrame {
        RenderFrame {
            tree: self
                .engine
                .build_ui_tree(&self.scheme, width, height, self.reveal.value()),
            animating: !self.reveal.is_settled(),
        }
    }
}

fn main() -> ExitCode {
    let args = Args::parse();
    let mode = if args.dmenu {
        LauncherMode::Dmenu
    } else if let Some(m) = LauncherMode::parse(&args.mode) {
        m
    } else {
        eprintln!("unknown launcher mode: {}", args.mode);
        return ExitCode::FAILURE;
    };

    let cfg = LoomConfig::load_or_default().unwrap_or_default();
    let palette = Palette::load_by_name(&cfg.theme.theme.palette);
    let scheme = palette.scheme(cfg.theme.theme.mode).clone();

    let mut engine = LauncherEngine::new(LauncherConfig {
        mode,
        prompt: args.prompt,
        ..LauncherConfig::default()
    });

    if mode == LauncherMode::Dmenu && !io::stdin().is_terminal() {
        let stdin = io::stdin();
        engine.dmenu_lines = stdin
            .lock()
            .lines()
            .map_while(Result::ok)
            .filter(|l| !l.is_empty())
            .collect();
        engine.recompute();
    }

    let dmenu_choice = Rc::new(RefCell::new(None));
    let choice_handle = Rc::clone(&dmenu_choice);

    let mut spring = Spring::new(0.82, SpringConfig::from_preset(cfg.shell.motion.preset));
    spring.set_target(1.0);

    if let Err(err) = run_wayland_app(move |_ping, ctx| {
        ctx.set_font_families(
            &cfg.shell.shell.font_family,
            &cfg.shell.shell.display_font,
            &cfg.shell.shell.mono_font,
        );
        Box::new(StandaloneLauncherApp {
            engine,
            scheme,
            reveal: spring,
            dmenu_choice: choice_handle,
        })
    }) {
        eprintln!("loom-launcher failed: {err}");
        return ExitCode::FAILURE;
    }

    if let Some(selected) = dmenu_choice.borrow().as_deref() {
        println!("{selected}");
    }
    ExitCode::SUCCESS
}
