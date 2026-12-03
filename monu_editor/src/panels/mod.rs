mod details;
mod minimap;
mod outliner;
mod status_bar;
mod terrain;
mod top_bar;
mod rock_modal;
use bevy::diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin};
use bevy::ecs::system::SystemState;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts, EguiPlugin, EguiPrimaryContextPass};
use egui_dock::{DockArea, DockState, TabViewer};
mod world_settings;
use outliner::{OutlinerNode, OutlinerTarget};
use monu_engine::camera::FlyCamera;
use monu_engine::commands::EditorCommand;
use monu_engine::settings::LevelSettings;
use monu_engine::terrain::{TerrainBrush, TerrainChunk, TerrainCommand, TerrainCutTool, TerrainHeightmap};
use monu_engine::world::LevelObject;
use monu_engine::CellCoord;
use monu_engine::selection::EditorSelection;
use terrain::heightmap_preview::HeightmapPreviewState;

use crate::state::{EditorMode, EditorTab, EditorUiState};
use crate::theme::{setup_editor_theme, EditorDockStyle};

pub struct EditorUiPlugin;


impl Plugin for EditorUiPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((EguiPlugin::default(), FrameTimeDiagnosticsPlugin::default()))
            .init_resource::<EditorUiState>()
            .init_resource::<HeightmapPreviewState>()
            .init_resource::<rock_modal::RockGeneratorModalState>()
            .add_systems(Startup, setup_editor_theme)
            .add_systems(EguiPrimaryContextPass, draw_editor_ui);
    }
}

fn draw_editor_ui(world: &mut World) {
    // 1. Получаем egui::Context из главного окна
    let egui_ctx = {
        let mut ctx_state: SystemState<EguiContexts> = SystemState::new(world);
        let Ok(mut contexts) = ctx_state.get_mut(world) else {
            return;
        };
        let Ok(ctx) = contexts.ctx_mut() else {
            return;
        };
        ctx.clone()
    };

    if world.get_resource::<EditorDockStyle>().is_none() {
        egui_extras::install_image_loaders(&egui_ctx);
        crate::theme::apply_monu_theme_to_ctx(&egui_ctx);
        let dock_style = crate::theme::build_dock_style_from_ctx(&egui_ctx);
        world.insert_resource(EditorDockStyle(dock_style));
    }

    // 2. Извлекаем состояние UI и стилевой ресурс на время кадра
    let dock_style = world.get_resource::<EditorDockStyle>().map(|s| s.0.clone());
    let mut ui_state = world.remove_resource::<EditorUiState>().unwrap_or_default();
    let mut preview_state = world
        .remove_resource::<HeightmapPreviewState>()
        .unwrap_or_default();
    let mut dock_state = std::mem::replace(ui_state.current_dock_mut(), DockState::new(vec![]));
    
    let active_tasks = world
        .get_resource::<monu_engine::tasks::BackgroundTasks>()
        .map(|t| t.snapshot())
        .unwrap_or_default();

    // 3. Снимаем актуальные данные камеры и сцены
    let (cam_tf, cam_cell) = world
        .query_filtered::<(&Transform, &CellCoord), With<FlyCamera>>()
        .iter(world)
        .next()
        .map(|(tf, c)| (*tf, *c))
        .unwrap_or_default();

    let outliner_tree = build_outliner_tree(world);

    let chunk_coords: Vec<IVec2> = world
        .query::<&TerrainChunk>()
        .iter(world)
        .map(|c| c.coord)
        .collect();

    let (fps, frame_ms) = world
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
        .unwrap_or((0.0, 0.0));

    // Локальные буферы команд из UI (отправим в World после отрисовки)
    let mut pending_cmds: Vec<EditorCommand> = Vec::new();
    let mut pending_terrain_cmds: Vec<TerrainCommand> = Vec::new();

    let mut pending_cave_cmds: Vec<monu_engine::generators::CaveCommand> = Vec::new();
    let mut cave_tool = world.resource::<monu_engine::generators::CaveSculptTool>().clone();
    
    let mut settings = world.resource::<LevelSettings>().clone();
    let mut brush = world.resource::<TerrainBrush>().clone();
    let mut cut_tool = world.resource::<monu_engine::terrain::TerrainCutTool>().clone();
    let mut selection = world.resource::<EditorSelection>().clone();
    let mut rock_modal = world.resource::<rock_modal::RockGeneratorModalState>().clone();


    // !todo парметры вынести в pub struct CameraBookmarksArgs<a>
    handle_camera_bookmarks_hotkeys(
        world,
        &egui_ctx,
        &mut ui_state,
        &settings,
        cam_tf,
        cam_cell,
        &mut pending_cmds,
    );

    // !todo парметры вынести в pub struct DrawRockModalArgs<a>
    rock_modal::draw_rock_generator_modal(
        &egui_ctx,
        &mut rock_modal,
        &settings,
        cam_tf,
        cam_cell,
        &mut pending_cmds
    );

    // 4. Отрисовка всего интерфейса
    egui::Area::new(egui::Id::new("editor_root_area"))
        .fixed_pos(egui::Pos2::ZERO)
        .default_size(egui_ctx.content_rect().size())
        .order(egui::Order::Background)
        .interactable(true)
        .show(&egui_ctx, |ui| {
            ui.set_min_size(egui_ctx.content_rect().size());
            
            let zero_frame = egui::Frame::new()
                .inner_margin(egui::Margin::ZERO)
                .outer_margin(egui::Margin::ZERO);

            // Верхняя панель
            egui::Panel::top("top_header_container")
                .frame(zero_frame)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                    let mut fly_cam_state: SystemState<Query<&mut FlyCamera>> = SystemState::new(world);
                    if let Ok(mut cam_q) = fly_cam_state.get_mut(world) {
                        if let Ok(mut fly_cam) = cam_q.single_mut() {
                            top_bar::draw_top_bar_exclusive(
                                ui,
                                &mut ui_state,
                                &mut dock_state,
                                &settings,
                                &chunk_coords,
                                &mut pending_cmds,
                                &mut pending_terrain_cmds,
                                &mut fly_cam,
                                cam_tf,
                                cam_cell,
                                &mut rock_modal
                            );
                        }
                    }
                });

            // Нижняя строка состояния
            egui::Panel::bottom("bottom_status_bar")
                .frame(zero_frame)
                .show(ui, |ui| {
                    status_bar::draw_status_bar_exclusive(
                        ui,
                        ui_state.active_mode,
                        &settings,
                        fps,
                        frame_ms,
                        &active_tasks,
                        &mut ui_state.bookmarks,
                        cam_tf,
                        cam_cell,
                        &mut pending_cmds
                    );
                });

            // Рабочая область вкладок
            let mut viewer = MonuTabViewer {
                world,
                ui_state: &mut ui_state,
                settings: &mut settings,
                selection: &mut selection,
                brush: &mut brush,
                cut_tool: &mut cut_tool,
                outliner_tree: &outliner_tree,
                chunk_coords: &chunk_coords,
                preview_state: &mut preview_state,
                pending_cmds: &mut pending_cmds,
                pending_terrain_cmds: &mut pending_terrain_cmds,
                cave_tool: &mut cave_tool,
                pending_cave_cmds: &mut pending_cave_cmds,
                cam_tf,
                cam_cell,
            };

            let mut dock_area = DockArea::new(&mut dock_state)
                .show_leaf_collapse_buttons(false)
                .show_leaf_close_all_buttons(false);

            if let Some(style) = &dock_style {
                dock_area = dock_area.style(style.clone());
            }

            dock_area.show_inside(ui, &mut viewer);
        });

    // 5. Возвращаем обновлённые ресурсы и отправляем накопленные команды в World
    *world.resource_mut::<LevelSettings>() = settings;
    *world.resource_mut::<TerrainBrush>() = brush;

    for cmd in pending_cmds {
        world.write_message(cmd);
    }
    for tcmd in pending_terrain_cmds {
        world.write_message(tcmd);
    }

    *ui_state.current_dock_mut() = dock_state;
    
    let vp_rect = egui_ctx.data(|d| {
        d.get_temp::<egui::Rect>(egui::Id::new("vp_rect"))
        .unwrap_or(egui::Rect::NOTHING)
    });
    let tb_rect = egui_ctx.data(|d| {
        d.get_temp::<egui::Rect>(egui::Id::new("tb_rect"))
        .unwrap_or(egui::Rect::NOTHING)
    });

    let over_ui = egui_ctx.egui_wants_pointer_input()
        || egui_ctx
        .pointer_hover_pos()
        .map(|pos| !vp_rect.contains(pos) || tb_rect.contains(pos))
        .unwrap_or(true);

    ui_state.pointer_over_ui = over_ui;
    selection.pointer_over_ui = over_ui;

    *world.resource_mut::<rock_modal::RockGeneratorModalState>() = rock_modal;
    *world.resource_mut::<EditorSelection>() = selection;
    *world.resource_mut::<monu_engine::terrain::TerrainCutTool>() = cut_tool;
    world.resource_mut::<TerrainBrush>().pointer_over_ui = over_ui;

    for ccmd in pending_cave_cmds {
        world.write_message(ccmd);
    }
    cave_tool.pointer_over_ui = over_ui;
    *world.resource_mut::<monu_engine::generators::CaveSculptTool>() = cave_tool;


    world.insert_resource(ui_state);
    world.insert_resource(preview_state);
}

struct MonuTabViewer<'a> {
    world: &'a mut World,
    ui_state: &'a mut EditorUiState,
    selection: &'a mut EditorSelection,
    settings: &'a mut LevelSettings,
    brush: &'a mut TerrainBrush,
    cut_tool: &'a mut TerrainCutTool,
    outliner_tree: &'a [OutlinerNode],
    chunk_coords: &'a [IVec2],
    preview_state: &'a mut HeightmapPreviewState,
    pending_cmds: &'a mut Vec<EditorCommand>,
    pending_terrain_cmds: &'a mut Vec<TerrainCommand>,
    cave_tool: &'a mut monu_engine::generators::CaveSculptTool,
    pending_cave_cmds: &'a mut Vec<monu_engine::generators::CaveCommand>,
    cam_tf: Transform,
    cam_cell: CellCoord,
}

impl TabViewer for MonuTabViewer<'_> {
    type Tab = EditorTab;

    fn id(&mut self, tab: &mut Self::Tab) -> egui::Id {
        egui::Id::new(tab)
    }

    fn title(&mut self, tab: &mut Self::Tab) -> egui::WidgetText {
        match tab {
            EditorTab::Tools => match self.ui_state.active_mode {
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
        match tab {
            EditorTab::Viewport => {
                draw_viewport_overlay(ui, self.selection);
            }
            EditorTab::Tools => match self.ui_state.active_mode {
                EditorMode::Terrain => {
                    terrain::tools::draw_exclusive(
                        ui,
                        self.pending_terrain_cmds,
                        self.pending_cave_cmds,
                        self.settings,
                        self.cam_tf,
                        self.cam_cell,
                        self.brush,
                        self.cut_tool,
                        self.cave_tool,
                        !self.chunk_coords.is_empty(),
                    );
                }
                other => {
                    ui.heading(other.label());
                    ui.separator();
                    ui.weak("Инструменты этого режима будут добавлены на следующих этапах.");
                }
            },

            EditorTab::Outliner => {
                outliner::draw_exclusive(
                    ui,
                    self.selection,
                    self.outliner_tree,
                    self.pending_cmds,
                    self.pending_terrain_cmds,
                );
            }

            EditorTab::Details => {
                details::draw_reflect_inspector(ui, self.world, self.selection);
            }

            EditorTab::WorldSettings => {
                world_settings::draw_exclusive(ui, self.settings, self.pending_cmds);
            }
            EditorTab::ContentBrowser => {
                ui.weak("Библиотека текстур и материалов.");
            }
            EditorTab::MaskEditor => {
                ui.weak("Редактор масок биомов (трава, скалы, снег, дороги).");
            }
            EditorTab::HeightmapPreview => {
                let mut chunks_state: SystemState<Query<(&TerrainChunk, &TerrainHeightmap)>> =
                    SystemState::new(self.world);
                if let Ok(chunks_q) = chunks_state.get(self.world) {
                    terrain::heightmap_preview::draw(
                        ui,
                        self.cam_cell,
                        &chunks_q,
                        self.preview_state,
                    );
                }
            }
            EditorTab::Minimap => {
                minimap::draw_exclusive(
                    ui,
                    self.settings,
                    self.pending_cmds,
                    self.chunk_coords,
                    self.cam_tf,
                    self.cam_cell,
                );
            }
            EditorTab::BlueprintGraph => {
                ui.heading("Blueprint Graph");
                ui.weak("Визуальный редактор логики (в разработке).");
            }
            EditorTab::MaterialGraph => {
                ui.heading("Material Graph");
                ui.weak("Нодовый редактор материалов PBR/WGSL (в разработке).");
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
    let mut areas_map: BTreeMap<(i32, i32), Vec<OutlinerNode>> = BTreeMap::new();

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
            .get::<monu_engine::world::ManuallyHidden>(ent)
            .is_none();

        // Чанки ландшафта группируем в виртуальные папки Area_[x, z] -> Landscape
        if let Some(chunk) = world.get::<TerrainChunk>(ent) {
            let area = monu_engine::terrain::chunk_to_area(chunk.coord);
            areas_map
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

        // Остальные объекты сцены (кубы, плоскости)
        let is_top_level = entity_ref
            .get::<ChildOf>()
            .map(|parent| world.get::<LevelObject>(parent.parent()).is_none())
            .unwrap_or(true);

        if is_top_level {
            roots.push(collect_node_recursive(world, ent));
        }
    }

    if !areas_map.is_empty() {
        let mut area_nodes = Vec::with_capacity(areas_map.len());
        let mut any_landscape_visible = false;

        for ((ax, az), mut chunk_nodes) in areas_map {
            chunk_nodes.sort_by(|a, b| a.name.cmp(&b.name));
            let any_area_visible = chunk_nodes.iter().any(|c| c.is_visible);
            if any_area_visible {
                any_landscape_visible = true;
            }

            area_nodes.push(OutlinerNode {
                target: OutlinerTarget::TerrainArea(IVec2::new(ax, az)),
                name: format!("Area_[{ax}, {az}]"),
                is_visible: any_area_visible,
                children: chunk_nodes,
            });
        }

        roots.insert(
            0,
            OutlinerNode {
                target: OutlinerTarget::Landscape,
                name: "Landscape".to_string(),
                is_visible: any_landscape_visible,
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
        .get::<monu_engine::world::ManuallyHidden>(entity)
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
    world: &mut World,
    egui_ctx: &egui::Context,
    ui_state: &mut EditorUiState,
    settings: &LevelSettings,
    cam_tf: Transform,
    cam_cell: CellCoord,
    pending_cmds: &mut Vec<EditorCommand>,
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
                let world_pos = settings.space.to_world_pos(cam_cell, cam_tf.translation);
                ui_state.bookmarks[slot] = Some(crate::state::CameraBookmark {
                    world_pos,
                    rotation: cam_tf.rotation,
                });
                info!("Закладка камеры [{slot}] сохранена: {:.1}, {:.1}, {:.1}", world_pos.x, world_pos.y, world_pos.z);
            } else if let Some(bm) = ui_state.bookmarks[slot] {
                // Ctrl + 0..9 -> Перелететь в сохранённую закладку
                pending_cmds.push(EditorCommand::SetCameraTransform {
                    world_pos: bm.world_pos,
                    rotation: bm.rotation,
                });
            }
        }
    }
}

fn draw_viewport_overlay(
    ui: &mut egui::Ui,
    selection: &mut monu_engine::selection::EditorSelection,
) {
    use monu_engine::selection::GizmoMode;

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
                .stroke(egui::Stroke::new(1.0, crate::theme::MonuPalette::BORDER))
                .corner_radius(egui::CornerRadius::same(6))
                .inner_margin(egui::Margin::symmetric(8, 5))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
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
                                .fill(crate::theme::MonuPalette::ACCENT_FILL)
                                .stroke(egui::Stroke::new(1.0, crate::theme::MonuPalette::ACCENT))
                            } else {
                                egui::Button::new(
                                    egui::RichText::new(label)
                                    .small()
                                    .color(crate::theme::MonuPalette::TEXT_MUTED),
                                )
                                .fill(crate::theme::MonuPalette::BG_DARKEST)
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
                                .color(crate::theme::MonuPalette::ACCENT),
                            );
                        }
                    });
                });
        });

    ui.ctx().data_mut(|d| {
        d.insert_temp(egui::Id::new("tb_rect"), tb_resp.response.rect)
    });
}


