use bevy::math::DVec3;
use bevy::prelude::*;
use std::path::PathBuf;
use crate::engine::assets::AssetKind;

#[derive(Message, Debug, Clone)]
pub enum EditorCommand {
    SetCameraWorldPos(DVec3),
    SetCameraTransform {
        world_pos: DVec3,
        rotation: Quat,
    },
}

/// Команды управления проектом и мирами.
#[derive(Message, Debug, Clone)]
pub enum ProjectCommand {
    CreateProject {
        root: PathBuf,
        name: String,
    },
    OpenProject {
        root: PathBuf,
    },
    CloseProject,
    SaveProject,

    CreateWorld {
        name: String,
    },
    OpenWorld {
        name: String,
    },
    SaveWorld,
}

/// Команды управления ресурсами.
#[derive(Message, Debug, Clone)]
pub enum AssetCommand {
    /// Импортирует внешний файл в Assets.
    /// Если kind не указан, тип определяется по расширению.
    ImportFile {
        source_path: PathBuf,
        kind: Option<AssetKind>,
    },

    /// Повторный импорт ранее импортированного ресурса.
    Reimport {
        id: crate::engine::assets::AssetId,
    },
}
