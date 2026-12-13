use bevy::math::DVec3;
use bevy::prelude::*;

#[derive(Message, Debug, Clone)]
pub enum EditorCommand {
    SetCameraWorldPos(DVec3),
    SetCameraTransform {
        world_pos: DVec3,
        rotation: Quat,
    },
}
