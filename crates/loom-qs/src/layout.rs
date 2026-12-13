//! Deterministic flexbox layout calculation via `taffy` 0.7.

use std::collections::HashMap;

use taffy::prelude::*;

use crate::arena::{Direction, HitBox, Justify, NodeId, Rect, UiTree, WidgetContent};

/// Computed layout positions and interactive hit targets for a [`UiTree`].
#[derive(Debug, Default)]
pub struct LayoutResult {
    /// Absolute logical rectangles keyed by arena [`NodeId`].
    pub rects: HashMap<NodeId, Rect>,
    /// Ordered clickable targets (paint order: later items win on overlap).
    pub hit_boxes: Vec<HitBox>,
}

/// Computes layout for `tree` within `(width, height)` logical surface bounds.
#[must_use]
pub fn compute_layout(tree: &UiTree, width: f32, height: f32) -> LayoutResult {
    let Some(root_id) = tree.root() else {
        return LayoutResult::default();
    };

    let mut taffy: TaffyTree<NodeId> = TaffyTree::new();
    let mut id_map: HashMap<NodeId, taffy::NodeId> = HashMap::with_capacity(tree.node_count());

    let Ok(taffy_root) = build_taffy_node(tree, root_id, &mut taffy, &mut id_map) else {
        return LayoutResult::default();
    };

    let available = Size {
        width: AvailableSpace::Definite(width),
        height: AvailableSpace::Definite(height),
    };
    if taffy.compute_layout(taffy_root, available).is_err() {
        return LayoutResult::default();
    }

    let mut result = LayoutResult {
        rects: HashMap::with_capacity(tree.node_count()),
        hit_boxes: Vec::new(),
    };
    collect_rects(tree, root_id, 0.0, 0.0, &taffy, &id_map, &mut result);
    result
}

/// Resolves the top-most clickable action at `(px, py)`.
#[must_use]
pub fn hit_test(hit_boxes: &[HitBox], px: f32, py: f32) -> Option<&str> {
    hit_boxes
        .iter()
        .rev()
        .find(|hb| hb.rect.contains(px, py))
        .map(|hb| hb.action.as_str())
}

fn build_taffy_node(
    tree: &UiTree,
    id: NodeId,
    taffy: &mut TaffyTree<NodeId>,
    id_map: &mut HashMap<NodeId, taffy::NodeId>,
) -> Result<taffy::NodeId, taffy::TaffyError> {
    let Some(node) = tree.get(id) else {
        return taffy.new_leaf(Style::default());
    };

    let mut taffy_children = Vec::with_capacity(node.children.len());
    for &child in &node.children {
        taffy_children.push(build_taffy_node(tree, child, taffy, id_map)?);
    }

    let (intrinsic_w, intrinsic_h) = intrinsic_size(&node.content);

    let style = Style {
        display: Display::Flex,
        flex_direction: match node.style.direction {
            Direction::Row => FlexDirection::Row,
            Direction::Column => FlexDirection::Column,
        },
        align_items: if node.style.align_center {
            Some(AlignItems::Center)
        } else {
            None
        },
        justify_content: Some(match node.style.justify {
            Justify::Start => JustifyContent::Start,
            Justify::Center => JustifyContent::Center,
            Justify::End => JustifyContent::End,
            Justify::SpaceBetween => JustifyContent::SpaceBetween,
        }),
        flex_grow: node.style.flex_grow,
        gap: Size {
            width: length(node.style.gap),
            height: length(node.style.gap),
        },
        padding: taffy::Rect {
            left: length(node.style.padding_x),
            right: length(node.style.padding_x),
            top: length(node.style.padding_y),
            bottom: length(node.style.padding_y),
        },
        size: Size {
            width: node.style.width.or(intrinsic_w).map_or_else(auto, length),
            height: node.style.height.or(intrinsic_h).map_or_else(auto, length),
        },
        min_size: Size {
            width: node.style.min_width.map_or_else(auto, length),
            height: node.style.min_height.map_or_else(auto, length),
        },
        ..Default::default()
    };

    let taffy_id = if taffy_children.is_empty() {
        taffy.new_leaf_with_context(style, id)?
    } else {
        let tid = taffy.new_with_children(style, &taffy_children)?;
        let _ = taffy.set_node_context(tid, Some(id));
        tid
    };
    id_map.insert(id, taffy_id);
    Ok(taffy_id)
}

#[allow(clippy::cast_precision_loss)]
fn intrinsic_size(content: &WidgetContent) -> (Option<f32>, Option<f32>) {
    match content {
        WidgetContent::Container => (None, None),
        WidgetContent::Text { text, size, .. } => {
            let line_count = text.lines().count().max(1) as f32;
            let max_chars = text.lines().map(|l| l.chars().count()).max().unwrap_or(0) as f32;
            let est_w = (max_chars * size * 0.56).max(4.0);
            let est_h = (line_count * size * 1.32).max(size + 2.0);
            (Some(est_w), Some(est_h))
        }
        WidgetContent::Icon { size, .. } => (Some(*size), Some(*size)),
        WidgetContent::Progress { .. } => (Some(100.0), Some(8.0)),
        WidgetContent::Spectrum { .. } => (Some(64.0), Some(20.0)),
        WidgetContent::Sparkline { .. } => (Some(120.0), Some(36.0)),
        WidgetContent::RgbaImage { width, height, .. } => {
            (Some(*width as f32), Some(*height as f32))
        }
    }
}

fn collect_rects(
    tree: &UiTree,
    id: NodeId,
    origin_x: f32,
    origin_y: f32,
    taffy: &TaffyTree<NodeId>,
    id_map: &HashMap<NodeId, taffy::NodeId>,
    out: &mut LayoutResult,
) {
    let Some(&taffy_id) = id_map.get(&id) else {
        return;
    };
    let Ok(layout) = taffy.layout(taffy_id) else {
        return;
    };
    let rect = Rect {
        x: origin_x + layout.location.x,
        y: origin_y + layout.location.y,
        width: layout.size.width,
        height: layout.size.height,
    };
    out.rects.insert(id, rect);

    if let Some(node) = tree.get(id) {
        if let Some(ref action) = node.action {
            out.hit_boxes.push(HitBox {
                rect,
                action: action.clone(),
            });
        }
        for &child in &node.children {
            collect_rects(tree, child, rect.x, rect.y, taffy, id_map, out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{compute_layout, hit_test};
    use crate::arena::{Direction, Justify, NodeStyle, UiTree, WidgetContent};

    #[test]
    fn lays_out_row_children_and_resolves_hit_test() {
        let mut tree = UiTree::new();
        let root = tree.add_node(
            NodeStyle {
                width: Some(400.0),
                height: Some(40.0),
                direction: Direction::Row,
                justify: Justify::SpaceBetween,
                padding_x: 10.0,
                padding_y: 4.0,
                ..NodeStyle::default()
            },
            WidgetContent::Container,
            None,
        );
        let left = tree.add_node(
            NodeStyle {
                width: Some(60.0),
                height: Some(32.0),
                ..NodeStyle::default()
            },
            WidgetContent::Container,
            Some("left".to_owned()),
        );
        let right = tree.add_node(
            NodeStyle {
                width: Some(60.0),
                height: Some(32.0),
                ..NodeStyle::default()
            },
            WidgetContent::Container,
            Some("right".to_owned()),
        );
        tree.append_child(root, left);
        tree.append_child(root, right);

        let res = compute_layout(&tree, 400.0, 40.0);
        assert_eq!(hit_test(&res.hit_boxes, 25.0, 20.0), Some("left"));
        assert_eq!(hit_test(&res.hit_boxes, 365.0, 20.0), Some("right"));
        assert_eq!(hit_test(&res.hit_boxes, 200.0, 20.0), None);
    }
}
