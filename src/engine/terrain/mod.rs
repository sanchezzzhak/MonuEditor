
pub mod generator;
pub mod heightmap;
pub mod importer;
pub mod root;
pub mod storage;
use crate::engine::core::world::{
    LevelObject,
    ManuallyHidden,
    WorldStreamFocus,
};

pub use heightmap::{NeighborHeights, TerrainHeightmap};
pub use root::{spawn_terrain_root, TerrainId, TerrainRoot, TerrainSettings};

use bevy::prelude::*;
use big_space::prelude::CellCoord;
use std::collections::{HashMap, HashSet};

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
                    root::sync_terrain_visibility,
                    update_terrain_distance_culling,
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

fn update_terrain_distance_culling(
    settings: Res<LevelSettings>,
    camera: Query<
    (&Transform, &CellCoord),
    With<WorldStreamFocus>,
    >,
    mut chunks: Query<(
        &TerrainChunk,
        &mut Visibility,
        Has<ManuallyHidden>,
    )>,
) {
    let Ok((camera_transform, camera_cell)) = camera.single() else {
        return;
    };

    let chunk_size = settings.space.cell_edge_length;

    let camera_x =
        camera_cell.x as f32 * chunk_size + camera_transform.translation.x;
    let camera_z =
        camera_cell.z as f32 * chunk_size + camera_transform.translation.z;

    let height_bonus =
        (camera_transform.translation.y.max(0.0) * 1.5)
        .min(chunk_size * 6.0);

    let show_distance =
        settings.space.streaming_radius.max(2) as f32 * chunk_size
        + height_bonus;

    let show_distance_sq = show_distance * show_distance;
    let hide_distance = show_distance + chunk_size * 0.5;
    let hide_distance_sq = hide_distance * hide_distance;

    for (chunk, mut visibility, manually_hidden) in &mut chunks {
        if manually_hidden {
            *visibility = Visibility::Hidden;
            continue;
        }

        let half_chunk = chunk_size * 0.5;

        let chunk_x = chunk.coord.x as f32 * chunk_size;
        let chunk_z = chunk.coord.y as f32 * chunk_size;

        let dx = ((chunk_x - camera_x).abs() - half_chunk).max(0.0);
        let dz = ((chunk_z - camera_z).abs() - half_chunk).max(0.0);

        let distance_sq = dx * dx + dz * dz;

        let currently_visible = *visibility != Visibility::Hidden;

        let should_be_visible = if currently_visible {
            distance_sq <= hide_distance_sq
        } else {
            distance_sq <= show_distance_sq
        };

        *visibility = if should_be_visible {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
}
