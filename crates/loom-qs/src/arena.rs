//! Generational arena UI tree (`slotmap`) ensuring O(1) teardown and zero reference cycles.

use std::sync::Arc;

use loom_core::palette::Color;
use slotmap::{new_key_type, SlotMap};

new_key_type! {
    /// Generational handle identifying a node inside a [`UiTree`].
    pub struct NodeId;
}

/// Flex layout direction for container nodes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Direction {
    /// Horizontal left-to-right flow.
    #[default]
    Row,
    /// Vertical top-to-bottom flow.
    Column,
}

/// Main-axis alignment inside a container.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Justify {
    /// Pack items to the start.
    #[default]
    Start,
    /// Center items along the main axis.
    Center,
    /// Pack items to the end.
    End,
    /// Distribute space evenly between items.
    SpaceBetween,
}

/// Procedural comic vector icons rendered cleanly via `tiny-skia`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VectorIcon {
    /// 6-point Anastasya crystalline snowflake crest.
    Snowflake,
    /// Window / desktop indicator.
    Window,
    /// Musical note / media icon.
    Music,
    /// System tray indicator dot.
    Tray,
    /// System updates badge arrow.
    Updates,
    /// Web browser globe.
    Browser,
    /// Terminal prompt box.
    Terminal,
    /// Folder / directory icon.
    Folder,
    /// Chat / workspace icon.
    Chat,
    /// Active audio speaker.
    Volume,
    /// Muted speaker.
    VolumeMute,
    /// Wireless signal arc.
    Wifi,
    /// Disconnected wireless icon.
    WifiOff,
    /// Battery charge frame.
    Battery,
    /// Processor telemetry chip.
    Cpu,
    /// Eye / Night Light / password reveal icon.
    Eye,
    /// Notification bell.
    Bell,
    /// Magnifier search icon.
    Search,
    /// Padlock closed.
    Lock,
    /// Padlock open.
    Unlock,
    /// Power off glyph.
    Power,
    /// Reboot arrow glyph.
    Restart,
    /// Suspend moon glyph.
    Sleep,
    /// Logout door/arrow glyph.
    Logout,
    /// Quick-settings sliders.
    Sliders,
    /// Gear settings icon.
    Settings,
    /// Media play triangle.
    Play,
    /// Media pause bars.
    Pause,
    /// Media next track.
    Next,
    /// Media previous track.
    Prev,
    /// Checkmark glyph.
    Check,
    /// Close cross glyph.
    Close,
    /// Plus glyph.
    Plus,
    /// Trash bin glyph.
    Trash,
    /// Archive box glyph.
    Archive,
    /// Document file glyph.
    File,
    /// Picture frame glyph.
    Image,
    /// Left navigation chevron.
    ChevronLeft,
    /// Right navigation chevron.
    ChevronRight,
    /// Downward chevron.
    ChevronDown,
    /// Upward chevron.
    ChevronUp,
    /// Sun brightness glyph.
    Sun,
    /// Dark polarity moon glyph.
    Moon,
    /// Grid view icon.
    Grid,
    /// List view icon.
    List,
    /// Miller columns view icon.
    Columns,
    /// Split-pane icon.
    Split,
    /// Copy clipboard icon.
    Copy,
    /// Upward directory back arrow.
    Back,
}

/// Visual and layout styling attached to a [`UiNode`].
#[derive(Debug, Clone, PartialEq)]
pub struct NodeStyle {
    /// Explicit width in logical pixels (`None` = auto).
    pub width: Option<f32>,
    /// Explicit height in logical pixels (`None` = auto).
    pub height: Option<f32>,
    /// Minimum width constraint.
    pub min_width: Option<f32>,
    /// Minimum height constraint.
    pub min_height: Option<f32>,
    /// Flex grow weight.
    pub flex_grow: f32,
    /// Horizontal inner padding.
    pub padding_x: f32,
    /// Vertical inner padding.
    pub padding_y: f32,
    /// Gap between child items.
    pub gap: f32,
    /// Flex container direction.
    pub direction: Direction,
    /// Cross-axis centering (`align_items = center`).
    pub align_center: bool,
    /// Main-axis justification.
    pub justify: Justify,
    /// Background fill color.
    pub bg: Option<Color>,
    /// Optional full-bleed background RGBA8 image (`(width, height, rgba)`).
    pub bg_image: Option<(u32, u32, Arc<Vec<u8>>)>,
    /// Optional translucent scrim drawn over `bg` / `bg_image` before children.
    pub bg_scrim: Option<Color>,
    /// Ink border stroke color.
    pub border: Option<Color>,
    /// Ink border width in logical pixels.
    pub border_width: f32,
    /// Corner radius in logical pixels.
    pub radius: f32,
    /// Optional comic offset contact shadow `(dx, dy, color)`.
    pub shadow: Option<(f32, f32, Color)>,
    /// Optional active underline bar `(thickness, color)` drawn along the bottom edge.
    pub underline: Option<(f32, Color)>,
    /// Subtle procedural paper grain opacity (`0.0..=0.2`).
    pub paper_grain: f32,
    /// Subtle halftone dot accent opacity (`0.0..=0.2`).
    pub halftone: f32,
}

impl Default for NodeStyle {
    fn default() -> Self {
        Self {
            width: None,
            height: None,
            min_width: None,
            min_height: None,
            flex_grow: 0.0,
            padding_x: 0.0,
            padding_y: 0.0,
            gap: 0.0,
            direction: Direction::Row,
            align_center: false,
            justify: Justify::Start,
            bg: None,
            bg_image: None,
            bg_scrim: None,
            border: None,
            border_width: 0.0,
            radius: 0.0,
            shadow: None,
            underline: None,
            paper_grain: 0.0,
            halftone: 0.0,
        }
    }
}

/// Content rendered inside a [`UiNode`].
#[derive(Debug, Clone)]
pub enum WidgetContent {
    /// Structural container holding child nodes.
    Container,
    /// Single- or multi-line shaped text.
    Text {
        /// UTF-8 label string.
        text: String,
        /// Font size in logical pixels.
        size: f32,
        /// Text foreground color.
        color: Color,
        /// Bold font weight.
        bold: bool,
        /// Monospace telemetry typeface (`JetBrains Mono` / `DejaVu Sans Mono`).
        mono: bool,
        /// Display headline typeface (`Bebas Neue`).
        display: bool,
        /// Center text horizontally inside its laid-out rect.
        align_center: bool,
    },
    /// Crisp vector icon glyph.
    Icon {
        /// Procedural glyph kind.
        icon: VectorIcon,
        /// Square icon bounding size in logical pixels.
        size: f32,
        /// Primary ink color.
        color: Color,
    },
    /// Horizontal fill progress bar.
    Progress {
        /// Normalized completion (`0.0..=1.0`).
        fraction: f32,
        /// Active fill color.
        fill: Color,
        /// Track background color.
        track: Color,
        /// Corner radius.
        radius: f32,
    },
    /// 12-bar audio spectrum visualizer.
    Spectrum {
        /// Normalized band levels (`0.0..=1.0`).
        bars: [f32; 12],
        /// Bar color.
        color: Color,
    },
    /// Telemetry sparkline curve.
    Sparkline {
        /// Normalized history samples (`0.0..=1.0`).
        samples: Vec<f32>,
        /// Stroke color.
        stroke: Color,
    },
    /// Blitted RGBA8 image buffer (thumbnails, album art, previews).
    RgbaImage {
        /// Pixel width.
        width: u32,
        /// Pixel height.
        height: u32,
        /// Shared immutable pixel bytes (`width * height * 4`).
        rgba: Arc<Vec<u8>>,
    },
}

/// Single UI node stored inside a generational [`UiTree`] arena.
#[derive(Debug, Clone)]
pub struct UiNode {
    /// Layout & visual styling.
    pub style: NodeStyle,
    /// Rendered content.
    pub content: WidgetContent,
    /// Ordered child node handles.
    pub children: Vec<NodeId>,
    /// Optional interactive action dispatched on click (e.g. `"panel:launcher"`).
    pub action: Option<String>,
}

/// Computed rectangle in logical surface coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    /// Left X coordinate.
    pub x: f32,
    /// Top Y coordinate.
    pub y: f32,
    /// Width in logical pixels.
    pub width: f32,
    /// Height in logical pixels.
    pub height: f32,
}

impl Rect {
    /// Returns `true` when `(px, py)` lies inside this rectangle.
    #[must_use]
    pub fn contains(self, px: f32, py: f32) -> bool {
        px >= self.x && py >= self.y && px <= self.x + self.width && py <= self.y + self.height
    }
}

/// Interactive click target resolved during layout.
#[derive(Debug, Clone, PartialEq)]
pub struct HitBox {
    /// Laid-out bounds.
    pub rect: Rect,
    /// Action identifier emitted when clicked.
    pub action: String,
}

/// Generational arena owning an entire surface's UI node graph.
///
/// Calling [`UiTree::clear`] drops all nodes in O(1) without reference cycles.
#[derive(Debug, Default)]
pub struct UiTree {
    nodes: SlotMap<NodeId, UiNode>,
    root: Option<NodeId>,
}

impl UiTree {
    /// Creates an empty arena UI tree.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Drops every node in O(1) and resets the root handle.
    pub fn clear(&mut self) {
        self.nodes.clear();
        self.root = None;
    }

    /// Inserts a node and returns its generational [`NodeId`].
    pub fn add_node(
        &mut self,
        style: NodeStyle,
        content: WidgetContent,
        action: Option<String>,
    ) -> NodeId {
        let id = self.nodes.insert(UiNode {
            style,
            content,
            children: Vec::new(),
            action,
        });
        if self.root.is_none() {
            self.root = Some(id);
        }
        id
    }

    /// Sets the explicit root node for layout and rendering.
    pub fn set_root(&mut self, root: NodeId) {
        self.root = Some(root);
    }

    /// Returns the active root node handle, if any.
    #[must_use]
    pub const fn root(&self) -> Option<NodeId> {
        self.root
    }

    /// Appends `child` to `parent`.
    pub fn append_child(&mut self, parent: NodeId, child: NodeId) {
        if let Some(node) = self.nodes.get_mut(parent) {
            node.children.push(child);
        }
    }

    /// Borrows a node by handle.
    #[must_use]
    pub fn get(&self, id: NodeId) -> Option<&UiNode> {
        self.nodes.get(id)
    }

    /// Number of currently live nodes in this arena.
    #[must_use]
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }
}

#[cfg(test)]
mod tests {
    use super::{NodeStyle, UiTree, WidgetContent};

    #[test]
    fn arena_clear_drops_all_nodes_in_o1() {
        let mut tree = UiTree::new();
        for _ in 0..10 {
            let root = tree.add_node(NodeStyle::default(), WidgetContent::Container, None);
            tree.set_root(root);
            for _ in 0..100 {
                let child = tree.add_node(NodeStyle::default(), WidgetContent::Container, None);
                tree.append_child(root, child);
            }
            assert_eq!(tree.node_count(), 101);
            tree.clear();
            assert_eq!(tree.node_count(), 0);
            assert!(tree.root().is_none());
        }
    }
}
