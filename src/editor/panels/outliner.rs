use crate::editor::theme::MonuPalette;
use bevy::prelude::*;
use bevy_egui::egui::{self, Color32, RichText};
use crate::engine::commands::EditorCommand;
use crate::engine::selection::EditorSelection;
use crate::engine::terrain::TerrainCommand;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OutlinerTarget {
    Entity(Entity),
    TerrainArea(crate::engine::terrain::TerrainId, IVec2),
    Landscape(crate::engine::terrain::TerrainId),
}

#[derive(Debug, Clone)]
pub struct OutlinerNode {
    pub target: OutlinerTarget,
    pub name: String,
    pub is_visible: bool,
    pub children: Vec<OutlinerNode>,
}

pub fn draw_exclusive(
    ui: &mut egui::Ui,
    selection: &mut EditorSelection,
    nodes: &[OutlinerNode],
    cmds: &mut Vec<EditorCommand>,
    terrain_cmds: &mut Vec<TerrainCommand>,
) {
    let filter_id = ui.make_persistent_id("outliner_search_filter");
    let mut filter = ui
        .ctx()
        .data_mut(|d| d.get_temp::<String>(filter_id).unwrap_or_default());

    ui.horizontal(|ui| {
        ui.heading("World Outliner");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if !filter.is_empty() && ui.small_button("✖").clicked() {
                filter.clear();
            }
            ui.add(
                egui::TextEdit::singleline(&mut filter)
                .hint_text("🔍 Поиск...")
                .desired_width(110.0),
            );
        });
    });
    ui.separator();

    let query = filter.to_ascii_lowercase();
    ui.ctx().data_mut(|d| d.insert_temp(filter_id, filter));

    egui::ScrollArea::vertical()
        .auto_shrink([false; 2])
        .show(ui, |ui| {
            for node in nodes {
                draw_node_recursive(ui, node, selection, cmds, terrain_cmds, &query);
            }
        });
}

fn draw_node_recursive(
    ui: &mut egui::Ui,
    node: &OutlinerNode,
    selection: &mut EditorSelection,
    cmds: &mut Vec<EditorCommand>,
    terrain_cmds: &mut Vec<TerrainCommand>,
    query: &str,
) {
    let matches_self = query.is_empty() || node.name.to_ascii_lowercase().contains(query);
    let has_matching_child = !query.is_empty() && any_child_matches(node, query);

    if !matches_self && !has_matching_child {
        return;
    }

    let is_selected = match node.target {
        OutlinerTarget::Entity(ent) => selection.is_selected(ent),
        _ => false,
    };

    let icon = match node.target {
        OutlinerTarget::Landscape(_) => "🏔",
        OutlinerTarget::TerrainArea(_, _) => "📁",
        OutlinerTarget::Entity(_) => {
            if node.children.is_empty() {
                "📦"
            } else {
                "📁"
            }
        }
    };

    if node.children.is_empty() {
        ui.horizontal(|ui| {
            ui.add_space(16.0);
            draw_node_row(ui, node, icon, is_selected, selection, cmds, terrain_cmds);
        });
    } else {
        let header_id = ui.make_persistent_id(("outliner_node", node.target));
        let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(
            ui.ctx(),
            header_id,
            matches!(node.target, OutlinerTarget::Landscape(_))
        );
        if has_matching_child {
            state.set_open(true);
        }

        state
            .show_header(ui, |ui| {
                draw_node_row(ui, node, icon, is_selected, selection, cmds, terrain_cmds);
            })
            .body(|ui| {
                for child in &node.children {
                    draw_node_recursive(ui, child, selection, cmds, terrain_cmds, query);
                }
            });
    }
}

fn draw_node_row(
    ui: &mut egui::Ui,
    node: &OutlinerNode,
    icon: &str,
    is_selected: bool,
    selection: &mut EditorSelection,
    cmds: &mut Vec<EditorCommand>,
    terrain_cmds: &mut Vec<TerrainCommand>,
) {
    let text_color = if node.is_visible {
        if is_selected {
            Color32::WHITE
        } else {
            MonuPalette::TEXT_PRIMARY
        }
    } else {
        MonuPalette::TEXT_MUTED
    };

    let label = RichText::new(format!("{icon} {}", node.name)).color(text_color);
    if ui.selectable_label(is_selected, label).clicked() {
        let multi = ui.input(|i| i.modifiers.shift || i.modifiers.ctrl || i.modifiers.command);
        match node.target {
            OutlinerTarget::Entity(ent) => {
                if multi {
                    selection.toggle_select(ent);
                } else {
                    selection.select_single(ent);
                }
            }
            OutlinerTarget::TerrainArea(_, _) => {
                if !multi {
                    selection.clear();
                }
                for child in &node.children {
                    if let OutlinerTarget::Entity(ent) = child.target {
                        if !selection.is_selected(ent) {
                            selection.entities.push(ent);
                        }
                        selection.primary = Some(ent);
                    }
                }
            }
            OutlinerTarget::Landscape(_) => {}
        }
    }

    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if ui.small_button("🗑").on_hover_text("Удалить").clicked() {
            match node.target {
                OutlinerTarget::Entity(ent) => {
                    cmds.push(EditorCommand::DeleteRecursive(ent));
                    selection.entities.retain(|&e| e != ent);
                    if selection.primary == Some(ent) {
                        selection.primary = selection.entities.last().copied();
                    }
                }
                OutlinerTarget::TerrainArea(_, area) => {
                    terrain_cmds.push(TerrainCommand::DeleteArea(area));
                }
                OutlinerTarget::Landscape(_) => {
                    terrain_cmds.push(TerrainCommand::DeleteLandscape);
                }
            }
        }

        let eye_icon = if node.is_visible { "👁" } else { "🚫" };
        if ui
            .small_button(eye_icon)
            .on_hover_text("Скрыть / Показать")
            .clicked()
        {
            match node.target {
                OutlinerTarget::Entity(ent) => {
                    cmds.push(EditorCommand::ToggleVisibility(ent));
                }
                OutlinerTarget::TerrainArea(tid, area) => {
                    terrain_cmds.push(TerrainCommand::ToggleAreaVisibility(area));
                }
                OutlinerTarget::Landscape(tid) => {
                    terrain_cmds.push(TerrainCommand::ToggleLandscapeVisibility);
                }
            }
        }
    });
}

fn any_child_matches(node: &OutlinerNode, query: &str) -> bool {
    node.children
    .iter()
    .any(|c| c.name.to_ascii_lowercase().contains(query) || any_child_matches(c, query))
}
