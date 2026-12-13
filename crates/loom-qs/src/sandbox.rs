//! Sandboxed Luau (`mlua`) plugin host enforcing heap budgets and frame execution time limits.

use std::path::Path;
use std::time::{Duration, Instant};

use loom_core::palette::PaletteScheme;
use loom_core::MemoryBudget;
use loom_hub_schema::{validate_plugin_dir, PluginManifest};
use mlua::{Lua, LuaOptions, StdLib, Table, Value, VmState};

use crate::arena::{Direction, NodeId, NodeStyle, UiTree, WidgetContent};

/// Maximum per-frame script execution budget (`2 ms`).
pub const MAX_PLUGIN_FRAME_TIME: Duration = Duration::from_millis(2);

/// Read-only context exposed as the global `loom` table inside sandboxed Luau widgets.
#[derive(Debug, Clone)]
pub struct PluginContext {
    /// Formatted current clock string.
    pub time: String,
    /// Formatted current date string.
    pub date: String,
    /// Active Niri workspace display label.
    pub workspace: String,
    /// CPU usage percentage (`0..=100`).
    pub cpu_percent: f32,
    /// Used memory percentage (`0..=100`).
    pub memory_percent: f32,
    /// Active media track title.
    pub media_title: String,
    /// Active media artist string.
    pub media_artist: String,
    /// Primary palette accent hex.
    pub primary_hex: String,
    /// Secondary filigree gold hex.
    pub secondary_hex: String,
    /// Primary surface text hex.
    pub on_surface_hex: String,
}

impl Default for PluginContext {
    fn default() -> Self {
        Self {
            time: "00:00".to_owned(),
            date: "MON, 01 JAN".to_owned(),
            workspace: "1".to_owned(),
            cpu_percent: 0.0,
            memory_percent: 0.0,
            media_title: String::new(),
            media_artist: String::new(),
            primary_hex: "#93C9F5".to_owned(),
            secondary_hex: "#DFC180".to_owned(),
            on_surface_hex: "#EEF4FA".to_owned(),
        }
    }
}

/// Lifecycle state of an isolated Luau plugin instance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PluginStatus {
    /// Plugin is executing normally within budgets.
    Active,
    /// Plugin exceeded its heap/time budget or raised a runtime error and was safely suspended.
    Suspended(String),
}

/// Isolated Luau VM hosting one Loom Hub plugin.
pub struct SandboxedPlugin {
    /// Validated manifest.
    pub manifest: PluginManifest,
    /// Current health state.
    pub status: PluginStatus,
    lua: Lua,
    source: String,
}

impl SandboxedPlugin {
    /// Loads and validates a plugin directory into a strictly sandboxed Luau VM.
    ///
    /// # Errors
    ///
    /// Returns a human-readable error string if validation, script reading, or VM setup fails.
    pub fn load_from_dir(dir: &Path, budget: MemoryBudget) -> Result<Self, String> {
        let manifest = validate_plugin_dir(dir).map_err(|e| e.to_string())?;
        let source = std::fs::read_to_string(dir.join(&manifest.entry))
            .map_err(|e| format!("failed to read `{}`: {e}", manifest.entry))?;
        Self::from_source(manifest, source, budget)
    }

    /// Instantiates a sandboxed Luau plugin directly from manifest + source string.
    ///
    /// # Errors
    ///
    /// Returns a human-readable error string if Luau VM creation or memory limit configuration
    /// fails.
    pub fn from_source(
        manifest: PluginManifest,
        source: String,
        budget: MemoryBudget,
    ) -> Result<Self, String> {
        let stdlib = StdLib::STRING | StdLib::TABLE | StdLib::MATH | StdLib::UTF8 | StdLib::BIT;
        let lua = Lua::new_with(stdlib, LuaOptions::default())
            .map_err(|e| format!("failed to initialize Luau VM: {e}"))?;
        lua.set_memory_limit(budget.plugin_heap_bytes)
            .map_err(|e| format!("failed to set plugin memory limit: {e}"))?;

        Ok(Self {
            manifest,
            status: PluginStatus::Active,
            lua,
            source,
        })
    }

    /// Evaluates the plugin script against `ctx` and populates a [`UiTree`] node inside `target_tree`.
    pub fn render_into(
        &mut self,
        ctx: &PluginContext,
        scheme: &PaletteScheme,
        target_tree: &mut UiTree,
        width: f32,
        height: f32,
    ) -> Option<NodeId> {
        if matches!(self.status, PluginStatus::Suspended(_)) {
            return None;
        }

        let start = Instant::now();
        self.lua.set_interrupt(move |_| {
            if start.elapsed() > MAX_PLUGIN_FRAME_TIME {
                Err(mlua::Error::RuntimeError(
                    "plugin exceeded 2ms frame execution budget".to_owned(),
                ))
            } else {
                Ok(VmState::Continue)
            }
        });

        let eval_result: mlua::Result<Table> = (|| {
            let loom_tbl = self.lua.create_table()?;
            loom_tbl.set("time", ctx.time.as_str())?;
            loom_tbl.set("date", ctx.date.as_str())?;
            loom_tbl.set("workspace", ctx.workspace.as_str())?;
            loom_tbl.set("cpu", f64::from(ctx.cpu_percent))?;
            loom_tbl.set("memory", f64::from(ctx.memory_percent))?;
            loom_tbl.set("mediaTitle", ctx.media_title.as_str())?;
            loom_tbl.set("mediaArtist", ctx.media_artist.as_str())?;
            loom_tbl.set("primary", ctx.primary_hex.as_str())?;
            loom_tbl.set("secondary", ctx.secondary_hex.as_str())?;
            loom_tbl.set("onSurface", ctx.on_surface_hex.as_str())?;
            self.lua.globals().set("loom", loom_tbl)?;

            let ui_tbl = build_ui_api(&self.lua)?;
            self.lua.globals().set("ui", ui_tbl)?;

            let val: Value = self.lua.load(&self.source).eval()?;
            match val {
                Value::Table(tbl) => Ok(tbl),
                Value::Function(func) => func.call::<Table>(()),
                _ => Err(mlua::Error::RuntimeError(
                    "plugin must return a ui node table or render function".to_owned(),
                )),
            }
        })();

        self.lua.remove_interrupt();

        match eval_result {
            Ok(root_tbl) => Some(table_to_ui_node(
                &root_tbl,
                scheme,
                target_tree,
                Some(width),
                Some(height),
            )),
            Err(err) => {
                self.status = PluginStatus::Suspended(err.to_string());
                None
            }
        }
    }
}

/// Collection of sandboxed Hub plugins loaded from `~/.config/loom/plugins/`.
#[derive(Default)]
pub struct PluginHost {
    /// Loaded plugin instances.
    pub plugins: Vec<SandboxedPlugin>,
    budget: MemoryBudget,
}

impl PluginHost {
    /// Creates a plugin host enforcing `budget`.
    #[must_use]
    pub fn new(budget: MemoryBudget) -> Self {
        Self {
            plugins: Vec::new(),
            budget,
        }
    }

    /// Scans `plugins_dir` and reloads every valid plugin directory cleanly.
    pub fn reload_from_dir(&mut self, plugins_dir: &Path) {
        self.plugins.clear();
        let Ok(entries) = std::fs::read_dir(plugins_dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() && path.join("plugin.toml").is_file() {
                if let Ok(plugin) = SandboxedPlugin::load_from_dir(&path, self.budget) {
                    self.plugins.push(plugin);
                }
            }
        }
    }

    /// Number of currently healthy active plugins.
    #[must_use]
    pub fn active_count(&self) -> usize {
        self.plugins
            .iter()
            .filter(|p| p.status == PluginStatus::Active)
            .count()
    }
}

fn build_ui_api(lua: &Lua) -> mlua::Result<Table> {
    let ui = lua.create_table()?;
    for kind in ["column", "row", "panel", "capsule"] {
        let kind_owned = kind.to_owned();
        let ctor =
            lua.create_function(move |l, (opts, children): (Option<Table>, Option<Table>)| {
                let node = l.create_table()?;
                node.set("kind", kind_owned.as_str())?;
                if let Some(o) = opts {
                    node.set("opts", o)?;
                }
                if let Some(c) = children {
                    node.set("children", c)?;
                }
                Ok(node)
            })?;
        ui.set(kind, ctor)?;
    }

    let label_fn = lua.create_function(|l, opts: Table| {
        let node = l.create_table()?;
        node.set("kind", "label")?;
        node.set("opts", opts)?;
        Ok(node)
    })?;
    ui.set("label", label_fn)?;

    let prog_fn = lua.create_function(|l, opts: Table| {
        let node = l.create_table()?;
        node.set("kind", "progress")?;
        node.set("opts", opts)?;
        Ok(node)
    })?;
    ui.set("progress", prog_fn)?;

    Ok(ui)
}

#[allow(clippy::cast_possible_truncation)]
fn table_to_ui_node(
    tbl: &Table,
    scheme: &PaletteScheme,
    tree: &mut UiTree,
    force_w: Option<f32>,
    force_h: Option<f32>,
) -> NodeId {
    let kind: String = tbl.get("kind").unwrap_or_else(|_| "column".to_owned());
    let opts: Option<Table> = tbl.get("opts").ok();

    let mut style = NodeStyle {
        width: force_w,
        height: force_h,
        direction: match kind.as_str() {
            "row" | "capsule" => Direction::Row,
            _ => Direction::Column,
        },
        ..NodeStyle::default()
    };

    if let Some(ref o) = opts {
        if let Ok(gap) = o.get::<f32>("gap") {
            style.gap = gap;
        }
        if let Ok(pad) = o.get::<f32>("padding") {
            style.padding_x = pad;
            style.padding_y = pad;
        }
        if let Ok(px) = o.get::<f32>("paddingH") {
            style.padding_x = px;
        }
        if let Ok(py) = o.get::<f32>("paddingV") {
            style.padding_y = py;
        }
        if let Ok(r) = o.get::<f32>("radius") {
            style.radius = r;
        }
        if let Ok(bw) = o.get::<f32>("borderWidth") {
            style.border_width = bw;
        }
        if let Ok(hex) = o.get::<String>("fill") {
            style.bg = Some(scheme.color(&hex));
        }
        if let Ok(hex) = o.get::<String>("border") {
            style.border = Some(scheme.color(&hex));
            if style.border_width == 0.0 {
                style.border_width = 2.0;
            }
        }
        if matches!(kind.as_str(), "panel" | "capsule") && style.bg.is_none() {
            style.bg = Some(scheme.color(&scheme.surface));
            style.border = Some(scheme.color(&scheme.outline));
            style.border_width = 2.0;
            style.radius = 4.0;
        }
    }

    let content = match kind.as_str() {
        "label" => {
            let text = opts
                .as_ref()
                .and_then(|o| o.get::<String>("text").ok())
                .unwrap_or_default();
            let size = opts
                .as_ref()
                .and_then(|o| o.get::<f32>("fontSize").ok())
                .unwrap_or(13.0);
            let color = opts
                .as_ref()
                .and_then(|o| o.get::<String>("color").ok())
                .map_or_else(|| scheme.color(&scheme.on_surface), |h| scheme.color(&h));
            let bold = opts
                .as_ref()
                .and_then(|o| o.get::<bool>("bold").ok())
                .unwrap_or(false);
            let mono = opts
                .as_ref()
                .and_then(|o| o.get::<bool>("mono").ok())
                .unwrap_or(false);
            WidgetContent::Text {
                text,
                size,
                color,
                bold,
                mono,
                display: false,
                align_center: false,
            }
        }
        "progress" => {
            let fraction = opts
                .as_ref()
                .and_then(|o| o.get::<f32>("value").ok())
                .unwrap_or(0.5);
            let fill = opts
                .as_ref()
                .and_then(|o| o.get::<String>("color").ok())
                .map_or_else(|| scheme.color(&scheme.primary), |h| scheme.color(&h));
            WidgetContent::Progress {
                fraction,
                fill,
                track: scheme.color(&scheme.surface_container_highest),
                radius: 2.0,
            }
        }
        _ => WidgetContent::Container,
    };

    let node_id = tree.add_node(style, content, None);
    if let Ok(children) = tbl.get::<Table>("children") {
        for child_tbl in children.sequence_values::<Table>().flatten() {
            let child_id = table_to_ui_node(&child_tbl, scheme, tree, None, None);
            tree.append_child(node_id, child_id);
        }
    }
    node_id
}

#[cfg(test)]
mod tests {
    use super::{PluginContext, PluginStatus, SandboxedPlugin};
    use crate::arena::UiTree;
    use loom_core::palette::Palette;
    use loom_core::{MemoryBudget, ThemeMode};
    use loom_hub_schema::{PluginKind, PluginManifest};

    fn test_manifest() -> PluginManifest {
        PluginManifest {
            id: "test/widget".to_owned(),
            version: "0.1.0".to_owned(),
            kind: PluginKind::DesktopWidget,
            entry: "main.luau".to_owned(),
            description: String::new(),
            author: String::new(),
            sha256: None,
            capabilities: Vec::new(),
        }
    }

    #[test]
    fn renders_valid_luau_widget_and_catches_memory_bomb() {
        let script = r#"
return ui.panel({ padding = 10, gap = 6 }, {
    ui.label({ text = "TIME " .. loom.time, fontSize = 14, bold = true }),
    ui.progress({ value = 0.65 })
})
"#;
        let mut plugin = SandboxedPlugin::from_source(
            test_manifest(),
            script.to_owned(),
            MemoryBudget::default(),
        )
        .expect("sandbox init");
        let palette = Palette::anastasya();
        let scheme = palette.scheme(ThemeMode::Dark);
        let mut tree = UiTree::new();
        let node = plugin.render_into(&PluginContext::default(), scheme, &mut tree, 200.0, 100.0);
        assert!(node.is_some());
        assert_eq!(plugin.status, PluginStatus::Active);

        let bomb = r#"
local t = {}
while true do
    table.insert(t, string.rep("x", 65536))
end
"#;
        let small_budget = MemoryBudget {
            texture_cache_bytes: 1024,
            plugin_heap_bytes: 512 * 1024,
        };
        let mut evil = SandboxedPlugin::from_source(test_manifest(), bomb.to_owned(), small_budget)
            .expect("sandbox init");
        let mut evil_tree = UiTree::new();
        let out = evil.render_into(
            &PluginContext::default(),
            scheme,
            &mut evil_tree,
            200.0,
            100.0,
        );
        assert!(out.is_none());
        assert!(matches!(evil.status, PluginStatus::Suspended(_)));
    }
}
