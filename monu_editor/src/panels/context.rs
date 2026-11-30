use crate::state::EditorUiState;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use monu_engine::CellCoord;
use monu_engine::camera::FlyCamera;
use monu_engine::commands::EditorCommand;
use monu_engine::settings::LevelSettings;
use monu_engine::terrain::{TerrainBrush, TerrainChunk, TerrainCommand, TerrainHeightmap};
use monu_engine::world::LevelObject;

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

