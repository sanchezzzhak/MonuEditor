pub mod dock;
pub mod root;
pub mod workspace_state;
pub mod workspace;
pub mod dock_ui;
pub mod dock_panels;
pub mod world_panels;
pub mod asset_panels;
pub mod terrain_panels;
pub mod entity_panels;
pub mod status_bar;
pub mod theme;
pub mod chrome;
pub mod content_browser;
pub mod content_drawer;
pub mod content_browser_view;
pub mod heightmap_preview;
pub mod minimap;

use bevy::prelude::*;
use bevy_egui::{
    EguiPlugin,
    EguiPrimaryContextPass,
    EguiGlobalSettings,
    PrimaryEguiContext,
};


pub struct EditorUiPlugin;

impl Plugin for EditorUiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<workspace::WorkspaceManager>()
            .init_resource::<heightmap_preview::HeightmapPreviewState>()
            .init_resource::<status_bar::CameraBookmarks>()
            .init_resource::<workspace::GlobalEditorWindows>()
            .add_plugins(EguiPlugin::default())
            .add_systems(PreStartup, disable_auto_egui_context)
            .add_systems(Update, attach_primary_egui_context)
            .add_systems(
                EguiPrimaryContextPass,
                (
                    theme::setup_editor_theme.run_if(run_once),
                    root::draw_editor_ui,
                )
                .chain(),
            );
    }
}

/// Не позволяем Egui самостоятельно выбирать камеру.
fn disable_auto_egui_context(
    mut settings: ResMut<EguiGlobalSettings>,
) {
    settings.auto_create_primary_context = false;
}

/// Привязываем Egui к основной камере редактора.
fn attach_primary_egui_context(
    mut commands: Commands,
    cameras: Query<Entity, Added<crate::editor::camera::FlyCamera>>,
) {
    for entity in &cameras {
        commands.entity(entity).insert(PrimaryEguiContext);
    }
}
