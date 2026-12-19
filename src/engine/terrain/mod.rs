
pub mod generator;
pub mod heightmap;
pub mod importer;
pub mod root;
pub mod storage;

pub use heightmap::{NeighborHeights, TerrainHeightmap};
pub use root::{spawn_terrain_root, TerrainId, TerrainRoot, TerrainSettings};

use bevy::prelude::*;
use big_space::prelude::CellCoord;
use std::collections::{HashMap, HashSet};

use crate::engine::core::world::LevelObject;
use crate::engine::settings::LevelSettings;

pub const AREA_SIZE_CHUNKS: i32 = 4;

/// Маркер чанка, геометрия которого требует сохранения.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct DirtyChunk;

/// Общий материал Terrain-чанков.
#[derive(Resource)]
pub struct TerrainMaterial(pub Handle<StandardMaterial>);

/// Компонент загруженного чанка ландшафта.
#[derive(Component, Debug, Clone, Copy)]
pub struct TerrainChunk {
    pub terrain_id: TerrainId,
    pub coord: IVec2,
}

/// Runtime-системы Terrain. Не содержит инструментов редактора.
pub struct TerrainRuntimePlugin;

impl Plugin for TerrainRuntimePlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<importer::TerrainImportRequest>()
            .init_resource::<importer::TerrainChunkSpawnQueue>()
            .add_systems(Startup, setup_terrain_material)
            .add_systems(
                Update,
                (
                    importer::start_terrain_imports,
                    importer::poll_terrain_import_tasks,
                    importer::process_terrain_chunk_queue,
                    sync_chunks_with_level_settings,
                    root::apply_terrain_global_y,
                    root::sync_terrain_visibility,
                ).chain(),
            );
    }
}

fn setup_terrain_material(
    mut commands: Commands,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let material = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        perceptual_roughness: 0.9,
        reflectance: 0.1,
        ..default()
    });

    commands.insert_resource(TerrainMaterial(material));
}

/// Создаёт ECS-сущность чанка и прикрепляет её к TerrainRoot.
pub fn spawn_chunk_entity(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    material: Handle<StandardMaterial>,
    root_entity: Entity,
    terrain_id: TerrainId,
    coord: IVec2,
    heightmap: TerrainHeightmap,
) -> Result<Entity, String> {
    heightmap.validate().map_err(|err| {
        format!(
            "Некорректный Terrain {:?}, чанк [{}, {}]: {}",
            terrain_id, coord.x, coord.y, err
        )
    })?;

    let mesh = meshes.add(
        heightmap.build_mesh(&NeighborHeights::default())
    );

    let entity = commands
        .spawn((
            Name::new(format!("Terrain_[{}, {}]", coord.x, coord.y)),
            LevelObject,
            TerrainChunk { terrain_id, coord },
            heightmap,
            Mesh3d(mesh),
            MeshMaterial3d(material),
            Transform::default(),
            Visibility::default(),
            CellCoord::new(coord.x as i64, 0, coord.y as i64),
        ))
        .id();

    commands.entity(root_entity).add_child(entity);

    Ok(entity)
}

#[inline]
pub fn chunk_to_area(coord: IVec2) -> IVec2 {
    IVec2::new(
        coord.x.div_euclid(AREA_SIZE_CHUNKS),
        coord.y.div_euclid(AREA_SIZE_CHUNKS),
    )
}

fn sync_chunks_with_level_settings(
    settings: Res<LevelSettings>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut chunks: Query<(&TerrainChunk, &mut TerrainHeightmap, &Mesh3d)>,
) {
    if !settings.is_changed() {
        return;
    }

    let target_size = settings.space.cell_edge_length;
    let mut resized: HashMap<TerrainId, HashSet<IVec2>> = HashMap::new();

    for (chunk, mut heightmap, _) in &mut chunks {
        if (heightmap.size_meters - target_size).abs() > f32::EPSILON {
            heightmap.size_meters = target_size;

            resized
                .entry(chunk.terrain_id)
                .or_default()
                .insert(chunk.coord);
        }
    }

    for (terrain_id, coords) in resized {
        let snapshot: Vec<_> = chunks
            .iter()
            .filter(|(chunk, _, _)| chunk.terrain_id == terrain_id)
            .map(|(chunk, heightmap, mesh)| {
                (chunk.coord, &*heightmap, mesh.0.clone())
            })
            .collect();

        generator::rebuild_meshes_seamless(
            &coords,
            &snapshot,
            &mut meshes,
        );
    }
}
