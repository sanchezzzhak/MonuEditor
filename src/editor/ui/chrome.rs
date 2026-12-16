use bevy_egui::egui;
use bevy::prelude::*;

use super::theme::MonuPalette;
use super::workspace;

use crate::editor::selection::{EditorSelection, GizmoMode};
use crate::editor::viewport::{ActiveViewportTool, ViewportInteraction};
use crate::editor::commands::ProjectCommand;

pub(super) fn draw_workspace_bar(
    ui: &mut egui::Ui,
    workspaces: &mut workspace::WorkspaceManager,
    global_windows: &mut workspace::GlobalEditorWindows,
) {
    egui::Frame::new()
        .fill(MonuPalette::BG_PANEL)
        .stroke(egui::Stroke::new(1.0, MonuPalette::BORDER))
        .inner_margin(egui::Margin::symmetric(10, 3))
        .show(ui, |ui| {
            ui.set_min_height(34.0);
            ui.set_max_height(34.0);

            ui.horizontal_centered(|ui| {
                ui.label(
                    egui::RichText::new("WORKSPACE")
                    .small()
                    .color(MonuPalette::MUTED),
                );

                ui.separator();

                for kind in [
                    workspace::WorkspaceKind::Level,
                    workspace::WorkspaceKind::Terrain,
                    workspace::WorkspaceKind::Material,
                    workspace::WorkspaceKind::Prefab,
                    workspace::WorkspaceKind::Animation,
                ] {
                    tool_button(
                        ui,
                        kind.title(),
                        workspaces.active == kind,
                        || workspaces.switch_to(kind),
                    );
                }

                ui.with_layout(
                    egui::Layout::right_to_left(egui::Align::Center),

                    |ui| {
                        if let Some(browser) =
                            global_windows.content_browsers.first_mut()
                        {
                            if ui
                                .selectable_label(
                                    browser.open,
                                    "Content Drawer",
                                )
                                .clicked()
                            {
                                browser.open = !browser.open;
                            }
                        }
                    },
                );
            });
        });
}


pub(super) fn draw_toolbar(
    ui: &mut egui::Ui,
    interaction: &mut ViewportInteraction,
    selection: &mut EditorSelection,
) {
    egui::Frame::new()
        .fill(MonuPalette::BG_PANEL)
        .stroke(egui::Stroke::new(1.0, MonuPalette::BORDER))
        .inner_margin(egui::Margin::symmetric(10, 4))
        .show(ui, |ui| {
            ui.set_min_height(42.0);
            ui.set_max_height(42.0);

            ui.horizontal_centered(|ui| {
                ui.label(
                    egui::RichText::new("TRANSFORM")
                    .small()
                    .color(MonuPalette::MUTED),
                );

                tool_button(
                    ui,
                    "Select",
                    selection.gizmo_mode == GizmoMode::Select,
                    || {
                        selection.gizmo_mode = GizmoMode::Select;
                        interaction.active_tool =
                            ActiveViewportTool::SelectAndTransform;
                    },
                );

                tool_button(
                    ui,
                    "Move",
                    selection.gizmo_mode == GizmoMode::Translate,
                    || {
                        selection.gizmo_mode = GizmoMode::Translate;
                        interaction.active_tool =
                            ActiveViewportTool::SelectAndTransform;
                    },
                );

                tool_button(
                    ui,
                    "Rotate",
                    selection.gizmo_mode == GizmoMode::Rotate,
                    || {
                        selection.gizmo_mode = GizmoMode::Rotate;
                        interaction.active_tool =
                            ActiveViewportTool::SelectAndTransform;
                    },
                );

                tool_button(
                    ui,
                    "Scale",
                    selection.gizmo_mode == GizmoMode::Scale,
                    || {
                        selection.gizmo_mode = GizmoMode::Scale;
                        interaction.active_tool =
                            ActiveViewportTool::SelectAndTransform;
                    },
                );

                ui.separator();

                ui.label(
                    egui::RichText::new("TERRAIN")
                    .small()
                    .color(MonuPalette::MUTED),
                );

                tool_button(
                    ui,
                    "Sculpt",
                    interaction.active_tool == ActiveViewportTool::TerrainSculpt,
                    || interaction.active_tool = ActiveViewportTool::TerrainSculpt,
                );

                tool_button(
                    ui,
                    "Holes",
                    interaction.active_tool == ActiveViewportTool::TerrainHoles,
                    || interaction.active_tool = ActiveViewportTool::TerrainHoles,
                );

                tool_button(
                    ui,
                    "Paint",
                    interaction.active_tool == ActiveViewportTool::TerrainPaint,
                    || interaction.active_tool = ActiveViewportTool::TerrainPaint,
                );

                ui.separator();

                tool_button(
                    ui,
                    "3D Cursor",
                    interaction.active_tool == ActiveViewportTool::Place3DCursor,
                    || interaction.active_tool = ActiveViewportTool::Place3DCursor,
                );
            });
        });
}

pub(super) fn tool_button(
    ui: &mut egui::Ui,
    label: &str,
    active: bool,
    on_click: impl FnOnce(),
) {
    let response = ui.selectable_label(
        active,
        egui::RichText::new(label).size(12.0),
    );

    if response.clicked() {
        on_click();
    }
}


pub(super) fn draw_top_menu(
    ui: &mut egui::Ui,
    project_commands: &mut MessageWriter<ProjectCommand>,
) {
    egui::Frame::new()
        .fill(MonuPalette::BG_DARKEST)
        .inner_margin(egui::Margin::symmetric(10, 4))
        .show(ui, |ui| {
            ui.set_min_height(36.0);
            ui.set_max_height(36.0);

            ui.horizontal_centered(|ui| {
                ui.label(
                    egui::RichText::new("MONU")
                    .strong()
                    .size(16.0)
                    .color(MonuPalette::ACCENT),
                );

                ui.separator();

                ui.menu_button("File", |ui| {
                    if ui.button("New Project...").clicked() {

                        if let Some(root) = rfd::FileDialog::new()
                            .set_title("Create Monu Project")
                            .pick_folder()
                        {
                            let name = root
                                .file_name()
                                .map(|name| name.to_string_lossy().into_owned());

                            if let Some(name) = name {
                                project_commands.write(
                                    ProjectCommand::CreateProject {
                                        root,
                                        name,
                                    },
                                );
                            }

                            ui.close();
                        }
                    }

                    if ui.button("Open Project...").clicked() {
                        if let Some(root) = rfd::FileDialog::new()
                            .set_title("Open Monu Project")
                            .pick_folder()
                        {
                            project_commands.write(
                                ProjectCommand::OpenProject { root },
                            );

                            ui.close();
                        }
                    }

                    ui.separator();

                    if ui.button("Save Project").clicked() {
                        project_commands.write(ProjectCommand::SaveProject);
                        ui.close();
                    }

                    if ui.button("Close Project").clicked() {
                        project_commands.write(ProjectCommand::CloseProject);
                        ui.close();
                    }
                });

                ui.menu_button("Edit", |ui| {
                    ui.label("Undo / Redo — coming soon");
                });

                ui.menu_button("Window", |ui| {
                    ui.label("Editor panels");
                });

                ui.menu_button("Help", |ui| {
                    ui.label("Monu Engine");
                });

                ui.separator();

                if ui.button("Save").clicked() {
                    project_commands.write(ProjectCommand::SaveProject);
                }

                ui.with_layout(
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        ui.label(
                            egui::RichText::new("MONU ENGINE")
                            .small()
                            .color(MonuPalette::MUTED),
                        );
                    },
                );
            });
        });
}

