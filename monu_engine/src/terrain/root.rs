use bevy::prelude::*;
use big_space::prelude::{BigGridBundle, Grid};
use serde::{Deserialize, Serialize};

/// Постоянный идентификатор Terrain внутри уровня.
#[derive(
    Component,
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Serialize,
    Deserialize,
)]
pub struct TerrainId(pub u64);

/// Корень отдельного ландшафта и его локальной сетки BigSpace.
#[derive(Component, Debug, Clone)]
pub struct TerrainRoot {
    pub id: TerrainId,
    pub name: String,
}

/// Выбранный в редакторе ландшафт.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct ActiveTerrain {
    pub id: Option<TerrainId>,
}

impl ActiveTerrain {
    pub fn select(&mut self, id: TerrainId) {
        self.id = Some(id);
    }

    pub fn clear(&mut self) {
        self.id = None;
    }

    pub fn is_active(&self, id: TerrainId) -> bool {
        self.id == Some(id)
    }
}

/// Создаёт Terrain как вложенную сетку внутри сетки уровня.
pub fn spawn_terrain_root(
    commands: &mut Commands,
    parent: Entity,
    id: TerrainId,
    name: impl Into<String>,
    cell_size: f32,
    switching_threshold: f32,
) -> Entity {
    let name = name.into();
    let mut terrain_entity = None;

    commands.entity(parent).with_children(|builder| {
        terrain_entity = Some(
            builder
            .spawn((
                Name::new(name.clone()),
                TerrainRoot { id, name },
                BigGridBundle {
                    grid: Grid::new(cell_size, switching_threshold),
                    ..default()
                },
            ))
            .id(),
        );
    });

    terrain_entity.expect("TerrainRoot entity was not spawned")
}
