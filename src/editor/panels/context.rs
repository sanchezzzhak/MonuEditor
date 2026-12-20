use crate::editor::state::EditorUiState;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use crate::engine::CellCoord;
use crate::engine::camera::FlyCamera;
use crate::engine::commands::EditorCommand;
use crate::engine::settings::LevelSettings;
use crate::engine::terrain::{TerrainBrush, TerrainChunk, TerrainCommand, TerrainHeightmap};
use crate::engine::world::LevelObject;

/// Ресурсы и шины команд редактора
#[derive(SystemParam)]
pub struct EditorCommands<'w> {
    pub state: ResMut<'w, EditorUiState>,
    pub cmd: MessageWriter<'w, EditorCommand>,
    pub terrain_cmd: MessageWriter<'w, TerrainCommand>,
    pub settings: ResMut<'w, LevelSettings>,
    pub brush: ResMut<'w, TerrainBrush>,
}

/// Изолированные выборки ECS без конфликтов заимствования
#[derive(SystemParam)]
pub struct EditorQueries<'w, 's> {
    pub objects_read: Query<'w, 's, (Entity, &'static Name), With<LevelObject>>,
    pub objects_mut: Query<'w, 's, (&'static Name, &'static mut Transform), With<LevelObject>>,
    pub camera_read: Query<
    'w,
    's,
    (&'static Transform, &'static CellCoord),
    (With<FlyCamera>, Without<LevelObject>),
    >,
    pub camera_settings: Query<'w, 's, &'static mut FlyCamera>,
    pub chunks: Query<'w, 's, (&'static TerrainChunk, &'static TerrainHeightmap)>,
}

