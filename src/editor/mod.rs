
pub mod camera;
pub mod commands;
pub mod gizmos;
pub mod history;
pub mod selection;
pub mod viewport;

use bevy::prelude::*;

use camera::EditorCameraPlugin;
use commands::EditorCommand;
use gizmos::EditorGizmosPlugin;
use history::EditorHistoryPlugin;
use selection::EditorSelectionPlugin;
use viewport::cursor::ViewportCursorPlugin;

/// Главный плагин редактора Monu.
/// Подключается только в бинарнике monu_editor.
pub struct MonuEditorPlugin;

impl Plugin for MonuEditorPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<EditorCommand>()
            .add_plugins((
                EditorCameraPlugin,
                EditorGizmosPlugin,
                EditorHistoryPlugin,
                EditorSelectionPlugin,
                ViewportCursorPlugin,
            ));
    }
}
