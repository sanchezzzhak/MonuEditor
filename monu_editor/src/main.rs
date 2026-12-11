//! Monu Editor — редактор уровней на базе Monu Engine.

use bevy::prelude::*;
use monu_engine::{app::AppConfig, MonuApp};

mod selection;
mod panels;
mod state;
mod theme;
mod workspaces;
mod preview;
mod localization;
mod settings;
use panels::EditorUiPlugin;
mod viewport_interaction;


fn main() {
    let mut app = MonuApp::new(AppConfig::Editor);
    app.add_plugins(EditorPlugin);
    app.run();
}

struct EditorPlugin;

impl Plugin for EditorPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            EditorUiPlugin,
            preview::EditorPreviewPlugin,
            monu_engine::gizmos::EditorGizmosPlugin,
            selection::EditorSelectionPlugin,
            viewport_interaction::ViewportInteractionPlugin,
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
