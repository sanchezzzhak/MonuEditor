
use bevy::prelude::*;

use super::commands::AssetCommand;

/// Импорт ресурсов через системный диалог.
pub struct AssetImportPlugin;

impl Plugin for AssetImportPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, open_asset_import_dialog);
    }
}

fn open_asset_import_dialog(
    keys: Res<ButtonInput<KeyCode>>,
    mut commands: MessageWriter<AssetCommand>,
) {
    let ctrl = keys.pressed(KeyCode::ControlLeft)
        || keys.pressed(KeyCode::ControlRight);

    if !ctrl || !keys.just_pressed(KeyCode::KeyI) {
        return;
    }

    let files = rfd::FileDialog::new()
        .set_title("Import assets")
        .add_filter(
            "All supported assets",
            &[
                "obj", "fbx", "gltf", "glb",
                "png", "jpg", "jpeg", "tga", "ktx2",
                "wav", "ogg", "mp3",
                "mmat", "mmi", "prefab", "anim",
            ],
        )
        .add_filter("3D models", &["obj", "fbx", "gltf", "glb"])
        .add_filter("Textures", &["png", "jpg", "jpeg", "tga", "ktx2"])
        .add_filter("Audio", &["wav", "ogg", "mp3"])
        .pick_files();

    if let Some(files) = files {
        for source_path in files {
            commands.write(AssetCommand::ImportFile {
                source_path,
                kind: None,
            });
        }
    }
}
