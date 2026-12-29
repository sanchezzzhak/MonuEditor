mod details;
mod minimap;
mod outliner;
mod status_bar;
mod terrain;
mod top_bar;
mod rock_modal;
mod cave_editor;
mod content_browser;
mod details_material;
mod material_graph;
mod material_details;
mod environment;
mod world_settings;
mod mask_editor;
mod terrain_manager;
mod level_manager;


use bevy::diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin};
use bevy::ecs::system::SystemState;
use bevy::prelude::*;
use bevy_egui::{
    egui, EguiContexts, EguiPlugin, EguiPrimaryContextPass,
    EguiTextureHandle, EguiGlobalSettings, PrimaryEguiContext,
};
use egui_dock::{DockArea, DockState, TabViewer};
use outliner::{OutlinerNode, OutlinerTarget};

use crate::engine::tasks::TaskEntry;
use crate::engine::camera::FlyCamera;
use crate::engine::commands::EditorCommand;
use crate::engine::settings::LevelSettings;
use crate::engine::terrain::{TerrainBrush, TerrainChunk, TerrainCommand, TerrainCutTool, TerrainHeightmap};
use crate::engine::world::LevelObject;
use crate::engine::CellCoord;
use crate::engine::selection::EditorSelection;
use crate::engine::assets::{AssetId, AssetKind, AssetRegistry, AssetStorage};
use crate::engine::prefab::{
    PrefabDocument,
    PrefabEntity,
    PrefabEntityKind,
    PrefabTransform,
};
use crate::engine::project::ProjectPaths;
use terrain::heightmap_preview::HeightmapPreviewState;

use crate::editor::state::{EditorMode, EditorTab, EditorUiState};
use crate::editor::theme::{setup_editor_theme, EditorDockStyle, MonuPalette};
use crate::editor::workspaces::prefab::PrefabWorkspaceState;

pub struct EditorUiPlugin;


impl Plugin for EditorUiPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((EguiPlugin::default(), FrameTimeDiagnosticsPlugin::default()))
            .add_systems(Startup, restore_terrain_display_mode)
            .add_systems(PreStartup, disable_auto_egui_context)
            .add_systems(Update, attach_primary_egui_context)
            .init_resource::<crate::engine::materials::MaterialLibrary>()
            .init_resource::<crate::editor::settings::preferences::EditorPreferencesState>()
            .init_resource::<crate::editor::localization::Localization>()
            .init_resource::<EditorUiState>()
            .init_resource::<HeightmapPreviewState>()
            .init_resource::<material_graph::MaterialGraphEditorState>()
            .init_resource::<rock_modal::RockGeneratorModalState>()
            .init_resource::<content_browser::ContentBrowserState>()
            .init_resource::<PrefabWorkspaceState>()
            .add_systems(Startup, setup_editor_theme)
            .add_systems(EguiPrimaryContextPass, draw_editor_ui);
    }
}

fn restore_terrain_display_mode(
    preferences: Res<crate::editor::settings::preferences::EditorPreferencesState>,
    mut display_mode: ResMut<crate::engine::terrain::TerrainDisplayMode>,
) {
    *display_mode = preferences.preferences.terrain_display_mode;
}

/// Отключаем автоматическое назначение Egui первой попавшейся камере.
fn disable_auto_egui_context(
    mut settings: ResMut<EguiGlobalSettings>,
) {
    settings.auto_create_primary_context = false;
}

/// Закрепляем основной Egui-контекст за камерой редактора.
fn attach_primary_egui_context(
    mut commands: Commands,
    cameras: Query<Entity, Added<FlyCamera>>,
) {
    for entity in &cameras {
        commands.entity(entity).insert(PrimaryEguiContext);
    }
}

fn draw_editor_ui(world: &mut World) {
    let Some((
        egui_ctx,
        preview_texture_id,
        material_preview_texture_id,
    )) = extract_egui_ctx(world) else {
        return;
    };

    let mut frame = EditorFrameContext::extract(world);
    

    handle_camera_bookmarks_hotkeys(world, &egui_ctx, &mut frame);
    rock_modal::draw_rock_generator_modal(&egui_ctx, &mut frame);
    render_editor_panels(world, &egui_ctx, &mut frame, preview_texture_id, material_preview_texture_id);

    // Обрабатываем запрос открытия Prefab из Content Browser.
    process_prefab_stage_request(world, &mut frame);

    if let Some(mut preferences) =
        world.get_resource_mut::<crate::editor::settings::preferences::EditorPreferencesState>()
    {
        crate::editor::settings::preferences::draw_setup_dialog(
            &egui_ctx,
            &mut preferences,
        );
    }

    crate::editor::preview::sync_prefab_preview(
        world,
        frame.prefab_stage.opened
        .as_ref()
        .map(|(asset_id, document)| (*asset_id, document)),
    );

    frame.commit(world, &egui_ctx);
}

fn process_prefab_stage_request(
    world: &World,
    frame: &mut EditorFrameContext,
) {
    let Some(asset_id) = frame.browser_state.open_prefab.take() else {
        return;
    };

    let result = {
        let Some(paths) = world
            .get_resource::<ProjectPaths>()
            .filter(|paths| paths.active)
            else {
                frame.browser_state.status_message =
                    Some("Нет активного проекта".to_string());
                return;
            };

        let Some(registry) = world.get_resource::<AssetRegistry>() else {
            frame.browser_state.status_message =
                Some("Asset Registry недоступен".to_string());
            return;
        };

        let Some(path) = registry.resolve(&paths.content_dir, asset_id) else {
            frame.browser_state.status_message =
                Some("Prefab не найден в Asset Registry".to_string());
            return;
        };

        PrefabDocument::load(&path)
    };

    match result {
        Ok(document) => {
            info!("Открыт Prefab Stage: {}", document.name);

            let root_id = document.entities
                .iter()
                .find(|entity| entity.parent.is_none())
                .map(|entity| entity.local_id);

            frame.prefab_stage.selected_local_id = root_id;
            frame.prefab_stage.saved_snapshot = ron::ser::to_string(&document).unwrap_or_default();
            frame.prefab_stage.opened = Some((asset_id, document));

            let camera_bookmark = crate::editor::state::CameraBookmark {
                world_pos: frame.settings.space.to_world_pos(
                    frame.cam_cell,
                    frame.cam_tf.translation,
                ),
                rotation: frame.cam_tf.rotation,
            };

            if let Some(camera) = frame.ui_state.switch_workspace(
                &mut frame.dock_state,
                crate::editor::state::WorkspaceKind::Prefab,
                camera_bookmark,
            ) {
                frame.pending_cmds.push(EditorCommand::SetCameraTransform {
                    world_pos: camera.world_pos,
                    rotation: camera.rotation,
                });
            }
        }
        Err(error) => {
            error!("Не удалось открыть Prefab Stage: {error}");

            frame.browser_state.status_message =
                Some(format!("Ошибка открытия Prefab: {error}"));
        }
    }
}

fn extract_egui_ctx(
    world: &mut World,
) -> Option<(
    egui::Context,
    Option<egui::TextureId>,
    Option<egui::TextureId>,
)> {
    let prefab_image = world
        .get_resource::<crate::editor::preview::PreviewManager>()
        .map(|preview| preview.image.clone());

    let material_image = world
        .get_resource::<crate::editor::material_preview::MaterialPreviewState>()
        .map(|preview| preview.image.clone());

    let (egui_ctx, prefab_texture_id, material_texture_id) = {
        let mut ctx_state: SystemState<EguiContexts> =
            SystemState::new(world);

        let mut contexts = ctx_state.get_mut(world).ok()?;
        let egui_ctx = contexts.ctx_mut().ok()?.clone();

        let prefab_texture_id = prefab_image.map(|image| {
            contexts.add_image(EguiTextureHandle::Strong(image))
        });

        let material_texture_id = material_image.map(|image| {
            contexts.add_image(EguiTextureHandle::Strong(image))
        });

        (egui_ctx, prefab_texture_id, material_texture_id)
    };

    if world.get_resource::<EditorDockStyle>().is_none() {
        crate::editor::theme::install_unicode_fallback_font(&egui_ctx);
        egui_extras::install_image_loaders(&egui_ctx);
        crate::editor::theme::apply_monu_theme_to_ctx(&egui_ctx);

        let dock_style =
            crate::editor::theme::build_dock_style_from_ctx(&egui_ctx);

        world.insert_resource(EditorDockStyle(dock_style));
    }

    Some((egui_ctx, prefab_texture_id, material_texture_id))
}

struct EditorFrameContext {
    dock_style: Option<egui_dock::Style>,
    localization: crate::editor::localization::Localization,
    ui_state: EditorUiState,
    interaction: crate::engine::interaction::ViewportInteraction,
    preview_state: HeightmapPreviewState,
    dock_state: DockState<EditorTab>,
    active_tasks: Vec<crate::engine::tasks::TaskEntry>,
    cam_tf: Transform,
    cam_cell: CellCoord,
    outliner_tree: Vec<OutlinerNode>,
    chunk_coords: Vec<IVec2>,
    fps: f64,
    frame_ms: f64,
    pending_cmds: Vec<EditorCommand>,
    pending_terrain_cmds: Vec<TerrainCommand>,
    pending_cave_cmds: Vec<crate::engine::generators::CaveCommand>,
    pending_project_cmds: Vec<crate::engine::project::ProjectCommand>,
    can_undo: bool,
    can_redo: bool,
    pending_history_cmds: Vec<crate::engine::history::HistoryCommand>,
    cave_tool: crate::engine::generators::CaveSculptTool,
    settings: LevelSettings,
    brush: TerrainBrush,
    cut_tool: TerrainCutTool,
    selection: EditorSelection,
    rock_modal: rock_modal::RockGeneratorModalState,
    browser_state: content_browser::ContentBrowserState,
    material_lib: crate::engine::materials::MaterialLibrary,
    mat_graph_state: material_graph::MaterialGraphEditorState,
    paint_brush: crate::engine::terrain::TerrainPaintBrush,
    prefab_stage: PrefabWorkspaceState,
    env_settings: crate::engine::environment::MonuEnvironmentSettings,
    env_runtime: crate::engine::environment::MonuEnvironmentRuntime,

}

impl EditorFrameContext {
    fn extract_localization(world: &World) -> crate::editor::localization::Localization {
        let preferences = world
            .get_resource::<crate::editor::settings::preferences::EditorPreferencesState>()
            .map(|state| state.preferences.clone())
            .unwrap_or_default();

        let mut localization = world
            .get_resource::<crate::editor::localization::Localization>()
            .cloned()
            .unwrap_or_default();

        localization.apply_preferences(&preferences);

        localization
    }

    fn extract_chunk_coords(world: &mut World) -> Vec<IVec2> {
        world
        .query::<&TerrainChunk>()
        .iter(world)
        .map(|c| c.coord)
        .collect()
    }
    
    fn extract_camera(world: &mut World) -> (Transform, CellCoord) {
        world
        .query_filtered::<(&Transform, &CellCoord), With<FlyCamera>>()
        .iter(world)
        .next()
        .map(|(tf, c)| (*tf, *c))
        .unwrap_or_default()
    }

    fn extract_frame_diagnostics(world: &World) -> (f64, f64) {
        world
        .get_resource::<DiagnosticsStore>()
        .map(|diag| {
            let fps = diag
                .get(&FrameTimeDiagnosticsPlugin::FPS)
                .and_then(|d| d.smoothed())
                .unwrap_or(0.0);
            let ms = diag
                .get(&FrameTimeDiagnosticsPlugin::FRAME_TIME)
                .and_then(|d| d.smoothed())
                .unwrap_or(0.0);
            (fps, ms)
        })
        .unwrap_or((0.0, 0.0))
    }

    fn extract_active_tasks(world: &World) -> Vec<TaskEntry> {
        world
        .get_resource::<crate::engine::tasks::BackgroundTasks>()
        .map(|t| t.snapshot())
        .unwrap_or_default()
    }

    fn extract_ui(world: &mut World) -> (Option<egui_dock::Style>, EditorUiState, DockState<EditorTab>) {
        let dock_style = world.get_resource::<EditorDockStyle>().map(|s| s.0.clone());
        let mut ui_state = world.remove_resource::<EditorUiState>().unwrap_or_default();
        let dock_state = std::mem::replace(ui_state.current_dock_mut(), DockState::new(vec![]));
        (dock_style, ui_state, dock_state)
    }

    fn extract_preview_state(world: &mut World) -> HeightmapPreviewState {
        let preview_state = world
            .remove_resource::<HeightmapPreviewState>()
            .unwrap_or_default();
        preview_state
    }

    fn extract(world: &mut World) -> Self {
        let (dock_style, ui_state,  dock_state) = Self::extract_ui(world);
        let (cam_tf, cam_cell) = Self::extract_camera(world);
        let (fps, frame_ms) = Self::extract_frame_diagnostics(world);
        let hist = world.resource::<crate::engine::history::EditorHistory>();
        let can_undo = hist.can_undo();
        let can_redo = hist.can_redo();

        Self {
            dock_style,
            localization: Self::extract_localization(world),
            ui_state,
            interaction: world.resource::<crate::engine::interaction::ViewportInteraction>().clone(),
            preview_state: Self::extract_preview_state(world),
            dock_state,
            active_tasks: Self::extract_active_tasks(world),
            cam_tf,
            cam_cell,
            outliner_tree:  build_outliner_tree(world),
            chunk_coords: Self::extract_chunk_coords(world),
            fps,
            frame_ms,
            pending_cmds: Vec::new(),
            pending_terrain_cmds: Vec::new(),
            pending_cave_cmds: Vec::new(),
            pending_project_cmds: Vec::new(),
            can_undo,
            can_redo,
            pending_history_cmds: Vec::new(),
            cave_tool: world.resource::<crate::engine::generators::CaveSculptTool>().clone(),
            settings: world.resource::<LevelSettings>().clone(),
            brush: world.resource::<TerrainBrush>().clone(),
            cut_tool: world.resource::<TerrainCutTool>().clone(),
            selection: world.resource::<EditorSelection>().clone(),
            rock_modal: world.resource::<rock_modal::RockGeneratorModalState>().clone(),
            browser_state: world.remove_resource::<content_browser::ContentBrowserState>().unwrap_or_default(),
            material_lib: world.remove_resource::<crate::engine::materials::MaterialLibrary>().unwrap_or_default(),
            mat_graph_state: world.remove_resource::<material_graph::MaterialGraphEditorState>().unwrap_or_default(),
            paint_brush: world.remove_resource::<crate::engine::terrain::TerrainPaintBrush>().unwrap_or_default(),
            prefab_stage: world.remove_resource::<PrefabWorkspaceState>().unwrap_or_default(),
            env_settings: world.resource::<crate::engine::environment::MonuEnvironmentSettings>().clone(),
            env_runtime: world.resource::<crate::engine::environment::MonuEnvironmentRuntime>().clone(),
        }
    }

}

fn render_editor_panels(
    world: &mut World,
    egui_ctx: &egui::Context,
    frame: &mut EditorFrameContext,
    preview_texture_id: Option<egui::TextureId>,
    material_preview_texture_id: Option<egui::TextureId>,
) {
    
    egui::Area::new(egui::Id::new("editor_root_area"))
        .fixed_pos(egui::Pos2::ZERO)
        .default_size(egui_ctx.content_rect().size())
        .order(egui::Order::Background)
        .interactable(true)
        .show(egui_ctx, |ui| {
            ui.set_min_size(egui_ctx.content_rect().size());
            ui.set_max_size(egui_ctx.content_rect().size());
            
            let zero_frame = egui::Frame::new()
                .inner_margin(egui::Margin::ZERO)
                .outer_margin(egui::Margin::ZERO);

            // Верхняя панель
            egui::Panel::top("top_header_container")
                .frame(zero_frame)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                    let mut fly_cam_state: SystemState<Query<&mut FlyCamera>> =
                        SystemState::new(world);
                    if let Ok(mut cam_q) = fly_cam_state.get_mut(world) {
                        if let Ok(mut fly_cam) = cam_q.single_mut() {

                            top_bar::draw_top_bar_exclusive(
                                ui,
                                frame,
                                &mut fly_cam,
                            );
                        }
                    }
                });

            // Нижняя строка состояния
            let status_resp = egui::Panel::bottom("bottom_status_bar")
                .frame(zero_frame)
                .show(ui, |ui| {
                    status_bar::draw_status_bar_exclusive(
                        ui,
                        frame,
                    );
                });

            draw_content_drawer(
                ui,
                egui_ctx,
                frame,
                status_resp.response.rect,
                world,
            );

            // Временно отделяем DockState от общего контекста кадра.
            let dock_style = frame.dock_style.clone();
            let mut dock_state = std::mem::replace(
                &mut frame.dock_state,
                DockState::new(vec![]),
            );

            let mut viewer = MonuTabViewer {
                world,
                frame,
                preview_texture_id,  // todo переименвать в preb_preview_texture_id или сделать общию структуру.
                close_prefab_stage: false,
                material_preview_texture_id,
            };

            let mut dock_area = DockArea::new(&mut dock_state)
                .show_leaf_collapse_buttons(false)
                .show_leaf_close_all_buttons(false);

            if let Some(style) = dock_style {
                dock_area = dock_area.style(style);
            }

            dock_area.show_inside(ui, &mut viewer);
            let close_stage = viewer.close_prefab_stage;
            drop(viewer);

            // Возвращаем раскладку панелей в контекст кадра.
            frame.dock_state = dock_state;

            if close_stage {
                frame.prefab_stage.opened = None;
                frame.prefab_stage.saved_snapshot.clear();

                EditorUiState::open_or_focus_in_dock(
                    &mut frame.dock_state,
                    EditorTab::Viewport,
                );
            }
            
        });
}

impl EditorFrameContext {
    fn commit(mut self, world: &mut World, egui_ctx: &egui::Context) {
        *self.ui_state.current_dock_mut() = self.dock_state;

        let over_ui = compute_pointer_over_ui(egui_ctx);
        self.ui_state.pointer_over_ui = over_ui;
        self.interaction.pointer_over_ui = over_ui;

        *world.resource_mut::<crate::engine::interaction::ViewportInteraction>() = self.interaction;
        *world.resource_mut::<LevelSettings>() = self.settings;
        *world.resource_mut::<TerrainBrush>() = self.brush;
        *world.resource_mut::<TerrainCutTool>() = self.cut_tool;
        *world.resource_mut::<EditorSelection>() = self.selection;
        *world.resource_mut::<rock_modal::RockGeneratorModalState>() = self.rock_modal;
        *world.resource_mut::<crate::engine::generators::CaveSculptTool>() = self.cave_tool;
        *world.resource_mut::<crate::engine::environment::MonuEnvironmentSettings>() = self.env_settings;
        *world.resource_mut::<crate::engine::environment::MonuEnvironmentRuntime>() = self.env_runtime;
        
        for cmd in self.pending_cmds {
            world.write_message(cmd);
        }
        for tcmd in self.pending_terrain_cmds {
            world.write_message(tcmd);
        }
        for ccmd in self.pending_cave_cmds {
            world.write_message(ccmd);
        }
        for pcmd in self.pending_project_cmds {
            world.write_message(pcmd);
        }
        for hcmd in self.pending_history_cmds {
            world.write_message(hcmd);
        }

        world.insert_resource(self.localization);
        world.insert_resource(self.ui_state);
        world.insert_resource(self.preview_state);
        world.insert_resource(self.browser_state);
        world.insert_resource(self.material_lib);
        world.insert_resource(self.mat_graph_state);
        world.insert_resource(self.paint_brush);
        world.insert_resource(self.prefab_stage);
        


    }
}


fn draw_prefab_stage_tab(
    ui: &mut egui::Ui,
    world: &mut World,
    stage: &mut PrefabWorkspaceState,
    preview_texture_id: Option<egui::TextureId>,
) {
    let Some((asset_id, document)) = stage.opened.as_mut() else {
        ui.weak("Prefab не открыт.");
        return;
    };

    let current_snapshot = ron::ser::to_string(document)
        .unwrap_or_default();

    let is_dirty = current_snapshot != stage.saved_snapshot;

    ui.horizontal(|ui| {
        ui.heading(format!("Prefab Stage — {}", document.name));

        ui.separator();

        if is_dirty {
            ui.colored_label(
                egui::Color32::YELLOW,
                "● Изменения не сохранены",
            );
        } else {
            ui.weak("Сохранено");
        }

        ui.with_layout(
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| {
                if ui.button("Save").clicked() {
                    match save_prefab_stage(
                        world,
                        *asset_id,
                        document,
                    ) {
                        Ok(()) => {
                            stage.saved_snapshot =
                                ron::ser::to_string(document)
                                .unwrap_or_default();

                            info!("Prefab сохранён: {}", document.name);
                        }
                        Err(error) => {
                            error!("Ошибка сохранения Prefab: {error}");
                        }
                    }
                }

                if ui.add_enabled(
                    is_dirty,
                    egui::Button::new("Revert"),
                ).clicked() {
                    match ron::from_str::<PrefabDocument>(
                        &stage.saved_snapshot,
                    ) {
                        Ok(restored) => {
                            *document = restored;

                            stage.selected_local_id =
                                document.entities
                                .iter()
                                .find(|entity| entity.parent.is_none())
                                .map(|entity| entity.local_id);
                        }
                        Err(error) => {
                            error!("Ошибка восстановления Prefab: {error}");
                        }
                    }
                }
            },
        );
    });

    ui.separator();

    let available = ui.available_size();

    if let Some(texture_id) = preview_texture_id {
        ui.centered_and_justified(|ui| {
            ui.add(
                egui::Image::new((texture_id, available))
                .maintain_aspect_ratio(true),
            );
        });
    } else {
        ui.centered_and_justified(|ui| {
            ui.weak("Preview недоступен.");
        });
    }
}


/// Отображает иерархию объектов документа Prefab.
fn draw_prefab_outliner(
    ui: &mut egui::Ui,
    document: &mut PrefabDocument,
    selected_id: &mut Option<u32>,
) {
    ui.heading("Prefab Hierarchy");
    ui.separator();

    let selected_is_root = selected_id.is_some_and(|id| {
        document.entities.iter().any(|entity| {
            entity.local_id == id && entity.parent.is_none()
        })
    });

    let mut add_kind = None;
    let mut delete_selected = false;
    let mut reparent = None;

    ui.horizontal_wrapped(|ui| {
        if ui.button("+ Empty").clicked() {
            add_kind = Some(("Empty", PrefabEntityKind::Empty));
        }

        if ui.button("+ Cube").clicked() {
            add_kind = Some((
                "Cube",
                PrefabEntityKind::Cube { size: [1.0; 3] },
            ));
        }

        if ui.button("+ Plane").clicked() {
            add_kind = Some((
                "Plane",
                PrefabEntityKind::Plane { size: 1.0 },
            ));
        }

        if ui.add_enabled(
            selected_id.is_some() && !selected_is_root,
            egui::Button::new("Delete"),
        ).clicked() {
            delete_selected = true;
        }
    });

    ui.separator();

    if document.entities.is_empty() {
        ui.weak("Prefab не содержит объектов.");
        return;
    }

    egui::ScrollArea::vertical().show(ui, |ui| {
        let mut visited = std::collections::HashSet::new();

        draw_prefab_outliner_branch(
            ui,
            document,
            None,
            0,
            selected_id,
            &mut visited,
            &mut reparent,
        );
    });

    if let Some((child_id, parent_id)) = reparent {
        if let Err(error) = reparent_prefab_entity(
            document,
            child_id,
            parent_id,
        ) {
            warn!("Не удалось переместить объект Prefab: {error}");
        }
    }

    if let Some((name, kind)) = add_kind {
        add_prefab_entity(document, name, kind);

        if let Some(new_id) = document.entities
            .iter()
            .map(|entity| entity.local_id)
            .max()
        {
            *selected_id = Some(new_id);
        }
    }

    if delete_selected {
        if let Some(id) = *selected_id {
            remove_prefab_subtree(document, id);

            *selected_id = document.entities
                .iter()
                .find(|entity| entity.parent.is_none())
                .map(|entity| entity.local_id);
        }
    }
}

/// Рекурсивно отображает дочерние объекты Prefab.
fn draw_prefab_outliner_branch(
    ui: &mut egui::Ui,
    document: &PrefabDocument,
    parent_id: Option<u32>,
    depth: usize,
    selected_id: &mut Option<u32>,
    visited: &mut std::collections::HashSet<u32>,
    reparent: &mut Option<(u32, u32)>,
) {
    let children: Vec<(u32, String, &'static str)> = document.entities
        .iter()
        .filter(|entity| entity.parent == parent_id)
        .map(|entity| {
            let icon = match &entity.kind {
                PrefabEntityKind::Empty => "◇",
                PrefabEntityKind::Cube { .. } => "□",
                PrefabEntityKind::Plane { .. } => "▱",
                PrefabEntityKind::GltfMesh { .. } => "▣",
                PrefabEntityKind::NestedPrefab { .. } => "▤",
            };

            (entity.local_id, entity.name.clone(), icon)
        })
        .collect();

    for (local_id, name, icon) in children {
        // Защита от повреждённой иерархии.
        if !visited.insert(local_id) {
            continue;
        }

        let response = ui.horizontal(|ui| {
            ui.add_space(depth as f32 * 16.0);

            let drag = ui.dnd_drag_source(
                egui::Id::new(("prefab_entity", local_id)),
                local_id,
                |ui| {
                    ui.selectable_label(
                        *selected_id == Some(local_id),
                        format!("{icon} {name}"),
                    )
                },
            );

            if drag.inner.clicked() {
                *selected_id = Some(local_id);
            }

            drag.response
        }).inner;

        if let Some(payload) = response.dnd_hover_payload::<u32>() {
            if is_valid_prefab_parent(document, *payload, local_id) {
                ui.painter().rect_stroke(
                    response.rect,
                    2.0,
                    egui::Stroke::new(
                        1.5,
                        egui::Color32::LIGHT_GREEN,
                    ),
                    egui::StrokeKind::Inside,
                );
            }
        }

        if let Some(payload) = response.dnd_release_payload::<u32>() {
            if is_valid_prefab_parent(document, *payload, local_id) {
                *reparent = Some((*payload, local_id));
            }
        }

        draw_prefab_outliner_branch(
            ui,
            document,
            Some(local_id),
            depth + 1,
            selected_id,
            visited,
            reparent,
        );
    }
}


/// Отображает и редактирует свойства выбранного объекта Prefab.
fn draw_prefab_details(
    ui: &mut egui::Ui,
    document: &mut PrefabDocument,
    selected_id: Option<u32>,
) {
    let Some(selected_id) = selected_id else {
        ui.weak("Выберите объект в Prefab Hierarchy.");
        return;
    };

    let Some(entity) = document.entities
        .iter_mut()
        .find(|entity| entity.local_id == selected_id)
        else {
            ui.weak("Объект не найден.");
            return;
        };

    ui.heading(&entity.name);
    ui.label(format!("Local ID: {}", entity.local_id));
    ui.separator();

    ui.label("Имя");
    ui.text_edit_singleline(&mut entity.name);

    ui.checkbox(&mut entity.hidden, "Скрытый объект");

    ui.separator();

    egui::CollapsingHeader::new("Transform")
        .default_open(true)
        .show(ui, |ui| {
            draw_prefab_vec3(
                ui,
                "Position",
                &mut entity.transform.translation,
                0.1,
            );

            // Кватернион отображаем пользователю в градусах Эйлера.
            let q = Quat::from_xyzw(
                entity.transform.rotation[0],
                entity.transform.rotation[1],
                entity.transform.rotation[2],
                entity.transform.rotation[3],
            );

            let (yaw, pitch, roll) = q.to_euler(EulerRot::YXZ);

            let mut angles = [
                pitch.to_degrees(),
                yaw.to_degrees(),
                roll.to_degrees(),
            ];

            let rotation_changed = ui.horizontal(|ui| {
                let x = ui.add(
                    egui::DragValue::new(&mut angles[0])
                    .speed(0.5)
                    .prefix("X: ")
                    .suffix("°"),
                ).changed();

                let y = ui.add(
                    egui::DragValue::new(&mut angles[1])
                    .speed(0.5)
                    .prefix("Y: ")
                    .suffix("°"),
                ).changed();

                let z = ui.add(
                    egui::DragValue::new(&mut angles[2])
                    .speed(0.5)
                    .prefix("Z: ")
                    .suffix("°"),
                ).changed();

                x || y || z
            }).inner;

            if rotation_changed {
                let q = Quat::from_euler(
                    EulerRot::YXZ,
                    angles[1].to_radians(),
                    angles[0].to_radians(),
                    angles[2].to_radians(),
                );

                entity.transform.rotation = q.to_array();
            }

            draw_prefab_vec3(
                ui,
                "Scale",
                &mut entity.transform.scale,
                0.01,
            );
        });

    ui.separator();

    egui::CollapsingHeader::new("Object Type")
        .default_open(true)
        .show(ui, |ui| {
            match &mut entity.kind {
                PrefabEntityKind::Empty => {
                    ui.label("Empty");
                }

                PrefabEntityKind::Cube { size } => {
                    ui.label("Cube");
                    draw_prefab_vec3(ui, "Size", size, 0.1);
                }

                PrefabEntityKind::Plane { size } => {
                    ui.label("Plane");
                    ui.add(
                        egui::DragValue::new(size)
                        .speed(0.1)
                        .prefix("Size: "),
                    );
                }

                PrefabEntityKind::GltfMesh {
                    asset_id,
                    scene_index,
                } => {
                    ui.label("GLTF Mesh");
                    ui.label(format!("Asset: {asset_id:?}"));

                    ui.add(
                        egui::DragValue::new(scene_index)
                        .speed(1)
                        .prefix("Scene: "),
                    );
                }

                PrefabEntityKind::NestedPrefab { asset_id } => {
                    ui.label("Nested Prefab");
                    ui.label(format!("Asset: {asset_id:?}"));
                }
            }
        });
}

/// Универсальный редактор трёхкомпонентного значения.
fn draw_prefab_vec3(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut [f32; 3],
    speed: f64,
) {
    ui.horizontal(|ui| {
        ui.label(label);

        for (axis, index) in ["X", "Y", "Z"].into_iter().zip(0..3) {
            ui.add(
                egui::DragValue::new(&mut value[index])
                .speed(speed)
                .prefix(format!("{axis}: ")),
            );
        }
    });
}

fn compute_pointer_over_ui(egui_ctx: &egui::Context) -> bool {
    let vp_rect = egui_ctx.data(|d| {
        d.get_temp::<egui::Rect>(egui::Id::new("vp_rect"))
        .unwrap_or(egui::Rect::NOTHING)
    });
    let tb_rect = egui_ctx.data(|d| {
        d.get_temp::<egui::Rect>(egui::Id::new("tb_rect"))
        .unwrap_or(egui::Rect::NOTHING)
    });

    egui_ctx.egui_wants_pointer_input()
    || egui_ctx
    .pointer_hover_pos()
    .map(|pos| !vp_rect.contains(pos) || tb_rect.contains(pos))
    .unwrap_or(true)
}


struct MonuTabViewer<'a> {
    world: &'a mut World,
    frame: &'a mut EditorFrameContext,
    preview_texture_id: Option<egui::TextureId>,
    close_prefab_stage: bool,
    material_preview_texture_id: Option<egui::TextureId>,
}

impl TabViewer for MonuTabViewer<'_> {
        type Tab = EditorTab;

        fn id(&mut self, tab: &mut Self::Tab) -> egui::Id {
            egui::Id::new(tab)
        }

        fn title(&mut self, tab: &mut Self::Tab) -> egui::WidgetText {
            match tab {
                EditorTab::Tools => match self.frame.ui_state.active_mode {
                    EditorMode::Terrain => "Terrain Tools".into(),
                    EditorMode::Blueprint => "Blueprint Tools".into(),
                    EditorMode::Materials => "Material Tools".into(),
                    EditorMode::Animation => "Animation Tools".into(),
                    EditorMode::Vfx => "VFX Tools".into(),
                    EditorMode::Plugins => "Plugins".into(),
                },
                _ => tab.label().into(),
            }
        }

        fn closeable(&mut self, tab: &mut Self::Tab) -> bool {
            !matches!(tab, EditorTab::Viewport)
        }

        fn ui(&mut self, ui: &mut egui::Ui, tab: &mut Self::Tab) {
            let f = &mut *self.frame;

            match tab {
                EditorTab::PrefabOutliner => {
                    if let Some((_, document)) = f.prefab_stage.opened.as_mut() {
                        draw_prefab_outliner(
                            ui,
                            document,
                            &mut f.prefab_stage.selected_local_id,
                        );
                    } else {
                        ui.weak("Prefab не открыт.");
                    }
                }

                EditorTab::PrefabDetails => {
                    let selected_id = f.prefab_stage.selected_local_id;

                    if let Some((_, document)) = f.prefab_stage.opened.as_mut() {
                        draw_prefab_details(ui, document, selected_id);
                    } else {
                        ui.weak("Prefab не открыт.");
                    }
                }

                EditorTab::PrefabStage => {
                    draw_prefab_stage_tab(
                        ui,
                        self.world,
                        &mut f.prefab_stage,
                        self.preview_texture_id,
                    );
                }
                EditorTab::LevelManager => {
                    level_manager::draw_exclusive(
                        ui,
                        self.world,
                        &mut f.pending_project_cmds,
                    );
                }
                EditorTab::TerrainManager => {
                    terrain_manager::draw_exclusive(ui, self.world);
                }
                EditorTab::MaterialGraph => {
                    material_graph::draw_exclusive(
                        ui,
                        &mut f.material_lib,
                        &mut f.mat_graph_state,
                    );
                }
                EditorTab::Viewport => {
                    let terrain_workspace =
                        f.ui_state.active_mode == EditorMode::Terrain;

                    draw_viewport_overlay(
                        ui,
                        &mut f.selection,
                        self.world,
                        terrain_workspace,
                    );
                }
                EditorTab::CaveEditor => {
                    cave_editor::draw_exclusive(
                        ui,
                        &mut f.interaction,
                        &mut f.cave_tool,
                        &mut f.pending_cave_cmds,
                        &f.settings,
                        f.cam_tf,
                        f.cam_cell,
                    );
                }
                EditorTab::Tools => match f.ui_state.active_mode {
                    EditorMode::Terrain => {
                        terrain::tools::draw_exclusive(
                            ui,
                            self.world,
                            &f.material_lib,
                            &mut f.interaction,
                            &mut f.pending_terrain_cmds,
                            f.cam_cell,
                            &mut f.brush,
                            &mut f.cut_tool,
                        );
                    }
                    other => {
                        ui.heading(other.label());
                        ui.separator();
                        ui.weak("Инструменты этого режима будут добавлены на следующих этапах.");
                    }
                },
                EditorTab::LevelOutliner => {
                    outliner::draw_exclusive(
                        ui,
                        &mut f.selection,
                        &f.outliner_tree,
                        &mut f.pending_cmds,
                        &mut f.pending_terrain_cmds,
                    );
                }
                EditorTab::LevelDetails => {
                    details::draw_reflect_inspector(
                        ui,
                        self.world,
                        &mut f.material_lib,
                        &mut f.selection,
                    );
                }

                EditorTab::MaterialDetails => {

                    let preview_shape = self
                        .world
                        .get_resource::<crate::editor::material_preview::MaterialPreviewState>()
                        .map(|s| s.shape)
                        .unwrap_or_default();

                    let ir_stats = self
                        .world
                        .get_resource::<crate::engine::materials::CompiledMaterialCache>()
                        .and_then(|c| c.compiled.get(&f.material_lib.active_graph_name))
                        .map(|comp| comp.optimization_stats);

                    let new_shape = material_details::draw_exclusive(
                        ui,
                        &mut f.material_lib,
                        &mut f.mat_graph_state,
                        self.material_preview_texture_id,
                        preview_shape,
                        ir_stats,
                    );

                    if new_shape != preview_shape {
                        if let Some(mut preview_state) = self
                            .world
                            .get_resource_mut::<crate::editor::material_preview::MaterialPreviewState>()
                        {
                            preview_state.shape = new_shape;
                        }
                    }
                }

                EditorTab::WorldSettings => {
                    let cam_world_pos = f.settings.space.to_world_pos(f.cam_cell, f.cam_tf.translation);
                    world_settings::draw_exclusive(
                        ui,
                        &mut f.settings,
                        &mut f.env_settings,
                        &mut f.env_runtime,
                        cam_world_pos,
                        &mut f.pending_cmds,
                    );
                }
                EditorTab::ContentBrowser => {
                    render_content_browser(
                        ui,
                        self.world,
                        f,
                        false,
                    );
                }
                EditorTab::MaskEditor => {
                    let active_mat_name = f
                        .selection
                        .primary
                        .and_then(|ent| {
                            self.world
                            .get::<crate::engine::materials::AssignedMaterial>(ent)
                            .map(|a| a.instance_name.clone())
                        })
                        .or_else(|| {
                            let active_id = self.world.get_resource::<crate::engine::terrain::ActiveTerrain>()?.id?;
                            let mut q = self.world.query::<(
                                &crate::engine::terrain::TerrainRoot,
                                &crate::engine::terrain::TerrainSettings,
                            )>();
                            q.iter(self.world)
                            .find(|(root, _)| root.id == active_id)
                            .map(|(_, s)| s.preview_material.clone())
                        })
                        .unwrap_or_else(|| "MI_OpenWorldLandscape".to_string());
                    
                    mask_editor::draw_exclusive(
                        ui,
                        &mut f.interaction,
                        &mut f.paint_brush,
                        &mut f.material_lib,
                        &active_mat_name,
                        &mut f.pending_terrain_cmds,
                    );
                }
                EditorTab::HeightmapPreview => {
                    let active_id = self
                        .world
                        .get_resource::<crate::engine::terrain::ActiveTerrain>()
                        .and_then(|a| a.id);
                    
                    let mut chunks_state: SystemState<Query<(&TerrainChunk, &TerrainHeightmap)>> =
                        SystemState::new(self.world);
                    if let Ok(chunks_q) = chunks_state.get(self.world) {
                        terrain::heightmap_preview::draw(
                            ui,
                            f.cam_cell,
                            active_id,
                            &chunks_q,
                            &mut f.preview_state,
                        );
                    }
                }
                EditorTab::Minimap => {
                    minimap::draw_exclusive(
                        ui,
                        &f.settings,
                        &mut f.pending_cmds,
                        &f.chunk_coords,
                        f.cam_tf,
                        f.cam_cell,
                    );
                }
                EditorTab::BlueprintGraph => {
                    ui.heading("Blueprint Graph");
                    ui.weak("Визуальный редактор логики (в разработке).");
                }
            }
        }

        fn clear_background(&self, tab: &Self::Tab) -> bool {
            !matches!(tab, EditorTab::Viewport)
        }
    }


fn build_outliner_tree(world: &World) -> Vec<OutlinerNode> {
    use std::collections::BTreeMap;

    let mut roots = Vec::new();
    let mut terrains_map: BTreeMap<u64, (String, bool, BTreeMap<(i32, i32), Vec<OutlinerNode>>)> =
        BTreeMap::new();

    for entity_ref in world.iter_entities() {
        if let Some(t_root) = entity_ref.get::<crate::engine::terrain::TerrainRoot>() {
            terrains_map
                .entry(t_root.id.0)
                .or_insert_with(|| (t_root.name.clone(), t_root.visible, BTreeMap::new()));
        }
    }

    for entity_ref in world.iter_entities() {
        if !entity_ref.contains::<LevelObject>() {
            continue;
        }

        let ent = entity_ref.id();
        let name = world
            .get::<Name>(ent)
            .map(|n| n.as_str().to_string())
            .unwrap_or_else(|| format!("Entity {:?}", ent));

        let is_visible = world
            .get::<crate::engine::world::ManuallyHidden>(ent)
            .is_none();

        if let Some(chunk) = world.get::<TerrainChunk>(ent) {
            let area = crate::engine::terrain::chunk_to_area(chunk.coord);
            let entry = terrains_map
                .entry(chunk.terrain_id.0)
                .or_insert_with(|| (format!("Terrain_{:03}", chunk.terrain_id.0), true, BTreeMap::new()));

            entry
                .2
                .entry((area.x, area.y))
                .or_default()
                .push(OutlinerNode {
                    target: OutlinerTarget::Entity(ent),
                    name,
                    is_visible,
                    children: Vec::new(),
                });
            continue;
        }

        let is_top_level = entity_ref
            .get::<ChildOf>()
            .map(|parent| world.get::<LevelObject>(parent.parent()).is_none())
            .unwrap_or(true);

        if is_top_level {
            roots.push(collect_node_recursive(world, ent));
        }
    }

    for (tid_raw, (t_name, t_visible, areas_map)) in terrains_map.into_iter().rev() {
        let tid = crate::engine::terrain::TerrainId(tid_raw);
        let mut area_nodes = Vec::with_capacity(areas_map.len());
        for ((ax, az), mut chunk_nodes) in areas_map {
            chunk_nodes.sort_by(|a, b| a.name.cmp(&b.name));
            let any_area_visible = chunk_nodes.iter().any(|c| c.is_visible);

            area_nodes.push(OutlinerNode {
                target: OutlinerTarget::TerrainArea(tid, IVec2::new(ax, az)),
                name: format!("Area_[{ax}, {az}]"),
                is_visible: any_area_visible,
                children: chunk_nodes,
            });
        }

        roots.insert(
            0,
            OutlinerNode {
                target: OutlinerTarget::Landscape(tid),
                name: t_name,
                is_visible: t_visible,
                children: area_nodes,
            },
        );
    }

    roots
}


fn collect_node_recursive(world: &World, entity: Entity) -> OutlinerNode {
    let name = world
        .get::<Name>(entity)
        .map(|n| n.as_str().to_string())
        .unwrap_or_else(|| format!("Entity {:?}", entity));

    let is_visible = world
        .get::<crate::engine::world::ManuallyHidden>(entity)
        .is_none();

    let mut children = Vec::new();
    if let Some(ch_list) = world.get::<Children>(entity) {
        for child_ent in ch_list.iter() {
            if world.get::<LevelObject>(child_ent).is_some() {
                children.push(collect_node_recursive(world, child_ent));
            }
        }
    }
    children.sort_by(|a, b| a.name.cmp(&b.name));

    OutlinerNode {
        target: OutlinerTarget::Entity(entity),
        name,
        is_visible,
        children,
    }
}

fn handle_camera_bookmarks_hotkeys(
    world: &World,
    egui_ctx: &egui::Context,
    frame: &mut EditorFrameContext,
) {
    // Не перехватываем цифры, если пользователь печатает текст в поле ввода
    if egui_ctx.egui_wants_keyboard_input() {
        return;
    }

    let Some(keys) = world.get_resource::<ButtonInput<KeyCode>>() else {
        return;
    };

    let ctrl = keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight);

    if !ctrl {
        return;
    }

    let shift = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);

    if !shift && keys.just_pressed(KeyCode::KeyS) {
        frame
            .pending_project_cmds
            .push(crate::engine::project::ProjectCommand::SaveCurrentProject);
    }

    const DIGIT_KEYS: [(KeyCode, usize); 10] = [
        (KeyCode::Digit0, 0),
        (KeyCode::Digit1, 1),
        (KeyCode::Digit2, 2),
        (KeyCode::Digit3, 3),
        (KeyCode::Digit4, 4),
        (KeyCode::Digit5, 5),
        (KeyCode::Digit6, 6),
        (KeyCode::Digit7, 7),
        (KeyCode::Digit8, 8),
        (KeyCode::Digit9, 9),
    ];

    for (key, slot) in DIGIT_KEYS {
        if keys.just_pressed(key) {
            if shift {
                // Ctrl + Shift + 0..9 -> Сохранить закладку
                let world_pos = frame
                    .settings
                    .space
                    .to_world_pos(frame.cam_cell, frame.cam_tf.translation);
                frame.ui_state.bookmarks[slot] = Some(crate::editor::state::CameraBookmark {
                    world_pos,
                    rotation: frame.cam_tf.rotation,
                });
                info!(
                    "Закладка камеры [{slot}] сохранена: {:.1}, {:.1}, {:.1}",
                    world_pos.x, world_pos.y, world_pos.z
                );
            } else if let Some(bm) = frame.ui_state.bookmarks[slot] {
                // Ctrl + 0..9 -> Перелететь в сохранённую закладку
                frame.pending_cmds.push(EditorCommand::SetCameraTransform {
                    world_pos: bm.world_pos,
                    rotation: bm.rotation,
                });
            }
        }
    }
}

fn draw_viewport_overlay(
    ui: &mut egui::Ui,
    selection: &mut crate::engine::selection::EditorSelection,
    world: &mut World,
    terrain_workspace: bool,
) {
    use crate::engine::selection::GizmoMode;

    let vp_rect = ui.max_rect();
    ui.ctx()
        .data_mut(|d| d.insert_temp(egui::Id::new("vp_rect"), vp_rect));

    // 1. Отрисовка прямоугольника выделения областью (Marquee Box Select)
    if let Some((p0, p1)) = selection.box_select {
        let rect = egui::Rect::from_two_pos(
            egui::pos2(p0.x, p0.y),
            egui::pos2(p1.x, p1.y),
        );
        let painter = ui.painter_at(vp_rect);
        painter.rect_filled(
            rect,
            0.0,
            egui::Color32::from_rgba_unmultiplied(65, 165, 245, 45),
        );
        painter.rect_stroke(
            rect,
            0.0,
            egui::Stroke::new(1.5, egui::Color32::from_rgb(80, 185, 255)),
            egui::StrokeKind::Inside,
        );
    }

    // 2. Плавающий тулбар инструментов в правом верхнем углу Viewport
    let toolbar_pos = egui::pos2(vp_rect.right() - 12.0, vp_rect.top() + 10.0);
    let tb_resp = egui::Area::new(egui::Id::new("viewport_gizmo_toolbar"))
        .pivot(egui::Align2::RIGHT_TOP)
        .fixed_pos(toolbar_pos)
        .order(egui::Order::Foreground)
        .show(ui.ctx(), |ui| {
            egui::Frame::new()
                .fill(egui::Color32::from_rgba_unmultiplied(24, 26, 30, 225))
                .stroke(egui::Stroke::new(1.0, crate::editor::theme::MonuPalette::BORDER))
                .corner_radius(egui::CornerRadius::same(6))
                .inner_margin(egui::Margin::symmetric(8, 5))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {

                        if terrain_workspace {
                            use crate::engine::terrain::TerrainDisplayMode;

                            let current_mode = *world.resource::<TerrainDisplayMode>();
                            let modes = [
                                (TerrainDisplayMode::Editor, "Editor"),
                                (TerrainDisplayMode::Preview, "Preview"),
                                (TerrainDisplayMode::Wireframe, "Wireframe"),
                            ];

                            for (mode, label) in modes {
                                if ui.selectable_label(current_mode == mode, label).clicked() {
                                    *world.resource_mut::<TerrainDisplayMode>() = mode;

                                    if let Some(mut preferences) = world.get_resource_mut::<
                                        crate::editor::settings::preferences::EditorPreferencesState
                                        >() {
                                        preferences.preferences.terrain_display_mode = mode;

                                        if let Err(error) = preferences.save() {
                                            preferences.save_error = Some(format!(
                                                "Не удалось сохранить настройки: {error}"
                                            ));
                                        }
                                    }
                                }
                            }

                            ui.separator();
                        }


                        let tools = [
                            (GizmoMode::Select, "↖ Select", "Режим выделения без манипуляторов (Q)"),
                            (GizmoMode::Translate, "✥ Move", "Перемещение по осям (W)"),
                            (GizmoMode::Rotate, "↻ Rotate", "Вращение по осям / колёсиком мыши (E)"),
                            (GizmoMode::Scale, "⤢ Scale", "Масштабирование (R)"),
                        ];

                        for (mode, label, hint) in tools {
                            let active = selection.gizmo_mode == mode;
                            let btn = if active {
                                egui::Button::new(
                                    egui::RichText::new(label)
                                    .small()
                                    .strong()
                                    .color(egui::Color32::WHITE),
                                )
                                .fill(crate::editor::theme::MonuPalette::ACCENT_FILL)
                                .stroke(egui::Stroke::new(1.0, crate::editor::theme::MonuPalette::ACCENT))
                            } else {
                                egui::Button::new(
                                    egui::RichText::new(label)
                                    .small()
                                    .color(crate::editor::theme::MonuPalette::TEXT_MUTED),
                                )
                                .fill(crate::editor::theme::MonuPalette::BG_DARKEST)
                            };

                            if ui.add(btn).on_hover_text(hint).clicked() {
                                selection.gizmo_mode = mode;
                            }
                        }

                        if !selection.entities.is_empty() {
                            ui.separator();
                            ui.label(
                                egui::RichText::new(format!("Выбрано: {}", selection.entities.len()))
                                .small()
                                .strong()
                                .color(crate::editor::theme::MonuPalette::ACCENT),
                            );
                        }
                    });
                });
        });

    ui.ctx().data_mut(|d| {
        d.insert_temp(egui::Id::new("tb_rect"), tb_resp.response.rect)
    });
}

fn draw_content_drawer(
    ui: &mut egui::Ui,
    egui_ctx: &egui::Context,
    frame: &mut EditorFrameContext,
    status_rect: egui::Rect,
    world: &mut World,
) {
    if egui_ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::Space)) {
        if frame.browser_state.pinned {
            frame.browser_state.pinned = false;
            frame.browser_state.drawer_open = false;
        } else {
            frame.browser_state.drawer_open = !frame.browser_state.drawer_open;
        }
    }

    let drawer_frame = egui::Frame::new()
        .fill(MonuPalette::BG_PANEL_SOLID)
        .stroke(egui::Stroke::new(1.0, MonuPalette::BORDER))
        .inner_margin(egui::Margin::same(8));

    if frame.browser_state.pinned {
        // Закреплён в разметке над статус-баром
        egui::Panel::bottom("monu_content_drawer_pinned")
            .resizable(true)
            .default_size(220.0)
            .min_size(140.0)
            .max_size(420.0)
            .frame(drawer_frame)
            .show(ui, |ui| {
                draw_content_browser_with_assets(ui, world, frame);
            });
    } else if frame.browser_state.drawer_open {
        // Всплывает поверх интерфейса над статус-баром
        let screen_rect = egui_ctx.content_rect();
        let drawer_h = 240.0;
        let drawer_rect = egui::Rect::from_min_max(
            egui::pos2(screen_rect.left(), (status_rect.top() - drawer_h).max(40.0)),
            egui::pos2(screen_rect.right(), status_rect.top()),
        );

        let area_resp = egui::Area::new(egui::Id::new("monu_content_drawer_popup"))
            .fixed_pos(drawer_rect.min)
            .order(egui::Order::Foreground)
            .interactable(true)
            .show(egui_ctx, |ui| {
                drawer_frame.show(ui, |ui| {
                    ui.set_min_size(drawer_rect.size());
                    ui.set_max_size(drawer_rect.size());

                    draw_content_browser_with_assets(ui, world, frame);
                });
            });

        let clicked_outside = egui_ctx.input(|i| {
            i.pointer.any_pressed()
            && i.pointer.interact_pos().is_some_and(|p| {
                !area_resp.response.rect.contains(p) && !status_rect.contains(p)
            })
        });
        if clicked_outside {
            frame.browser_state.drawer_open = false;
        }
    }
}

fn render_content_browser(
    ui: &mut egui::Ui,
    world: &mut World,
    frame: &mut EditorFrameContext,
    show_drawer_controls: bool,
) {
    let browser_state = &mut frame.browser_state;
    let interaction = &frame.interaction;
    let settings = &frame.settings;
    let cam_tf = frame.cam_tf;
    let cam_cell = frame.cam_cell;
    let pending_cmds = &mut frame.pending_cmds;
    let pending_terrain_cmds = &mut frame.pending_terrain_cmds;
    let pending_project_cmds = &mut frame.pending_project_cmds;

    let content_dir = world
        .get_resource::<crate::engine::project::ProjectPaths>()
        .filter(|paths| paths.active)
        .map(|paths| paths.content_dir.clone());

    let spawn = content_browser::SpawnContext {
        interaction,
        settings,
        cam_tf,
        cam_cell,
    };

    if world.contains_resource::<crate::engine::assets::AssetRegistry>() {
        world.resource_scope(

            |world, mut registry: Mut<crate::engine::assets::AssetRegistry>| {
                content_browser::draw_exclusive(
                    ui,
                    browser_state,
                    content_browser::BrowserProps {
                        show_drawer_controls,
                        spawn,
                        cmds: pending_cmds,
                        terrain_cmds: pending_terrain_cmds,
                        project_cmds: pending_project_cmds,
                        content_dir: content_dir.as_deref(),
                        registry: Some(&mut *registry),
                        asset_server: world.get_resource::<AssetServer>(),
                        gltf_assets: world.get_resource::<Assets<bevy::gltf::Gltf>>(),
                    },
                );
            },
        );
    } else {
        content_browser::draw_exclusive(
            ui,
            browser_state,
            content_browser::BrowserProps {
                show_drawer_controls,
                spawn,
                cmds: pending_cmds,
                terrain_cmds: pending_terrain_cmds,
                project_cmds: pending_project_cmds,
                content_dir: content_dir.as_deref(),
                registry: None,
                asset_server: world.get_resource::<AssetServer>(),
                gltf_assets: world.get_resource::<Assets<bevy::gltf::Gltf>>(),
            },
        );
    }
}

fn draw_content_browser_with_assets(
    ui: &mut egui::Ui,
    world: &mut World,
    frame: &mut EditorFrameContext,
) {
    render_content_browser(ui, world, frame, true);
}


/// Добавляет новый объект в документ Prefab.
fn add_prefab_entity(
    document: &mut PrefabDocument,
    name: &str,
    kind: PrefabEntityKind,
) {
    let root_id = document.entities
        .iter()
        .find(|entity| entity.parent.is_none())
        .map(|entity| entity.local_id);

    let Some(root_id) = root_id else {
        warn!("У Prefab отсутствует корневой объект");
        return;
    };

    let local_id = document.entities
        .iter()
        .map(|entity| entity.local_id)
        .max()
        .unwrap_or(0)
        .saturating_add(1);

    document.entities.push(PrefabEntity {
        local_id,
        parent: Some(root_id),
        name: name.to_string(),
        transform: PrefabTransform::default(),
        hidden: false,
        kind,
    });
}

/// Удаляет объект Prefab вместе со всеми его потомками.
fn remove_prefab_subtree(
    document: &mut PrefabDocument,
    selected_id: u32,
) {
    use std::collections::HashSet;

    // Корневой объект удалять нельзя.
    if document.entities
        .iter()
        .any(|entity| entity.local_id == selected_id && entity.parent.is_none())
    {
        return;
    }

    let mut removed = HashSet::new();
    removed.insert(selected_id);

    // Собираем всех потомков на любой глубине.
    loop {
        let previous_count = removed.len();

        for entity in &document.entities {
            if entity.parent.is_some_and(|parent| removed.contains(&parent)) {
                removed.insert(entity.local_id);
            }
        }

        if removed.len() == previous_count {
            break;
        }
    }

    document.entities.retain(|entity| {
        !removed.contains(&entity.local_id)
    });
}


/// Проверяет, можно ли сделать target родителем source.
fn is_valid_prefab_parent(
    document: &PrefabDocument,
    source_id: u32,
    target_id: u32,
) -> bool {
    if source_id == target_id {
        return false;
    }

    // Корневой объект нельзя перемещать.
    if document.entities.iter().any(|entity| {
        entity.local_id == source_id && entity.parent.is_none()
    }) {
        return false;
    }

    // Нельзя переместить объект внутрь собственного потомка.
    let mut current = Some(target_id);
    let mut visited = std::collections::HashSet::new();

    while let Some(id) = current {
        if id == source_id || !visited.insert(id) {
            return false;
        }

        current = document.entities
            .iter()
            .find(|entity| entity.local_id == id)
            .and_then(|entity| entity.parent);
    }

    document.entities.iter().any(|entity| {
        entity.local_id == source_id
    }) && document.entities.iter().any(|entity| {
        entity.local_id == target_id
    })
}

/// Вычисляет мировой Transform объекта по цепочке родителей.
fn prefab_world_affine(
    document: &PrefabDocument,
    local_id: u32,
) -> Result<bevy::math::Affine3A, String> {
    let mut chain = Vec::new();
    let mut current = Some(local_id);
    let mut visited = std::collections::HashSet::new();

    while let Some(id) = current {
        if !visited.insert(id) {
            return Err("Обнаружен цикл иерархии".into());
        }

        let entity = document.entities
            .iter()
            .find(|entity| entity.local_id == id)
            .ok_or_else(|| format!("Объект {id} не найден"))?;

        chain.push(entity);
        current = entity.parent;
    }

    let mut world = bevy::math::Affine3A::IDENTITY;

    for entity in chain.iter().rev() {
        let transform = &entity.transform;

        let local = bevy::math::Affine3A::from_scale_rotation_translation(
            Vec3::from_array(transform.scale),
            Quat::from_array(transform.rotation),
            Vec3::from_array(transform.translation),
        );

        world *= local;
    }

    Ok(world)
}

/// Меняет родителя и сохраняет мировое положение объекта.
fn reparent_prefab_entity(
    document: &mut PrefabDocument,
    child_id: u32,
    parent_id: u32,
) -> Result<(), String> {
    if !is_valid_prefab_parent(document, child_id, parent_id) {
        return Err("Недопустимая связь родитель/потомок".into());
    }

    let child_world = prefab_world_affine(document, child_id)?;
    let parent_world = prefab_world_affine(document, parent_id)?;

    let local_affine = parent_world.inverse() * child_world;
    let local_transform = Transform::from_matrix(
        Mat4::from(local_affine),
    );

    // Не допускаем повреждения Transform при нулевом масштабе родителя.
    if !local_transform.translation.is_finite()
        || !local_transform.rotation.is_finite()
        || !local_transform.scale.is_finite()
    {
        return Err(
            "Невозможно сохранить Transform: родитель имеет некорректный масштаб".into()
        );
    }

    let entity = document.entities
        .iter_mut()
        .find(|entity| entity.local_id == child_id)
        .ok_or("Перемещаемый объект не найден")?;

    entity.parent = Some(parent_id);
    entity.transform.translation = local_transform.translation.to_array();
    entity.transform.rotation = local_transform.rotation.to_array();
    entity.transform.scale = local_transform.scale.to_array();

    Ok(())
}

/// Сохраняет Prefab и обновляет его зависимости.
fn save_prefab_stage(
    world: &mut World,
    asset_id: AssetId,
    document: &PrefabDocument,
) -> Result<(), String> {
    world.resource_scope(
        |world, mut registry: Mut<AssetRegistry>| {
            let storage = world
                .get_resource::<AssetStorage>()
                .ok_or("Asset Storage недоступен")?;

            document.save_asset(
                storage,
                &mut registry,
                asset_id,
            )
        },
    )
}

/// Выбирает уже импортированный GLB из Content и добавляет его в Prefab.
fn add_gltf_to_prefab(
    world: &World,
    document: &mut PrefabDocument,
) -> Result<String, String> {
    let paths = world
        .get_resource::<ProjectPaths>()
        .filter(|paths| paths.active)
        .ok_or("Нет активного проекта")?;

    let content_dir = paths.content_dir.clone();

    let Some(path) = rfd::FileDialog::new()
        .add_filter("GLB / GLTF", &["glb", "gltf"])
        .set_directory(&content_dir)
        .pick_file()
        else {
            return Err("Выбор файла отменён".into());
        };

    let relative_path = path
        .strip_prefix(&content_dir)
        .map_err(|_| "Выбранный файл находится за пределами Content")?;

    let registry = world
        .get_resource::<AssetRegistry>()
        .ok_or("Asset Registry недоступен")?;

    let asset_id = registry
        .id_for_path(relative_path)
        .ok_or("GLB не зарегистрирован. Сначала импортируй его в Content")?;

    let record = registry
        .get(asset_id)
        .ok_or("Asset не найден")?;

    if record.metadata.kind != AssetKind::Mesh {
        return Err("Выбранный ресурс не является Mesh".into());
    }

    let name = path
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("GLB")
        .to_string();

    add_prefab_entity(
        document,
        &name,
        PrefabEntityKind::GltfMesh {
            asset_id,
            scene_index: 0,
        },
    );

    Ok(name)
}
