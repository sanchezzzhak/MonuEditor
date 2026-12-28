use bevy::prelude::*;
use big_space::prelude::{BigGridBundle, Grid};
use serde::{Deserialize, Serialize};

fn default_terrain_preview_material() -> String {
    "MI_Terrain_Solid".into()
}
#[derive(
    Resource,
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Default,
    Serialize,
    Deserialize,
)]
pub enum TerrainDisplayMode {
    #[default]
    Editor,
    Preview,
    Wireframe,
}

#[derive(
    Component,
    Reflect,
    Serialize,
    Deserialize,
    Debug,
    Clone,
)]
#[reflect(Component)]
pub struct TerrainSettings {
    /// Разрешение сетки новых чанков.
    pub chunk_resolution: usize,

    /// Максимальная высота рельефа.
    pub max_height: f32,

    /// Seed процедурной генерации.
    pub generation_seed: u32,

    /// Амплитуда процедурной генерации.
    pub generation_amplitude: f32,
    /// Индивидуальный вертикальный сдвиг ландшафта.
    #[serde(default)]
    pub global_y: f32,

    /// Материал отображения Terrain в Solid-режиме.
    #[serde(default = "default_terrain_preview_material")]
    pub preview_material: String,

    /// Пользовательский материал поверхности Terrain.
    #[serde(default)]
    pub surface_material: Option<String>,
}

impl Default for TerrainSettings {
    fn default() -> Self {
        Self {
            chunk_resolution: 129,
            max_height: 300.0,
            generation_seed: 1,
            generation_amplitude: 100.0,
            global_y: 0.0,
            preview_material: default_terrain_preview_material(),
            surface_material: None,
        }
    }
}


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

    /// Видимость всего Terrain вместе с его чанками.
    pub visible: bool,

    /// Уже применённый общий вертикальный сдвиг.
    pub global_y_applied: f32,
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
                TerrainRoot {
                    id,
                    name,
                    visible: true,
                    global_y_applied: 0.0,
                },
                TerrainSettings::default(),
                Visibility::Inherited,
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

/// Применяет общий вертикальный сдвиг ко всем Terrain.
/// Разница между предыдущим и новым значением сохраняет
/// относительное расположение отдельных ландшафтов.
pub fn apply_terrain_global_y(
    mut terrains: Query<(&mut TerrainRoot, &TerrainSettings, &mut Transform)>,
) {
    for (mut terrain, terrain_settings, mut transform) in &mut terrains {
        let delta = terrain_settings.global_y - terrain.global_y_applied;

        if delta.abs() > 0.0001 {
            transform.translation.y += delta;
            terrain.global_y_applied = terrain_settings.global_y;
        }
    }
}

/// Скрывает корень Terrain, а вместе с ним и все дочерние чанки.
pub fn sync_terrain_visibility(
    terrains: Query<(&TerrainRoot, &mut Visibility)>,
) {
    for (terrain, mut visibility) in terrains {
        *visibility = if terrain.visible {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
}
