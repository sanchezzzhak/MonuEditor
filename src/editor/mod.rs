use bevy::prelude::*;

pub mod localization;
pub mod panels;
pub mod preview;
pub mod settings;
pub mod state;
pub mod theme;
pub mod workspaces;
pub mod material_preview;

use panels::EditorUiPlugin;

pub struct EditorPlugin;

impl Plugin for EditorPlugin {
    fn build(&self, app: &mut App) {
        app
            .add_plugins((
                EditorUiPlugin,
                preview::EditorPreviewPlugin,
                material_preview::MaterialPreviewPlugin,
            ))
            .add_systems(Startup, editor_startup_info)
            .add_systems(Update, hotkeys);
    }
}

fn editor_startup_info() {
    info!("Monu Editor запущен.");
}

fn hotkeys(keys: Res<ButtonInput<KeyCode>>, mut exit: MessageWriter<AppExit>) {
    if keys.just_pressed(KeyCode::Escape) {
        exit.write(AppExit::Success);
    }
}
