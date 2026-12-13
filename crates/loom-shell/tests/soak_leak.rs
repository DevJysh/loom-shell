//! Integration soak tests verifying bounded memory, zero leaked nodes/slots, and stable
//! resource usage across sustained UI, cache, Luau sandbox, launcher, and explorer churn.

use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use loom_core::cache::ByteLruCache;
use loom_core::palette::Palette;
use loom_core::spring::{Spring, SpringConfig};
use loom_core::MemoryBudget;
use loom_files::portal::PickerMode;
use loom_files::ui::ExplorerState;
use loom_files::ExplorerConfig;
use loom_launcher::{LauncherConfig, LauncherEngine, LauncherMode};
use loom_qs::arena::{Direction, Justify, NodeStyle, UiTree, VectorIcon, WidgetContent};
use loom_qs::comic::ComicCanvas;
use loom_qs::layout::compute_layout;
use loom_qs::sandbox::{PluginContext, PluginHost};

fn read_vm_rss_kib() -> u64 {
    let Ok(status) = fs::read_to_string("/proc/self/status") else {
        return 0;
    };
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmRSS:") {
            return rest
                .split_whitespace()
                .next()
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(0);
        }
    }
    0
}

fn build_sample_comic_panel(scheme: &loom_core::palette::PaletteScheme, i: usize) -> UiTree {
    let mut tree = UiTree::new();
    let card = tree.add_node(
        NodeStyle {
            width: Some(520.0),
            height: Some(260.0),
            direction: Direction::Column,
            padding_x: 14.0,
            padding_y: 12.0,
            gap: 8.0,
            bg: Some(scheme.color(&scheme.surface)),
            border: Some(scheme.color(&scheme.primary)),
            border_width: 2.0,
            radius: 4.0,
            shadow: Some((4.0, 4.0, scheme.color(&scheme.shadow))),
            paper_grain: 0.04,
            halftone: 0.03,
            ..NodeStyle::default()
        },
        WidgetContent::Container,
        None,
    );

    let header = tree.add_node(
        NodeStyle {
            width: Some(492.0),
            direction: Direction::Row,
            justify: Justify::SpaceBetween,
            align_center: true,
            ..NodeStyle::default()
        },
        WidgetContent::Container,
        None,
    );
    let icon = tree.add_node(
        NodeStyle {
            width: Some(18.0),
            height: Some(18.0),
            ..NodeStyle::default()
        },
        WidgetContent::Icon {
            icon: VectorIcon::Snowflake,
            size: 18.0,
            color: scheme.color(&scheme.primary),
        },
        None,
    );
    let title = tree.add_node(
        NodeStyle::default(),
        WidgetContent::Text {
            text: format!("CYCLE #{i}"),
            size: 14.0,
            color: scheme.color(&scheme.on_surface),
            bold: true,
            mono: true,
            display: false,
            align_center: false,
        },
        Some("panel:close".to_owned()),
    );
    let prog = tree.add_node(
        NodeStyle {
            width: Some(492.0),
            height: Some(10.0),
            ..NodeStyle::default()
        },
        WidgetContent::Progress {
            #[allow(clippy::cast_precision_loss)]
            fraction: ((i % 100) as f32) / 100.0,
            fill: scheme.color(&scheme.primary),
            track: scheme.color(&scheme.surface_container_highest),
            radius: 3.0,
        },
        None,
    );
    let spark = tree.add_node(
        NodeStyle {
            width: Some(492.0),
            height: Some(42.0),
            ..NodeStyle::default()
        },
        WidgetContent::Sparkline {
            samples: vec![0.1, 0.3, 0.6, 0.4, 0.8, 0.5, 0.25],
            stroke: scheme.color(&scheme.secondary),
        },
        None,
    );

    tree.append_child(header, icon);
    tree.append_child(header, title);
    tree.append_child(card, header);
    tree.append_child(card, prog);
    tree.append_child(card, spark);
    tree.set_root(card);
    tree
}

#[test]
fn soak_ui_arena_and_layout_1000_cycles() {
    let scheme = Palette::anastasya().dark;
    let mut canvas = ComicCanvas::default();
    let mut baseline_nodes = None;

    for i in 0..1000_usize {
        let tree = build_sample_comic_panel(&scheme, i);
        if let Some(expected) = baseline_nodes {
            assert_eq!(tree.node_count(), expected);
        } else {
            baseline_nodes = Some(tree.node_count());
        }
        let layout = compute_layout(&tree, 540.0, 280.0);
        assert!(
            !layout.hit_boxes.is_empty(),
            "hit_boxes should not be empty"
        );
        let pixmap = canvas.render_tree(&tree, &layout.rects, 540, 280, 1.0);
        assert_eq!(pixmap.width(), 540);
        assert_eq!(pixmap.height(), 280);
    }
}

#[test]
fn soak_byte_lru_cache_500_thrash_cycles() {
    const MAX_BYTES: usize = 1024 * 1024;
    let mut cache: ByteLruCache<usize, Vec<u8>> = ByteLruCache::new(MAX_BYTES);

    for i in 0..500_usize {
        let payload = vec![u8::try_from(i & 0xFF).unwrap_or(0); 32 * 1024];
        let len = payload.len();
        cache.insert(i, payload, len);
        let stats = cache.stats();
        assert!(
            stats.used_bytes <= stats.max_bytes,
            "cache exceeded hard cap: {} > {}",
            stats.used_bytes,
            stats.max_bytes
        );
    }

    cache.clear();
    let cleared = cache.stats();
    assert_eq!(cleared.used_bytes, 0);
    assert_eq!(cleared.entries, 0);
}

#[test]
fn soak_luau_sandbox_200_reloads() {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let tmp_root = PathBuf::from(format!("/tmp/loom-soak-luau-{nonce}"));
    let plugin_dir = tmp_root.join("sample-clock");
    fs::create_dir_all(&plugin_dir).expect("create temp plugin dir");

    fs::write(
        plugin_dir.join("plugin.toml"),
        r#"id = "soak/clock"
version = "1.0.0"
kind = "desktop-widget"
entry = "main.luau"
description = "Soak widget"
author = "LoomTest"
"#,
    )
    .expect("write plugin.toml");

    fs::write(
        plugin_dir.join("main.luau"),
        r#"
return ui.column({ padding = 8, gap = 4 }, {
    ui.label({ text = "TIME " .. loom.time, size = 14, color = loom.primary }),
    ui.progress({ value = 0.5 })
})
"#,
    )
    .expect("write main.luau");

    let scheme = Palette::anastasya().dark;
    let ctx = PluginContext::default();
    let mut host = PluginHost::new(MemoryBudget::default());

    for _ in 0..200_usize {
        host.reload_from_dir(&tmp_root);
        assert_eq!(host.active_count(), 1);
        let mut tree = UiTree::new();
        for plugin in &mut host.plugins {
            let node = plugin.render_into(&ctx, &scheme, &mut tree, 220.0, 96.0);
            assert!(node.is_some());
        }
        assert!(tree.node_count() >= 3);
    }

    let _ = fs::remove_dir_all(&tmp_root);
}

#[test]
fn soak_springs_launcher_and_explorer_200_cycles() {
    let rss_before = read_vm_rss_kib();
    let scheme = Palette::anastasya().dark;
    let mut spring = Spring::new(
        0.0,
        SpringConfig::from_preset(loom_core::spring::MotionPreset::Calm),
    );
    let mut launcher = LauncherEngine::new(LauncherConfig::default());
    let mut explorer = ExplorerState::new(
        ExplorerConfig::default(),
        PickerMode::Explorer,
        MemoryBudget::default(),
    );

    for i in 0..200_usize {
        spring.snap(0.0);
        spring.set_target(1.0);
        for _ in 0..35 {
            spring.step(1.0 / 60.0);
        }
        assert!(spring.value() > 0.85);

        launcher.set_mode(if i % 2 == 0 {
            LauncherMode::Calc
        } else {
            LauncherMode::Emoji
        });
        launcher.reset_query();
        launcher.push_input(if i % 2 == 0 { "21 * 2" } else { "snow" });
        let l_tree = launcher.build_ui_tree(&scheme, 760, 440, 1.0);
        assert!(l_tree.node_count() > 2);

        explorer.current_tab_mut().move_selection(1);
        let f_tree = explorer.build_ui_tree(&scheme, 960, 620);
        assert!(f_tree.node_count() > 4);
    }

    let rss_after = read_vm_rss_kib();
    if rss_before > 0 && rss_after > 0 {
        let delta_kib = rss_after.saturating_sub(rss_before);
        assert!(
            delta_kib < 64 * 1024,
            "RSS grew unexpectedly across 200 soak cycles: +{delta_kib} KiB"
        );
    }
}
