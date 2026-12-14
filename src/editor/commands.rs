use bevy::math::DVec3;
use bevy::prelude::*;
use std::path::PathBuf;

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
