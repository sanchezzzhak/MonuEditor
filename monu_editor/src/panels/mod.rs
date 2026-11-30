pub mod context;
mod details;
mod minimap;
mod outliner;
mod status_bar;
mod terrain;
mod top_bar;
mod world_settings;

use crate::state::{EditorMode, EditorTab, EditorUiState};
use crate::theme::{setup_editor_theme, EditorDockStyle};
use bevy::diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin};
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts, EguiPlugin, EguiPrimaryContextPass};
use context::{EditorCommands, EditorQueries};
use egui_dock::{DockArea, DockState, TabViewer};
use monu_engine::CellCoord;
use terrain::heightmap_preview::HeightmapPreviewState;

pub struct EditorUiPlugin;

impl Plugin for EditorUiPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((EguiPlugin::default(), FrameTimeDiagnosticsPlugin::default()))
            .init_resource::<EditorUiState>()
            .init_resource::<HeightmapPreviewState>()
            .add_systems(Startup, setup_editor_theme)
            .add_systems(EguiPrimaryContextPass, draw_editor_ui);
    }
}

fn draw_editor_ui(
    mut contexts: EguiContexts,
    mut ed: EditorCommands,
    mut queries: EditorQueries,
    mut preview_state: ResMut<HeightmapPreviewState>,
    dock_style: Option<Res<EditorDockStyle>>,
    diagnostics: Res<DiagnosticsStore>,
) {
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };

    let mut dock_state = std::mem::replace(ed.state.current_dock_mut(), DockState::new(vec![]));
    let (cam_tf, cam_cell) = queries
        .camera_read
        .single()
        .map(|(tf, c)| (*tf, *c))
        .unwrap_or_default();

    egui::Area::new(egui::Id::new("editor_root_area"))
        .fixed_pos(egui::Pos2::ZERO)
        .default_size(ctx.content_rect().size())
        .order(egui::Order::Background)
        .interactable(true)
        .show(ctx, |ui| {
            ui.set_min_size(ctx.content_rect().size());

            let zero_frame = egui::Frame::new()
                .inner_margin(egui::Margin::ZERO)
                .outer_margin(egui::Margin::ZERO);

            egui::Panel::top("top_header_container")
                .frame(zero_frame)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                    if let Ok(mut fly_cam) = queries.camera_settings.single_mut() {
                        top_bar::draw_top_bar(ui, &mut ed, &queries.chunks, &mut fly_cam, cam_tf, cam_cell);
                    }
                });

            egui::Panel::bottom("bottom_status_bar")
                .frame(zero_frame)
                .show(ui, |ui| {
                    status_bar::draw_status_bar(ui, &ed, &diagnostics);
                });

            let has_terrain = !queries.chunks.is_empty();

            let mut viewer = MonuTabViewer {
                state: &mut ed.state,
                cmd: &mut ed.cmd,
                terrain_cmd: &mut ed.terrain_cmd,
                settings: &mut ed.settings,
                brush: &mut ed.brush,
                objects_read: &queries.objects_read,
                objects_mut: &mut queries.objects_mut,
                chunks: &queries.chunks,
                preview_state: &mut preview_state,
                has_terrain,
                cam_tf,
                cam_cell,
            };

            let mut dock_area = DockArea::new(&mut dock_state)
                .show_leaf_collapse_buttons(false)
                .show_leaf_close_all_buttons(false);

            if let Some(style) = &dock_style {
                dock_area = dock_area.style(style.0.clone());
            }

            dock_area.show_inside(ui, &mut viewer);
        });

    *ed.state.current_dock_mut() = dock_state;

    let over_ui = ctx.egui_is_using_pointer();
    ed.state.pointer_over_ui = over_ui;
    ed.brush.pointer_over_ui = over_ui;
}

struct MonuTabViewer<'a, 'w1, 'w2, 's> {
    state: &'a mut EditorUiState,
    cmd: &'a mut MessageWriter<'w1, monu_engine::commands::EditorCommand>,
    terrain_cmd: &'a mut MessageWriter<'w1, monu_engine::terrain::TerrainCommand>,
    settings: &'a mut monu_engine::settings::LevelSettings,
    brush: &'a mut monu_engine::terrain::TerrainBrush,
    objects_read: &'a Query<'w2, 's, (Entity, &'static Name), With<monu_engine::world::LevelObject>>,
    objects_mut: &'a mut Query<
    'w2,
    's,
    (&'static Name, &'static mut Transform),
    With<monu_engine::world::LevelObject>,
    >,
    chunks: &'a Query<
    'w2,
    's,
    (
        &'static monu_engine::terrain::TerrainChunk,
        &'static monu_engine::terrain::TerrainHeightmap,
    ),
    >,
    preview_state: &'a mut HeightmapPreviewState,
    has_terrain: bool,
    cam_tf: Transform,
    cam_cell: CellCoord,
}

impl TabViewer for MonuTabViewer<'_, '_, '_, '_> {
    type Tab = EditorTab;

    fn id(&mut self, tab: &mut Self::Tab) -> egui::Id {
        egui::Id::new(tab)
    }

    fn title(&mut self, tab: &mut Self::Tab) -> egui::WidgetText {
        match tab {
            EditorTab::Tools => match self.state.active_mode {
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
            EditorTab::Viewport => {}
            EditorTab::Tools => match self.state.active_mode {
                EditorMode::Terrain => {
                    terrain::tools::draw(
                        ui,
                        self.terrain_cmd,
                        self.brush,
                        self.cam_cell,
                        self.has_terrain,
                    );
                }
                other => {
                    ui.heading(other.label());
                    ui.separator();
                    ui.weak("Инструменты этого режима будут добавлены на следующих этапах.");
                }
            },
            EditorTab::Outliner => {
                outliner::draw(ui, &mut self.state.selected, self.objects_read);
            }
            EditorTab::Details => {
                details::draw(
                    ui,
                    &mut self.state.selected,
                    self.cmd,
                    self.objects_mut,
                );
            }
            EditorTab::WorldSettings => {
                world_settings::draw(ui, self.settings, self.cmd);
            }
            EditorTab::ContentBrowser => {
                ui.weak("Библиотека текстур и материалов.");
            }
            EditorTab::MaskEditor => {
                ui.weak("Редактор масок биомов (трава, скалы, снег, дороги).");
            }
            EditorTab::HeightmapPreview => {
                terrain::heightmap_preview::draw(
                    ui,
                    self.cam_cell,
                    self.chunks,
                    self.preview_state,
                );
            }
            EditorTab::Minimap => {
                minimap::draw(
                    ui,
                    self.settings,
                    self.cmd,
                    self.chunks,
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
