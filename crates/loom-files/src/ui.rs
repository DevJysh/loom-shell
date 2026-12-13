//! Comic-editorial UI state, split-pane tabs, breadcrumbs, and `UiTree` builder for `loom-files`.

#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]

use std::path::PathBuf;
use std::sync::Arc;
use std::time::UNIX_EPOCH;

use chrono::{DateTime, Local};
use loom_core::palette::PaletteScheme;
use loom_core::MemoryBudget;
use loom_qs::arena::{Direction, Justify, NodeId, NodeStyle, UiTree, VectorIcon, WidgetContent};

use crate::fs_ops::{
    discover_places, extract_archive, format_bytes, list_directory, move_to_trash,
    recursive_search, FileEntry, PlaceItem, SortKey, UndoStack,
};
use crate::portal::{PickerMode, PickerResult};
use crate::thumbs::{PreviewContent, PreviewStore};
use crate::{ExplorerConfig, FileViewMode};

/// Single navigation tab inside `loom-files`.
#[derive(Debug, Clone)]
pub struct ExplorerTab {
    /// Tab title derived from folder name.
    pub title: String,
    /// Current directory path.
    pub cwd: PathBuf,
    /// Back navigation stack.
    pub back_stack: Vec<PathBuf>,
    /// Forward navigation stack.
    pub forward_stack: Vec<PathBuf>,
    /// Listed entries in `cwd` (or recursive search results when `recursive_mode` is true).
    pub entries: Vec<FileEntry>,
    /// Parent directory entries used for `MillerColumns` left column.
    pub parent_entries: Vec<FileEntry>,
    /// Highlighted item index.
    pub selected: usize,
    /// First visible row/card offset.
    pub scroll_offset: usize,
    /// Active live filter / search text.
    pub filter: String,
    /// True when typing into `filter`.
    pub filter_focused: bool,
    /// Sort column.
    pub sort_key: SortKey,
    /// Sort direction.
    pub ascending: bool,
    /// Recursive filename search active flag.
    pub recursive_search: bool,
}

impl ExplorerTab {
    /// Initializes a tab rooted at `path`.
    #[must_use]
    pub fn new(path: PathBuf, show_hidden: bool) -> Self {
        let abs = std::fs::canonicalize(&path).unwrap_or(path);
        let mut tab = Self {
            title: folder_title(&abs),
            cwd: abs,
            back_stack: Vec::new(),
            forward_stack: Vec::new(),
            entries: Vec::new(),
            parent_entries: Vec::new(),
            selected: 0,
            scroll_offset: 0,
            filter: String::new(),
            filter_focused: false,
            sort_key: SortKey::Name,
            ascending: true,
            recursive_search: false,
        };
        tab.refresh(show_hidden);
        tab
    }

    /// Re-reads `cwd` entries and parent entries.
    pub fn refresh(&mut self, show_hidden: bool) {
        self.title = folder_title(&self.cwd);
        self.entries = if self.recursive_search && !self.filter.trim().is_empty() {
            recursive_search(&self.cwd, &self.filter, show_hidden, 120)
        } else {
            list_directory(
                &self.cwd,
                show_hidden,
                self.sort_key,
                self.ascending,
                &self.filter,
            )
        };
        self.parent_entries = self.cwd.parent().map_or_else(Vec::new, |p| {
            list_directory(p, show_hidden, SortKey::Name, true, "")
        });
        if self.selected >= self.entries.len() {
            self.selected = 0;
        }
    }

    /// Navigates into `target`, pushing current directory to `back_stack`.
    pub fn navigate(&mut self, target: PathBuf, show_hidden: bool) {
        let abs = std::fs::canonicalize(&target).unwrap_or(target);
        if abs == self.cwd {
            self.refresh(show_hidden);
            return;
        }
        self.back_stack.push(self.cwd.clone());
        self.forward_stack.clear();
        self.cwd = abs;
        self.selected = 0;
        self.scroll_offset = 0;
        self.filter.clear();
        self.recursive_search = false;
        self.refresh(show_hidden);
    }

    /// Navigates backward in tab history.
    pub fn go_back(&mut self, show_hidden: bool) {
        if let Some(prev) = self.back_stack.pop() {
            self.forward_stack.push(self.cwd.clone());
            self.cwd = prev;
            self.selected = 0;
            self.scroll_offset = 0;
            self.refresh(show_hidden);
        }
    }

    /// Navigates upward to parent directory.
    pub fn go_up(&mut self, show_hidden: bool) {
        if let Some(parent) = self.cwd.parent().map(PathBuf::from) {
            self.navigate(parent, show_hidden);
        }
    }

    /// Moves active selection cursor safely within `entries`.
    pub fn move_selection(&mut self, delta: isize) {
        if self.entries.is_empty() {
            self.selected = 0;
            return;
        }
        let max_idx = self.entries.len() - 1;
        let next = (self.selected as isize + delta).clamp(0, max_idx as isize) as usize;
        self.selected = next;
        let window = 12_usize;
        if self.selected < self.scroll_offset {
            self.scroll_offset = self.selected;
        } else if self.selected >= self.scroll_offset + window {
            self.scroll_offset = self.selected + 1 - window;
        }
    }

    /// Returns currently highlighted entry, if any.
    #[must_use]
    pub fn selected_entry(&self) -> Option<&FileEntry> {
        self.entries.get(self.selected)
    }
}

/// Complete interactive state for the `loom-files` explorer window.
pub struct ExplorerState {
    /// Core window configuration.
    pub config: ExplorerConfig,
    /// Optional XDG file picker mode.
    pub picker: PickerMode,
    /// Final picker result when user confirms or cancels.
    pub picker_result: Option<PickerResult>,
    /// Open explorer tabs (`active_tab` indexes into this vec).
    pub tabs: Vec<ExplorerTab>,
    /// Currently focused tab index.
    pub active_tab: usize,
    /// Places & mounted drives shown in sidebar.
    pub places: Vec<PlaceItem>,
    /// Undo/redo command history.
    pub undo_stack: UndoStack,
    /// Bounded preview & `FreeDesktop` thumbnail cache.
    pub previews: PreviewStore,
    /// Cached rich preview for the active selection.
    pub active_preview: PreviewContent,
    /// Path of entry currently cached in `active_preview`.
    preview_for_path: Option<PathBuf>,
    /// Transient status banner message.
    pub status_message: String,
    /// Whether user is typing an inline path override (`Ctrl+L`).
    pub path_edit_active: bool,
    /// Editable path buffer when `path_edit_active` is true.
    pub path_input: String,
}

impl ExplorerState {
    /// Initializes an explorer session from `config` and `picker` mode.
    #[must_use]
    pub fn new(config: ExplorerConfig, picker: PickerMode, budget: MemoryBudget) -> Self {
        let initial = ExplorerTab::new(config.initial_path.clone(), config.show_hidden);
        let mut state = Self {
            config,
            picker,
            picker_result: None,
            tabs: vec![initial],
            active_tab: 0,
            places: discover_places(),
            undo_stack: UndoStack::new(),
            previews: PreviewStore::new(budget),
            active_preview: PreviewContent::Metadata,
            preview_for_path: None,
            status_message: "Ready".to_owned(),
            path_edit_active: false,
            path_input: String::new(),
        };
        state.refresh_preview();
        state
    }

    /// Borrows the currently active tab.
    #[must_use]
    pub fn current_tab(&self) -> &ExplorerTab {
        &self.tabs[self.active_tab]
    }

    /// Mutably borrows the currently active tab.
    pub fn current_tab_mut(&mut self) -> &mut ExplorerTab {
        &mut self.tabs[self.active_tab]
    }

    /// Updates cached preview payload if the active selection changed.
    pub fn refresh_preview(&mut self) {
        if !self.config.show_preview {
            return;
        }
        let selected = self.current_tab().selected_entry().cloned();
        if let Some(entry) = selected {
            if self.preview_for_path.as_ref() != Some(&entry.path) {
                self.active_preview = self.previews.load_preview(&entry);
                self.preview_for_path = Some(entry.path);
            }
        } else {
            self.active_preview = PreviewContent::Metadata;
            self.preview_for_path = None;
        }
    }

    /// Refreshes active tab entries and sidebar mounts.
    pub fn reload_current(&mut self) {
        let show_hidden = self.config.show_hidden;
        self.places = discover_places();
        self.current_tab_mut().refresh(show_hidden);
        self.preview_for_path = None;
        self.refresh_preview();
    }

    /// Opens a new tab cloned at the current directory (used for split view or tabs).
    pub fn open_new_tab(&mut self) {
        let cwd = self.current_tab().cwd.clone();
        let tab = ExplorerTab::new(cwd, self.config.show_hidden);
        self.tabs.push(tab);
        self.active_tab = self.tabs.len() - 1;
        self.refresh_preview();
    }

    /// Closes tab `idx`, keeping at least one tab open.
    pub fn close_tab(&mut self, idx: usize) {
        if self.tabs.len() <= 1 || idx >= self.tabs.len() {
            return;
        }
        self.tabs.remove(idx);
        if self.active_tab >= self.tabs.len() {
            self.active_tab = self.tabs.len() - 1;
        }
        self.refresh_preview();
    }

    /// Activates the highlighted entry: opens directories, extracts/opens files, or confirms
    /// selection when in `--picker` mode. Returns `true` if the window should close (`picker`).
    pub fn activate_selected(&mut self) -> bool {
        let Some(entry) = self.current_tab().selected_entry().cloned() else {
            if self.picker == PickerMode::SelectDirectory {
                self.picker_result = Some(PickerResult {
                    uris: vec![self.current_tab().cwd.clone()],
                    cancelled: false,
                });
                return true;
            }
            return false;
        };

        if entry.is_dir {
            if self.picker == PickerMode::SelectDirectory {
                self.picker_result = Some(PickerResult {
                    uris: vec![entry.path],
                    cancelled: false,
                });
                return true;
            }
            let hidden = self.config.show_hidden;
            self.current_tab_mut().navigate(entry.path, hidden);
            self.refresh_preview();
            return false;
        }

        if self.picker.is_picker() {
            self.picker_result = Some(PickerResult {
                uris: vec![entry.path],
                cancelled: false,
            });
            return true;
        }

        let _ = std::process::Command::new("xdg-open")
            .arg(&entry.path)
            .spawn();
        self.status_message = format!("Opened {}", entry.name);
        false
    }

    /// Extracts the currently selected archive into a sibling directory.
    pub fn extract_selected_archive(&mut self) {
        let Some(entry) = self.current_tab().selected_entry().cloned() else {
            return;
        };
        let stem = entry
            .path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("extracted");
        let dest = self.current_tab().cwd.join(stem);
        match extract_archive(&entry.path, &dest) {
            Ok(()) => {
                self.status_message = format!("Extracted to {}", dest.display());
                self.reload_current();
            }
            Err(err) => {
                self.status_message = format!("Extract failed: {err}");
            }
        }
    }

    /// Moves currently selected item to desktop Trash.
    pub fn trash_selected(&mut self) {
        let Some(entry) = self.current_tab().selected_entry().cloned() else {
            return;
        };
        match move_to_trash(&[entry.path]) {
            Ok(()) => {
                self.status_message = format!("Moved `{}` to Trash", entry.name);
                self.reload_current();
            }
            Err(err) => {
                self.status_message = format!("Trash error: {err}");
            }
        }
    }

    /// Undoes the latest recorded operation.
    pub fn undo(&mut self) {
        match self.undo_stack.undo() {
            Ok(Some(msg)) => {
                self.status_message = msg;
                self.reload_current();
            }
            Ok(None) => "Nothing to undo".clone_into(&mut self.status_message),
            Err(err) => self.status_message = format!("Undo failed: {err}"),
        }
    }

    /// Redoes the latest undone operation.
    pub fn redo(&mut self) {
        match self.undo_stack.redo() {
            Ok(Some(msg)) => {
                self.status_message = msg;
                self.reload_current();
            }
            Ok(None) => "Nothing to redo".clone_into(&mut self.status_message),
            Err(err) => self.status_message = format!("Redo failed: {err}"),
        }
    }

    /// Handles a clicked action ID emitted by `loom-qs` hit-testing.
    /// Returns `true` when the explorer window should close.
    pub fn handle_action(&mut self, action: &str) -> bool {
        let show_hidden = self.config.show_hidden;
        if action == "files:back" {
            self.current_tab_mut().go_back(show_hidden);
            self.refresh_preview();
        } else if action == "files:up" {
            self.current_tab_mut().go_up(show_hidden);
            self.refresh_preview();
        } else if action == "files:refresh" {
            self.reload_current();
        } else if action == "files:toggle-hidden" {
            self.config.show_hidden = !self.config.show_hidden;
            self.reload_current();
        } else if action == "files:toggle-split" {
            self.config.split_view = !self.config.split_view;
            if self.config.split_view && self.tabs.len() < 2 {
                let prev_active = self.active_tab;
                self.open_new_tab();
                self.active_tab = prev_active;
            }
        } else if action == "files:toggle-preview" {
            self.config.show_preview = !self.config.show_preview;
            self.refresh_preview();
        } else if action == "files:new-tab" {
            self.open_new_tab();
        } else if action == "files:filter-focus" {
            let tab = self.current_tab_mut();
            tab.filter_focused = !tab.filter_focused;
            self.path_edit_active = false;
        } else if action == "files:path-edit" {
            self.path_input = self.current_tab().cwd.display().to_string();
            self.path_edit_active = true;
            self.current_tab_mut().filter_focused = false;
        } else if action == "files:undo" {
            self.undo();
        } else if action == "files:trash" {
            self.trash_selected();
        } else if action == "files:extract" {
            self.extract_selected_archive();
        } else if action == "files:view:grid" {
            self.config.view = FileViewMode::Grid;
        } else if action == "files:view:list" {
            self.config.view = FileViewMode::List;
        } else if action == "files:view:miller" {
            self.config.view = FileViewMode::MillerColumns;
        } else if action == "files:picker:confirm" {
            return self.activate_selected();
        } else if action == "files:picker:cancel" {
            self.picker_result = Some(PickerResult {
                uris: Vec::new(),
                cancelled: true,
            });
            return true;
        } else if let Some(idx_str) = action.strip_prefix("files:tab:") {
            if let Ok(idx) = idx_str.parse::<usize>() {
                if idx < self.tabs.len() {
                    self.active_tab = idx;
                    self.refresh_preview();
                }
            }
        } else if let Some(idx_str) = action.strip_prefix("files:close-tab:") {
            if let Ok(idx) = idx_str.parse::<usize>() {
                self.close_tab(idx);
            }
        } else if let Some(idx_str) = action.strip_prefix("files:place:") {
            if let Ok(idx) = idx_str.parse::<usize>() {
                if let Some(place) = self.places.get(idx).cloned() {
                    self.current_tab_mut().navigate(place.path, show_hidden);
                    self.refresh_preview();
                }
            }
        } else if let Some(idx_str) = action.strip_prefix("files:crumb:") {
            if let Ok(depth) = idx_str.parse::<usize>() {
                let target: PathBuf = self
                    .current_tab()
                    .cwd
                    .components()
                    .take(depth + 1)
                    .collect();
                self.current_tab_mut().navigate(target, show_hidden);
                self.refresh_preview();
            }
        } else if let Some(idx_str) = action.strip_prefix("files:entry:") {
            if let Ok(idx) = idx_str.parse::<usize>() {
                let already_selected = self.current_tab().selected == idx;
                self.current_tab_mut().selected = idx;
                self.refresh_preview();
                if already_selected {
                    return self.activate_selected();
                }
            }
        } else if let Some(idx_str) = action.strip_prefix("files:parent:") {
            if let Ok(idx) = idx_str.parse::<usize>() {
                if let Some(entry) = self.current_tab().parent_entries.get(idx).cloned() {
                    if entry.is_dir {
                        self.current_tab_mut().navigate(entry.path, show_hidden);
                        self.refresh_preview();
                    }
                }
            }
        }
        false
    }

    /// Builds the full Ligne Claire comic file-explorer [`UiTree`].
    #[must_use]
    pub fn build_ui_tree(&mut self, scheme: &PaletteScheme, width: u32, height: u32) -> UiTree {
        let mut tree = UiTree::new();
        let bg = scheme.color(&scheme.background);
        let surface = scheme.color(&scheme.surface);
        let container = scheme.color(&scheme.surface_container);
        let container_hi = scheme.color(&scheme.surface_container_high);
        let primary = scheme.color(&scheme.primary);
        let gold = scheme.color(&scheme.secondary);
        let text_col = scheme.color(&scheme.on_surface);
        let muted = scheme.color(&scheme.on_surface_variant);
        let outline = scheme.color(&scheme.outline);
        let outline_var = scheme.color(&scheme.outline_variant);

        let w = (width as f32).max(640.0);
        let h = (height as f32).max(400.0);

        let root = tree.add_node(
            NodeStyle {
                width: Some(w),
                height: Some(h),
                direction: Direction::Column,
                padding_x: 10.0,
                padding_y: 10.0,
                gap: 8.0,
                bg: Some(bg),
                paper_grain: 0.02,
                ..NodeStyle::default()
            },
            WidgetContent::Container,
            None,
        );

        // 1. Top Toolbar: Nav, Breadcrumbs/Path, Filter, View Mode Switcher.
        let toolbar = tree.add_node(
            NodeStyle {
                width: Some(w - 20.0),
                height: Some(42.0),
                direction: Direction::Row,
                align_center: true,
                padding_x: 10.0,
                gap: 8.0,
                bg: Some(surface),
                border: Some(outline),
                border_width: 2.0,
                radius: 3.0,
                ..NodeStyle::default()
            },
            WidgetContent::Container,
            None,
        );
        tree.append_child(root, toolbar);

        for (icon, act) in [
            (VectorIcon::ChevronLeft, "files:back"),
            (VectorIcon::Back, "files:up"),
            (VectorIcon::Restart, "files:refresh"),
        ] {
            let btn = icon_button(&mut tree, icon, container, outline, primary, act);
            tree.append_child(toolbar, btn);
        }

        // Breadcrumbs or inline editable path bar.
        let path_box = tree.add_node(
            NodeStyle {
                flex_grow: 1.0,
                height: Some(30.0),
                direction: Direction::Row,
                align_center: true,
                padding_x: 8.0,
                gap: 4.0,
                bg: Some(scheme.color(&scheme.surface_container_lowest)),
                border: Some(if self.path_edit_active {
                    primary
                } else {
                    outline_var
                }),
                border_width: 1.5,
                radius: 3.0,
                ..NodeStyle::default()
            },
            WidgetContent::Container,
            Some("files:path-edit".to_owned()),
        );
        if self.path_edit_active {
            let t = tree.add_node(
                NodeStyle::default(),
                WidgetContent::Text {
                    text: format!("{}|", self.path_input),
                    size: 12.0,
                    color: text_col,
                    bold: true,
                    mono: true,
                    display: false,
                    align_center: false,
                },
                None,
            );
            tree.append_child(path_box, t);
        } else {
            let comps: Vec<String> = self
                .current_tab()
                .cwd
                .components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect();
            let start = comps.len().saturating_sub(5);
            for (idx, seg) in comps.iter().enumerate().skip(start) {
                let is_last = idx + 1 == comps.len();
                let label = if seg == "/" { "~" } else { seg.as_str() };
                let crumb = tree.add_node(
                    NodeStyle {
                        padding_x: 6.0,
                        padding_y: 3.0,
                        bg: Some(if is_last { container_hi } else { container }),
                        border: Some(if is_last { primary } else { outline_var }),
                        border_width: 1.0,
                        radius: 2.0,
                        ..NodeStyle::default()
                    },
                    WidgetContent::Text {
                        text: label.to_owned(),
                        size: 11.5,
                        color: if is_last { text_col } else { muted },
                        bold: is_last,
                        mono: false,
                        display: false,
                        align_center: false,
                    },
                    Some(format!("files:crumb:{idx}")),
                );
                tree.append_child(path_box, crumb);
            }
        }
        tree.append_child(toolbar, path_box);

        // Filter capsule.
        let filter_label = if self.current_tab().filter.is_empty() {
            "Filter...".to_owned()
        } else {
            format!("{}|", self.current_tab().filter)
        };
        let filter_box = tree.add_node(
            NodeStyle {
                width: Some(150.0),
                height: Some(30.0),
                direction: Direction::Row,
                align_center: true,
                padding_x: 8.0,
                gap: 6.0,
                bg: Some(container),
                border: Some(if self.current_tab().filter_focused {
                    gold
                } else {
                    outline_var
                }),
                border_width: 1.5,
                radius: 3.0,
                ..NodeStyle::default()
            },
            WidgetContent::Container,
            Some("files:filter-focus".to_owned()),
        );
        let f_icon = tree.add_node(
            NodeStyle::default(),
            WidgetContent::Icon {
                icon: VectorIcon::Search,
                size: 13.0,
                color: primary,
            },
            None,
        );
        let f_txt = tree.add_node(
            NodeStyle::default(),
            WidgetContent::Text {
                text: filter_label,
                size: 11.5,
                color: if self.current_tab().filter.is_empty() {
                    muted
                } else {
                    text_col
                },
                bold: false,
                mono: false,
                display: false,
                align_center: false,
            },
            None,
        );
        tree.append_child(filter_box, f_icon);
        tree.append_child(filter_box, f_txt);
        tree.append_child(toolbar, filter_box);

        // View switcher & actions.
        for (mode, icon, act) in [
            (FileViewMode::Grid, VectorIcon::Grid, "files:view:grid"),
            (FileViewMode::List, VectorIcon::List, "files:view:list"),
            (
                FileViewMode::MillerColumns,
                VectorIcon::Columns,
                "files:view:miller",
            ),
        ] {
            let active = self.config.view == mode;
            let btn = icon_button(
                &mut tree,
                icon,
                if active { container_hi } else { container },
                if active { primary } else { outline },
                if active { gold } else { primary },
                act,
            );
            tree.append_child(toolbar, btn);
        }
        let split_btn = icon_button(
            &mut tree,
            VectorIcon::Split,
            if self.config.split_view {
                container_hi
            } else {
                container
            },
            if self.config.split_view {
                primary
            } else {
                outline
            },
            primary,
            "files:toggle-split",
        );
        let hidden_btn = icon_button(
            &mut tree,
            VectorIcon::Eye,
            if self.config.show_hidden {
                container_hi
            } else {
                container
            },
            if self.config.show_hidden {
                gold
            } else {
                outline
            },
            primary,
            "files:toggle-hidden",
        );
        tree.append_child(toolbar, split_btn);
        tree.append_child(toolbar, hidden_btn);

        // 2. Tabs Strip.
        let tabs_bar = tree.add_node(
            NodeStyle {
                width: Some(w - 20.0),
                height: Some(30.0),
                direction: Direction::Row,
                align_center: true,
                gap: 6.0,
                ..NodeStyle::default()
            },
            WidgetContent::Container,
            None,
        );
        tree.append_child(root, tabs_bar);

        for (i, tab) in self.tabs.iter().enumerate() {
            let active = i == self.active_tab;
            let tab_pill = tree.add_node(
                NodeStyle {
                    height: Some(28.0),
                    direction: Direction::Row,
                    align_center: true,
                    padding_x: 10.0,
                    gap: 8.0,
                    bg: Some(if active { surface } else { container }),
                    border: Some(if active { primary } else { outline_var }),
                    border_width: 1.5,
                    radius: 3.0,
                    underline: active.then_some((2.5, gold)),
                    ..NodeStyle::default()
                },
                WidgetContent::Container,
                Some(format!("files:tab:{i}")),
            );
            let lbl = tree.add_node(
                NodeStyle::default(),
                WidgetContent::Text {
                    text: tab.title.clone(),
                    size: 11.5,
                    color: if active { text_col } else { muted },
                    bold: active,
                    mono: false,
                    display: false,
                    align_center: false,
                },
                None,
            );
            tree.append_child(tab_pill, lbl);
            if self.tabs.len() > 1 {
                let close_x = tree.add_node(
                    NodeStyle::default(),
                    WidgetContent::Icon {
                        icon: VectorIcon::Close,
                        size: 11.0,
                        color: muted,
                    },
                    Some(format!("files:close-tab:{i}")),
                );
                tree.append_child(tab_pill, close_x);
            }
            tree.append_child(tabs_bar, tab_pill);
        }
        let add_tab = icon_button(
            &mut tree,
            VectorIcon::Plus,
            container,
            outline_var,
            primary,
            "files:new-tab",
        );
        tree.append_child(tabs_bar, add_tab);

        // 3. Main Content Body: Places Sidebar + Active Pane (+ Split Pane) + Preview Card.
        let body = tree.add_node(
            NodeStyle {
                width: Some(w - 20.0),
                flex_grow: 1.0,
                direction: Direction::Row,
                gap: 8.0,
                ..NodeStyle::default()
            },
            WidgetContent::Container,
            None,
        );
        tree.append_child(root, body);

        // Sidebar.
        let sidebar_w = 164.0_f32;
        let sidebar = tree.add_node(
            NodeStyle {
                width: Some(sidebar_w),
                direction: Direction::Column,
                padding_x: 8.0,
                padding_y: 8.0,
                gap: 4.0,
                bg: Some(surface),
                border: Some(outline),
                border_width: 2.0,
                radius: 3.0,
                ..NodeStyle::default()
            },
            WidgetContent::Container,
            None,
        );
        let places_hdr = tree.add_node(
            NodeStyle {
                padding_x: 4.0,
                padding_y: 2.0,
                ..NodeStyle::default()
            },
            WidgetContent::Text {
                text: "PLACES".to_owned(),
                size: 10.5,
                color: gold,
                bold: true,
                mono: true,
                display: false,
                align_center: false,
            },
            None,
        );
        tree.append_child(sidebar, places_hdr);
        for (idx, place) in self.places.iter().enumerate() {
            let is_here = place.path == self.current_tab().cwd;
            let row = tree.add_node(
                NodeStyle {
                    width: Some(sidebar_w - 18.0),
                    height: Some(28.0),
                    direction: Direction::Row,
                    align_center: true,
                    padding_x: 6.0,
                    gap: 8.0,
                    bg: Some(if is_here { container_hi } else { container }),
                    border: Some(if is_here { primary } else { outline_var }),
                    border_width: if is_here { 1.5 } else { 0.8 },
                    radius: 2.0,
                    ..NodeStyle::default()
                },
                WidgetContent::Container,
                Some(format!("files:place:{idx}")),
            );
            let ic = tree.add_node(
                NodeStyle::default(),
                WidgetContent::Icon {
                    icon: place.icon,
                    size: 14.0,
                    color: if is_here { gold } else { primary },
                },
                None,
            );
            let lb = tree.add_node(
                NodeStyle::default(),
                WidgetContent::Text {
                    text: place.label.clone(),
                    size: 12.0,
                    color: if is_here { text_col } else { muted },
                    bold: is_here,
                    mono: false,
                    display: false,
                    align_center: false,
                },
                None,
            );
            tree.append_child(row, ic);
            tree.append_child(row, lb);
            tree.append_child(sidebar, row);
        }
        tree.append_child(body, sidebar);

        let preview_w = if self.config.show_preview { 248.0 } else { 0.0 };
        let pane_total_w =
            (w - 20.0 - sidebar_w - preview_w - if preview_w > 0.0 { 16.0 } else { 8.0 })
                .max(240.0);

        let primary_tab = self.tabs[self.active_tab].clone();
        let pane = tree.add_node(
            NodeStyle {
                width: Some(if self.config.split_view {
                    pane_total_w * 0.5 - 4.0
                } else {
                    pane_total_w
                }),
                direction: Direction::Column,
                padding_x: 10.0,
                padding_y: 10.0,
                gap: 6.0,
                bg: Some(surface),
                border: Some(outline),
                border_width: 2.0,
                radius: 3.0,
                ..NodeStyle::default()
            },
            WidgetContent::Container,
            None,
        );
        self.populate_file_pane(
            &mut tree,
            pane,
            &primary_tab,
            if self.config.split_view {
                pane_total_w * 0.5 - 24.0
            } else {
                pane_total_w - 20.0
            },
            scheme,
            true,
        );
        tree.append_child(body, pane);

        if self.config.split_view {
            let secondary_idx = (self.active_tab + 1) % self.tabs.len();
            let sec_tab = self.tabs[secondary_idx].clone();
            let sec_pane = tree.add_node(
                NodeStyle {
                    width: Some(pane_total_w * 0.5 - 4.0),
                    direction: Direction::Column,
                    padding_x: 10.0,
                    padding_y: 10.0,
                    gap: 6.0,
                    bg: Some(surface),
                    border: Some(outline_var),
                    border_width: 1.5,
                    radius: 3.0,
                    ..NodeStyle::default()
                },
                WidgetContent::Container,
                Some(format!("files:tab:{secondary_idx}")),
            );
            self.populate_file_pane(
                &mut tree,
                sec_pane,
                &sec_tab,
                pane_total_w * 0.5 - 24.0,
                scheme,
                false,
            );
            tree.append_child(body, sec_pane);
        }

        // Right Side Preview Panel.
        if self.config.show_preview {
            let preview_panel = tree.add_node(
                NodeStyle {
                    width: Some(preview_w),
                    direction: Direction::Column,
                    padding_x: 10.0,
                    padding_y: 10.0,
                    gap: 8.0,
                    bg: Some(surface),
                    border: Some(outline),
                    border_width: 2.0,
                    radius: 3.0,
                    halftone: 0.03,
                    ..NodeStyle::default()
                },
                WidgetContent::Container,
                None,
            );
            let hdr = tree.add_node(
                NodeStyle::default(),
                WidgetContent::Text {
                    text: "PREVIEW".to_owned(),
                    size: 10.5,
                    color: gold,
                    bold: true,
                    mono: true,
                    display: false,
                    align_center: false,
                },
                None,
            );
            tree.append_child(preview_panel, hdr);

            if let Some(entry) = self.current_tab().selected_entry() {
                match &self.active_preview {
                    PreviewContent::Image(img) => {
                        let scale_fit = ((preview_w - 24.0) / img.width.max(1) as f32).min(1.0);
                        let dw = (img.width as f32 * scale_fit).max(48.0);
                        let dh = (img.height as f32 * scale_fit).max(48.0);
                        let pic = tree.add_node(
                            NodeStyle {
                                width: Some(dw),
                                height: Some(dh),
                                border: Some(outline_var),
                                border_width: 1.5,
                                ..NodeStyle::default()
                            },
                            WidgetContent::RgbaImage {
                                width: img.width,
                                height: img.height,
                                rgba: Arc::new(img.rgba.clone()),
                            },
                            None,
                        );
                        tree.append_child(preview_panel, pic);
                    }
                    PreviewContent::Text { snippet, .. } => {
                        let box_node = tree.add_node(
                            NodeStyle {
                                width: Some(preview_w - 22.0),
                                padding_x: 8.0,
                                padding_y: 8.0,
                                bg: Some(scheme.color(&scheme.surface_container_lowest)),
                                border: Some(outline_var),
                                border_width: 1.25,
                                radius: 2.0,
                                ..NodeStyle::default()
                            },
                            WidgetContent::Text {
                                text: snippet.clone(),
                                size: 10.0,
                                color: text_col,
                                bold: false,
                                mono: true,
                                display: false,
                                align_center: false,
                            },
                            None,
                        );
                        tree.append_child(preview_panel, box_node);
                    }
                    PreviewContent::Archive(items) => {
                        for item in items.iter().take(10) {
                            let row_txt = tree.add_node(
                                NodeStyle::default(),
                                WidgetContent::Text {
                                    text: format!(
                                        "{} ({})",
                                        truncate(&item.name, 22),
                                        format_bytes(item.size_bytes)
                                    ),
                                    size: 10.5,
                                    color: muted,
                                    bold: false,
                                    mono: true,
                                    display: false,
                                    align_center: false,
                                },
                                None,
                            );
                            tree.append_child(preview_panel, row_txt);
                        }
                        let ext_btn = tree.add_node(
                            NodeStyle {
                                padding_x: 10.0,
                                padding_y: 6.0,
                                bg: Some(container_hi),
                                border: Some(primary),
                                border_width: 1.5,
                                radius: 2.0,
                                ..NodeStyle::default()
                            },
                            WidgetContent::Text {
                                text: "Extract Archive".to_owned(),
                                size: 11.5,
                                color: primary,
                                bold: true,
                                mono: false,
                                display: false,
                                align_center: true,
                            },
                            Some("files:extract".to_owned()),
                        );
                        tree.append_child(preview_panel, ext_btn);
                    }
                    PreviewContent::Metadata => {
                        let icon = tree.add_node(
                            NodeStyle::default(),
                            WidgetContent::Icon {
                                icon: entry.kind.icon(),
                                size: 42.0,
                                color: primary,
                            },
                            None,
                        );
                        tree.append_child(preview_panel, icon);
                    }
                }

                let name_node = tree.add_node(
                    NodeStyle::default(),
                    WidgetContent::Text {
                        text: truncate(&entry.name, 26),
                        size: 13.0,
                        color: text_col,
                        bold: true,
                        mono: false,
                        display: false,
                        align_center: false,
                    },
                    None,
                );
                let size_str = if entry.is_dir {
                    "Directory".to_owned()
                } else {
                    format_bytes(entry.size_bytes)
                };
                let date_str = format_modified(entry.modified_secs);
                let meta_node = tree.add_node(
                    NodeStyle::default(),
                    WidgetContent::Text {
                        text: format!("{size_str}\nModified: {date_str}"),
                        size: 11.0,
                        color: muted,
                        bold: false,
                        mono: true,
                        display: false,
                        align_center: false,
                    },
                    None,
                );
                tree.append_child(preview_panel, name_node);
                tree.append_child(preview_panel, meta_node);
            }
            tree.append_child(body, preview_panel);
        }

        // 4. Bottom Status Bar (or Picker Confirm/Cancel Footer).
        let status = tree.add_node(
            NodeStyle {
                width: Some(w - 20.0),
                height: Some(30.0),
                direction: Direction::Row,
                align_center: true,
                justify: Justify::SpaceBetween,
                padding_x: 10.0,
                bg: Some(surface),
                border: Some(outline_var),
                border_width: 1.5,
                radius: 3.0,
                ..NodeStyle::default()
            },
            WidgetContent::Container,
            None,
        );
        let (undo_n, redo_n) = self.undo_stack.counts();
        let left_stat = tree.add_node(
            NodeStyle::default(),
            WidgetContent::Text {
                text: format!(
                    "{} items  ·  {}  ·  Undo({undo_n}) Redo({redo_n})",
                    self.current_tab().entries.len(),
                    self.status_message
                ),
                size: 11.0,
                color: muted,
                bold: false,
                mono: true,
                display: false,
                align_center: false,
            },
            None,
        );
        tree.append_child(status, left_stat);

        if self.picker.is_picker() {
            let picker_btns = tree.add_node(
                NodeStyle {
                    direction: Direction::Row,
                    gap: 8.0,
                    align_center: true,
                    ..NodeStyle::default()
                },
                WidgetContent::Container,
                None,
            );
            let cancel = pill_button(
                &mut tree,
                "Cancel",
                container,
                outline,
                muted,
                "files:picker:cancel",
            );
            let ok = pill_button(
                &mut tree,
                self.picker.title(),
                container_hi,
                primary,
                gold,
                "files:picker:confirm",
            );
            tree.append_child(picker_btns, cancel);
            tree.append_child(picker_btns, ok);
            tree.append_child(status, picker_btns);
        } else {
            let actions_row = tree.add_node(
                NodeStyle {
                    direction: Direction::Row,
                    gap: 8.0,
                    align_center: true,
                    ..NodeStyle::default()
                },
                WidgetContent::Container,
                None,
            );
            let undo_b = pill_button(
                &mut tree,
                "Undo",
                container,
                outline_var,
                muted,
                "files:undo",
            );
            let trash_b = pill_button(
                &mut tree,
                "Trash",
                container,
                outline_var,
                scheme.color(&scheme.error),
                "files:trash",
            );
            tree.append_child(actions_row, undo_b);
            tree.append_child(actions_row, trash_b);
            tree.append_child(status, actions_row);
        }
        tree.append_child(root, status);

        tree
    }

    fn populate_file_pane(
        &mut self,
        tree: &mut UiTree,
        pane: NodeId,
        tab: &ExplorerTab,
        pane_w: f32,
        scheme: &PaletteScheme,
        active_pane: bool,
    ) {
        let container = scheme.color(&scheme.surface_container);
        let container_hi = scheme.color(&scheme.surface_container_high);
        let primary = scheme.color(&scheme.primary);
        let gold = scheme.color(&scheme.secondary);
        let text_col = scheme.color(&scheme.on_surface);
        let muted = scheme.color(&scheme.on_surface_variant);
        let outline = scheme.color(&scheme.outline_variant);

        if tab.entries.is_empty() {
            let empty = tree.add_node(
                NodeStyle::default(),
                WidgetContent::Text {
                    text: "Empty folder.".to_owned(),
                    size: 13.0,
                    color: muted,
                    bold: false,
                    mono: false,
                    display: false,
                    align_center: false,
                },
                None,
            );
            tree.append_child(pane, empty);
            return;
        }

        match self.config.view {
            FileViewMode::Grid => {
                #[allow(clippy::cast_possible_truncation)]
                let cols = ((pane_w / 122.0).floor() as usize).clamp(2, 6);
                let card_w =
                    ((pane_w - (cols.saturating_sub(1) as f32) * 8.0) / cols as f32).max(88.0);
                let visible: Vec<(usize, &FileEntry)> = tab
                    .entries
                    .iter()
                    .enumerate()
                    .skip(tab.scroll_offset)
                    .take(cols * 4)
                    .collect();
                for chunk in visible.chunks(cols) {
                    let row = tree.add_node(
                        NodeStyle {
                            width: Some(pane_w),
                            direction: Direction::Row,
                            gap: 8.0,
                            ..NodeStyle::default()
                        },
                        WidgetContent::Container,
                        None,
                    );
                    for &(idx, entry) in chunk {
                        let sel = active_pane && idx == tab.selected;
                        let card = tree.add_node(
                            NodeStyle {
                                width: Some(card_w),
                                height: Some(102.0),
                                direction: Direction::Column,
                                align_center: true,
                                justify: Justify::Center,
                                padding_x: 6.0,
                                padding_y: 6.0,
                                gap: 6.0,
                                bg: Some(if sel { container_hi } else { container }),
                                border: Some(if sel { gold } else { outline }),
                                border_width: if sel { 2.0 } else { 1.25 },
                                radius: 3.0,
                                ..NodeStyle::default()
                            },
                            WidgetContent::Container,
                            Some(format!("files:entry:{idx}")),
                        );
                        let glyph_or_thumb = if entry.kind == crate::fs_ops::EntryKind::Image {
                            if let Some(thumb) = self.previews.grid_thumbnail(&entry.path) {
                                tree.add_node(
                                    NodeStyle {
                                        width: Some(46.0),
                                        height: Some(46.0),
                                        ..NodeStyle::default()
                                    },
                                    WidgetContent::RgbaImage {
                                        width: thumb.width,
                                        height: thumb.height,
                                        rgba: Arc::new(thumb.rgba),
                                    },
                                    None,
                                )
                            } else {
                                tree.add_node(
                                    NodeStyle::default(),
                                    WidgetContent::Icon {
                                        icon: entry.kind.icon(),
                                        size: 32.0,
                                        color: primary,
                                    },
                                    None,
                                )
                            }
                        } else {
                            tree.add_node(
                                NodeStyle::default(),
                                WidgetContent::Icon {
                                    icon: entry.kind.icon(),
                                    size: 32.0,
                                    color: if entry.is_dir { gold } else { primary },
                                },
                                None,
                            )
                        };
                        let name = tree.add_node(
                            NodeStyle::default(),
                            WidgetContent::Text {
                                text: truncate(&entry.name, 14),
                                size: 11.0,
                                color: text_col,
                                bold: sel,
                                mono: false,
                                display: false,
                                align_center: true,
                            },
                            None,
                        );
                        tree.append_child(card, glyph_or_thumb);
                        tree.append_child(card, name);
                        tree.append_child(row, card);
                    }
                    tree.append_child(pane, row);
                }
            }
            FileViewMode::List => {
                for (idx, entry) in tab
                    .entries
                    .iter()
                    .enumerate()
                    .skip(tab.scroll_offset)
                    .take(14)
                {
                    let sel = active_pane && idx == tab.selected;
                    let row = tree.add_node(
                        NodeStyle {
                            width: Some(pane_w),
                            height: Some(30.0),
                            direction: Direction::Row,
                            align_center: true,
                            padding_x: 8.0,
                            gap: 10.0,
                            bg: Some(if sel { container_hi } else { container }),
                            border: Some(if sel { gold } else { outline }),
                            border_width: if sel { 1.75 } else { 1.0 },
                            radius: 2.0,
                            ..NodeStyle::default()
                        },
                        WidgetContent::Container,
                        Some(format!("files:entry:{idx}")),
                    );
                    let ic = tree.add_node(
                        NodeStyle::default(),
                        WidgetContent::Icon {
                            icon: entry.kind.icon(),
                            size: 16.0,
                            color: if entry.is_dir { gold } else { primary },
                        },
                        None,
                    );
                    let nm = tree.add_node(
                        NodeStyle {
                            flex_grow: 1.0,
                            ..NodeStyle::default()
                        },
                        WidgetContent::Text {
                            text: truncate(&entry.name, 38),
                            size: 12.0,
                            color: text_col,
                            bold: sel,
                            mono: false,
                            display: false,
                            align_center: false,
                        },
                        None,
                    );
                    let sz = tree.add_node(
                        NodeStyle {
                            width: Some(74.0),
                            ..NodeStyle::default()
                        },
                        WidgetContent::Text {
                            text: if entry.is_dir {
                                "DIR".to_owned()
                            } else {
                                format_bytes(entry.size_bytes)
                            },
                            size: 11.0,
                            color: muted,
                            bold: false,
                            mono: true,
                            display: false,
                            align_center: false,
                        },
                        None,
                    );
                    tree.append_child(row, ic);
                    tree.append_child(row, nm);
                    tree.append_child(row, sz);
                    tree.append_child(pane, row);
                }
            }
            FileViewMode::MillerColumns => {
                let cols_row = tree.add_node(
                    NodeStyle {
                        width: Some(pane_w),
                        direction: Direction::Row,
                        gap: 8.0,
                        ..NodeStyle::default()
                    },
                    WidgetContent::Container,
                    None,
                );
                let col_w = (pane_w * 0.48).max(120.0);
                let parent_col = tree.add_node(
                    NodeStyle {
                        width: Some(col_w),
                        direction: Direction::Column,
                        gap: 4.0,
                        ..NodeStyle::default()
                    },
                    WidgetContent::Container,
                    None,
                );
                for (p_idx, p_entry) in tab.parent_entries.iter().enumerate().take(12) {
                    let is_cwd = p_entry.path == tab.cwd;
                    let r = tree.add_node(
                        NodeStyle {
                            width: Some(col_w),
                            height: Some(26.0),
                            direction: Direction::Row,
                            align_center: true,
                            padding_x: 6.0,
                            gap: 6.0,
                            bg: Some(if is_cwd { container_hi } else { container }),
                            border: Some(if is_cwd { primary } else { outline }),
                            border_width: 1.0,
                            radius: 2.0,
                            ..NodeStyle::default()
                        },
                        WidgetContent::Text {
                            text: truncate(&p_entry.name, 22),
                            size: 11.5,
                            color: if is_cwd { text_col } else { muted },
                            bold: is_cwd,
                            mono: false,
                            display: false,
                            align_center: false,
                        },
                        Some(format!("files:parent:{p_idx}")),
                    );
                    tree.append_child(parent_col, r);
                }
                let cur_col = tree.add_node(
                    NodeStyle {
                        width: Some(col_w),
                        direction: Direction::Column,
                        gap: 4.0,
                        ..NodeStyle::default()
                    },
                    WidgetContent::Container,
                    None,
                );
                for (idx, entry) in tab
                    .entries
                    .iter()
                    .enumerate()
                    .skip(tab.scroll_offset)
                    .take(12)
                {
                    let sel = active_pane && idx == tab.selected;
                    let r = tree.add_node(
                        NodeStyle {
                            width: Some(col_w),
                            height: Some(26.0),
                            direction: Direction::Row,
                            align_center: true,
                            padding_x: 6.0,
                            gap: 6.0,
                            bg: Some(if sel { container_hi } else { container }),
                            border: Some(if sel { gold } else { outline }),
                            border_width: if sel { 1.75 } else { 1.0 },
                            radius: 2.0,
                            ..NodeStyle::default()
                        },
                        WidgetContent::Text {
                            text: truncate(&entry.name, 22),
                            size: 11.5,
                            color: text_col,
                            bold: sel,
                            mono: false,
                            display: false,
                            align_center: false,
                        },
                        Some(format!("files:entry:{idx}")),
                    );
                    tree.append_child(cur_col, r);
                }
                tree.append_child(cols_row, parent_col);
                tree.append_child(cols_row, cur_col);
                tree.append_child(pane, cols_row);
            }
        }
    }
}

fn icon_button(
    tree: &mut UiTree,
    icon: VectorIcon,
    bg: loom_core::palette::Color,
    border: loom_core::palette::Color,
    fg: loom_core::palette::Color,
    action: &str,
) -> NodeId {
    let btn = tree.add_node(
        NodeStyle {
            width: Some(28.0),
            height: Some(28.0),
            align_center: true,
            justify: Justify::Center,
            bg: Some(bg),
            border: Some(border),
            border_width: 1.5,
            radius: 3.0,
            ..NodeStyle::default()
        },
        WidgetContent::Container,
        Some(action.to_owned()),
    );
    let ic = tree.add_node(
        NodeStyle::default(),
        WidgetContent::Icon {
            icon,
            size: 14.0,
            color: fg,
        },
        None,
    );
    tree.append_child(btn, ic);
    btn
}

fn pill_button(
    tree: &mut UiTree,
    label: &str,
    bg: loom_core::palette::Color,
    border: loom_core::palette::Color,
    fg: loom_core::palette::Color,
    action: &str,
) -> NodeId {
    tree.add_node(
        NodeStyle {
            padding_x: 10.0,
            padding_y: 4.0,
            bg: Some(bg),
            border: Some(border),
            border_width: 1.5,
            radius: 2.0,
            ..NodeStyle::default()
        },
        WidgetContent::Text {
            text: label.to_owned(),
            size: 11.0,
            color: fg,
            bold: true,
            mono: false,
            display: false,
            align_center: true,
        },
        Some(action.to_owned()),
    )
}

fn folder_title(path: &std::path::Path) -> String {
    path.file_name()
        .and_then(|n| n.to_str())
        .map_or_else(|| "/".to_owned(), str::to_owned)
}

fn truncate(s: &str, max_len: usize) -> String {
    let mut chars = s.chars();
    let head: String = chars.by_ref().take(max_len).collect();
    if chars.next().is_some() {
        format!("{head}…")
    } else {
        head
    }
}

fn format_modified(secs: u64) -> String {
    if secs == 0 {
        return "-".to_owned();
    }
    let dt: DateTime<Local> = DateTime::from(UNIX_EPOCH + std::time::Duration::from_secs(secs));
    dt.format("%Y-%m-%d %H:%M").to_string()
}

#[cfg(test)]
mod tests {
    use super::ExplorerState;
    use crate::portal::PickerMode;
    use crate::{ExplorerConfig, FileViewMode};
    use loom_core::palette::Palette;
    use loom_core::{MemoryBudget, ThemeMode};

    #[test]
    fn builds_explorer_ui_tree_across_all_views() {
        let cfg = ExplorerConfig {
            initial_path: std::env::temp_dir(),
            ..ExplorerConfig::default()
        };
        let mut state = ExplorerState::new(cfg, PickerMode::Explorer, MemoryBudget::default());
        let palette = Palette::anastasya();
        let scheme = palette.scheme(ThemeMode::Dark);

        for mode in [
            FileViewMode::Grid,
            FileViewMode::List,
            FileViewMode::MillerColumns,
        ] {
            state.config.view = mode;
            let tree = state.build_ui_tree(scheme, 1024, 640);
            assert!(tree.node_count() > 6);
        }
    }
}
