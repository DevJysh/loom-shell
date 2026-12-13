//! `loom-files` — Standalone pure-Rust Wayland file explorer and file picker.

use std::cell::RefCell;
use std::path::PathBuf;
use std::process::ExitCode;
use std::rc::Rc;

use clap::Parser;
use loom_core::config::LoomConfig;
use loom_core::palette::{Palette, PaletteScheme};
use loom_files::portal::{PickerMode, PickerResult};
use loom_files::ui::ExplorerState;
use loom_files::{ExplorerConfig, FileViewMode};
use loom_qs::wayland::{
    run_wayland_app, Keysym, RenderFrame, RuntimeEvent, WaylandApp, WaylandCtx, WindowSpec,
};

#[derive(Debug, Parser)]
#[command(
    name = "loom-files",
    version,
    about = "Pure-Rust comic Wayland file explorer for Loom Shell"
)]
struct Args {
    /// Directory to open on startup (defaults to $HOME).
    path: Option<PathBuf>,

    /// Initial view mode (grid, list, miller).
    #[arg(long, default_value = "grid")]
    view: String,

    /// Run as a native XDG file picker (open, open-multi, save, dir).
    #[arg(long)]
    picker: Option<String>,

    /// Open with dual split-pane view enabled.
    #[arg(long)]
    split: bool,
}

struct FilesWaylandApp {
    state: ExplorerState,
    scheme: PaletteScheme,
    picker_out: Rc<RefCell<Option<PickerResult>>>,
}

impl WaylandApp for FilesWaylandApp {
    fn on_event(&mut self, ctx: &mut WaylandCtx, event: RuntimeEvent) {
        match event {
            RuntimeEvent::Started => {
                ctx.ensure_window(
                    "files:main",
                    &WindowSpec {
                        title: self.state.picker.title().to_owned(),
                        app_id: "dev.loom.files".to_owned(),
                        width: 1080,
                        height: 680,
                        min_size: Some((720, 440)),
                    },
                );
            }
            RuntimeEvent::WindowClosed { .. } => {
                if self.state.picker.is_picker() && self.state.picker_result.is_none() {
                    *self.picker_out.borrow_mut() = Some(PickerResult {
                        uris: Vec::new(),
                        cancelled: true,
                    });
                }
                ctx.exit();
            }
            RuntimeEvent::Click {
                action: Some(act), ..
            } => {
                if self.state.handle_action(&act) {
                    (*self.picker_out.borrow_mut()).clone_from(&self.state.picker_result);
                    ctx.exit();
                } else {
                    ctx.mark_dirty("files:main");
                }
            }
            RuntimeEvent::Scroll { delta_y, .. } => {
                let step = if delta_y > 0.0 { 1 } else { -1 };
                self.state.current_tab_mut().move_selection(step);
                self.state.refresh_preview();
                ctx.mark_dirty("files:main");
            }
            RuntimeEvent::KeyPress {
                keysym,
                utf8,
                modifiers,
                ..
            } => {
                if keysym == Keysym::Escape {
                    if self.state.path_edit_active {
                        self.state.path_edit_active = false;
                    } else if self.state.current_tab().filter_focused {
                        let hidden = self.state.config.show_hidden;
                        let tab = self.state.current_tab_mut();
                        tab.filter_focused = false;
                        tab.filter.clear();
                        tab.refresh(hidden);
                    } else if self.state.picker.is_picker() {
                        *self.picker_out.borrow_mut() = Some(PickerResult {
                            uris: Vec::new(),
                            cancelled: true,
                        });
                        ctx.exit();
                        return;
                    } else {
                        ctx.exit();
                        return;
                    }
                    ctx.mark_dirty("files:main");
                    return;
                }

                if self.state.path_edit_active {
                    if keysym == Keysym::Return || keysym == Keysym::KP_Enter {
                        let target = PathBuf::from(self.state.path_input.trim());
                        if target.is_dir() {
                            let hidden = self.state.config.show_hidden;
                            self.state.current_tab_mut().navigate(target, hidden);
                            self.state.refresh_preview();
                        }
                        self.state.path_edit_active = false;
                    } else if keysym == Keysym::BackSpace {
                        self.state.path_input.pop();
                    } else if let Some(text) = utf8 {
                        if !modifiers.ctrl
                            && !modifiers.alt
                            && text.chars().all(|c| !c.is_control())
                        {
                            self.state.path_input.push_str(&text);
                        }
                    }
                    ctx.mark_dirty("files:main");
                    return;
                }

                if self.state.current_tab().filter_focused {
                    let hidden = self.state.config.show_hidden;
                    if keysym == Keysym::Return || keysym == Keysym::KP_Enter {
                        self.state.current_tab_mut().filter_focused = false;
                    } else if keysym == Keysym::BackSpace {
                        let tab = self.state.current_tab_mut();
                        tab.filter.pop();
                        tab.refresh(hidden);
                    } else if let Some(text) = utf8 {
                        if !modifiers.ctrl
                            && !modifiers.alt
                            && text.chars().all(|c| !c.is_control())
                        {
                            let tab = self.state.current_tab_mut();
                            tab.filter.push_str(&text);
                            tab.refresh(hidden);
                        }
                    }
                    self.state.refresh_preview();
                    ctx.mark_dirty("files:main");
                    return;
                }

                if modifiers.ctrl && keysym == Keysym::l {
                    self.state.path_input = self.state.current_tab().cwd.display().to_string();
                    self.state.path_edit_active = true;
                } else if modifiers.ctrl && keysym == Keysym::z {
                    self.state.undo();
                } else if modifiers.ctrl && keysym == Keysym::y {
                    self.state.redo();
                } else if modifiers.ctrl && keysym == Keysym::t {
                    self.state.open_new_tab();
                } else if modifiers.ctrl && keysym == Keysym::h {
                    self.state.config.show_hidden = !self.state.config.show_hidden;
                    self.state.reload_current();
                } else if keysym == Keysym::BackSpace {
                    let hidden = self.state.config.show_hidden;
                    self.state.current_tab_mut().go_up(hidden);
                    self.state.refresh_preview();
                } else if keysym == Keysym::Up || keysym == Keysym::k {
                    self.state.current_tab_mut().move_selection(-1);
                    self.state.refresh_preview();
                } else if keysym == Keysym::Down || keysym == Keysym::j {
                    self.state.current_tab_mut().move_selection(1);
                    self.state.refresh_preview();
                } else if keysym == Keysym::Return || keysym == Keysym::KP_Enter {
                    if self.state.activate_selected() {
                        (*self.picker_out.borrow_mut()).clone_from(&self.state.picker_result);
                        ctx.exit();
                        return;
                    }
                } else if keysym == Keysym::Delete {
                    self.state.trash_selected();
                } else if keysym == Keysym::F5 {
                    self.state.reload_current();
                } else if keysym == Keysym::slash {
                    self.state.current_tab_mut().filter_focused = true;
                }
                ctx.mark_dirty("files:main");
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
            tree: self.state.build_ui_tree(&self.scheme, width, height),
            animating: false,
        }
    }
}

fn main() -> ExitCode {
    let args = Args::parse();
    let Some(view) = FileViewMode::parse(&args.view) else {
        eprintln!("unknown view mode: {}", args.view);
        return ExitCode::FAILURE;
    };
    let picker = match args.picker.as_deref() {
        Some(raw) => {
            let Some(p) = PickerMode::parse(raw) else {
                eprintln!("unknown picker mode: {raw}");
                return ExitCode::FAILURE;
            };
            p
        }
        None => PickerMode::Explorer,
    };

    let cfg = LoomConfig::load_or_default().unwrap_or_default();
    let palette = Palette::load_by_name(&cfg.theme.theme.palette);
    let scheme = palette.scheme(cfg.theme.theme.mode).clone();

    let explorer_cfg = ExplorerConfig {
        initial_path: args
            .path
            .unwrap_or_else(|| dirs::home_dir().unwrap_or_else(|| PathBuf::from("."))),
        view,
        show_preview: true,
        show_hidden: false,
        split_view: args.split,
    };

    let state = ExplorerState::new(explorer_cfg, picker, cfg.shell.shell.budget);
    let picker_out = Rc::new(RefCell::new(None));
    let out_handle = Rc::clone(&picker_out);

    if let Err(err) = run_wayland_app(move |_ping, ctx| {
        ctx.set_font_families(
            &cfg.shell.shell.font_family,
            &cfg.shell.shell.display_font,
            &cfg.shell.shell.mono_font,
        );
        Box::new(FilesWaylandApp {
            state,
            scheme,
            picker_out: out_handle,
        })
    }) {
        eprintln!("loom-files failed: {err}");
        return ExitCode::FAILURE;
    }

    if let Some(res) = picker_out.borrow().as_ref() {
        if res.cancelled {
            return ExitCode::FAILURE;
        }
        for path in &res.uris {
            println!("{}", path.display());
        }
    }
    ExitCode::SUCCESS
}
