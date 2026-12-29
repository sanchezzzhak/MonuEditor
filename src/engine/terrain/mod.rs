pub mod cut;
pub mod generator;
pub mod heightmap;
pub mod importer;
pub mod paint;
pub mod root;
pub mod sculpt;
pub mod storage;
pub mod erosion;
use bevy::render::render_resource::AsBindGroup;
use bevy::shader::ShaderRef;


pub use cut::{TerrainCutAction, TerrainCutShape, TerrainCutTool};
pub use heightmap::{NeighborHeights, TerrainHeightmap};
pub use paint::TerrainPaintBrush;
pub use root::{
    spawn_terrain_root,
    ActiveTerrain,
    TerrainDisplayMode,
    TerrainId,
    TerrainRoot,
    TerrainSettings,
};

pub use erosion::ErosionParams;
use crate::engine::project::ProjectPaths;
use crate::engine::settings::LevelSettings;
use crate::engine::tasks::BackgroundTasks;
use crate::engine::world::{LevelObject, ManuallyHidden};

use big_space::prelude::{BigSpatialBundle, CellCoord};
use bevy::prelude::*;
use bevy::tasks::{block_on, futures_lite::future, AsyncComputeTaskPool, Task};
use importer::{BrushStamp, GrayscaleGrid};
use std::collections::{HashSet, VecDeque, HashMap};
use std::path::PathBuf;
use bevy::ecs::query::QueryData;
pub const AREA_SIZE_CHUNKS: i32 = 4;

/// Маркер чанка, чья геометрия (высоты или дыры) была изменена и требует сохранения на диск
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct DirtyChunk;
/// Маркер чанка, чьи весовые маски слоёв (weightmaps) изменились и требуют загрузки в GPU
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct DirtyWeightmap;

#[derive(QueryData)]
#[query_data(mutable)]
pub struct TerrainChunkItem {
    pub entity: Entity,
    pub chunk: &'static TerrainChunk,
    pub hm: &'static mut TerrainHeightmap,
    pub mesh: &'static Mesh3d,
    pub assigned: Option<&'static crate::engine::materials::AssignedMaterial>,
}


#[derive(Message, Debug, Clone)]
pub enum TerrainManagerCommand {
    Create {
        name: String,
    },
    Select {
        id: TerrainId,
    },
    Rename {
        id: TerrainId,
        name: String,
    },
    Delete {
        id: TerrainId,
    },
    SetVisibility {
        id: TerrainId,
        visible: bool,
    },
    UpdateSettings {
        id: TerrainId,
        settings: TerrainSettings,
    },
}

const TERRAIN_EDITOR_SHADER: &str =
    "shaders/terrain_editor_material.wesl";

#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct TerrainEditorMaterial {
    #[uniform(0)]
    pub grid_params: Vec4,
}

impl Material for TerrainEditorMaterial {
    fn fragment_shader() -> ShaderRef {
        TERRAIN_EDITOR_SHADER.into()
    }
}

#[derive(Resource)]
struct SharedTerrainMaterial(Handle<StandardMaterial>);

#[derive(Resource)]
struct TerrainWireframeMaterial(Handle<StandardMaterial>);

#[derive(Resource, Default)]
struct ChunkSpawnQueue {
    items: VecDeque<(TerrainId, IVec2, TerrainHeightmap)>,
    active_task_id: Option<u64>,
    total_count: usize,
}

#[derive(Component)]
struct PendingImportTask {
    task_id: u64,
    terrain_id: TerrainId,
    task: Task<Result<Vec<(IVec2, TerrainHeightmap)>, String>>,
    replace_all: bool,
}

#[derive(Component)]
pub struct TerrainChunk {
    pub terrain_id: TerrainId,
    pub coord: IVec2,
}

#[derive(Debug, Clone, Copy)]
pub struct TerrainHit {
    pub world_pos: Vec3,
    pub grid_xz: Vec2,
    pub chunk_coord: IVec2,
}
#[derive(bevy::ecs::system::SystemParam)]
pub struct TerrainCursor<'w, 's> {
    pub window_q: Query<'w, 's, &'static Window, With<bevy::window::PrimaryWindow>>,
    pub camera_q: Query<
    'w,
    's,
    (&'static Camera, &'static GlobalTransform),
    With<crate::engine::camera::FlyCamera>,
    >,
    pub settings: Res<'w, LevelSettings>,
}

impl<'w, 's> TerrainCursor<'w, 's> {
    pub fn cursor_ray(&self) -> Option<Ray3d> {
        let window = self.window_q.single().ok()?;
        let cursor_pos = window.cursor_position()?;
        let (camera, cam_gtf) = self.camera_q.single().ok()?;
        camera.viewport_to_world(cam_gtf, cursor_pos).ok()
    }

    pub fn raycast_chunks<'a>(
        &self,
        terrain_id: TerrainId,
        chunks: impl IntoIterator<Item = (&'a TerrainChunk, &'a GlobalTransform, &'a TerrainHeightmap)>,
    ) -> Option<TerrainHit> {
        let ray = self.cursor_ray()?;
        let chunk_size = self.settings.space.cell_edge_length;
        let mut best: Option<(f32, TerrainHit)> = None;

        for (chunk, gtf, hm) in chunks {
            if chunk.terrain_id != terrain_id {
                continue;
            }
            let inv = gtf.to_matrix().inverse();
            let local_origin = inv.transform_point3(ray.origin);
            let local_dir = inv.transform_vector3(*ray.direction).normalize_or_zero();

            let Some(hit_local) = hm.raycast_local(local_origin, local_dir) else {
                continue;
            };

            let world_pos = gtf.transform_point(hit_local);
            let dist_sq = ray.origin.distance_squared(world_pos);
            if best.is_none_or(|(d, _)| dist_sq < d) {
                best = Some((
                    dist_sq,
                    TerrainHit {
                        world_pos,
                        grid_xz: Vec2::new(
                            chunk.coord.x as f32 * chunk_size + hit_local.x,
                            chunk.coord.y as f32 * chunk_size + hit_local.z,
                        ),
                        chunk_coord: chunk.coord,
                    },
                ));
            }
        }

        best.map(|(_, hit)| hit)
    }

    /// Fallback для cut.rs, когда луч проходит сквозь уже вырезанную дыру.
    pub fn raycast_plane_fallback(&self, plane_y: f32) -> Option<Vec2> {
        let ray = self.cursor_ray()?;
        if ray.direction.y.abs() <= 1e-5 {
            return None;
        }
        let t = (plane_y - ray.origin.y) / ray.direction.y;
        (t >= 0.0).then(|| {
            let p = ray.origin + *ray.direction * t;
            Vec2::new(p.x, p.z)
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerrainBrushMode {
    Raise,
    Lower,
    Smooth,
    Flatten,
}

/// Режим отображения результата эрозии.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TerrainErosionMode {
    #[default]
    Off,
    Realtime,
}

/// Отдельное состояние эрозии ландшафта.
///
/// Исходные TerrainHeightmap.heights не изменяются
/// до явного применения результата (Bake).
#[derive(Resource)]
pub struct TerrainErosionState {
    pub mode: TerrainErosionMode,
    pub params: ErosionParams,

    /// Результирующие высоты по чанкам.
    /// Ключ: (TerrainId, координаты чанка).
    pub height_overrides: HashMap<(TerrainId, IVec2), Vec<f32>>,
    pub bake_requested: bool,
}

impl Default for TerrainErosionState {
    fn default() -> Self {
        Self {
            mode: TerrainErosionMode::Off,
            params: ErosionParams::default(),
            height_overrides: HashMap::new(),
            bake_requested: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct BrushStampSettings {
    pub stamps: Vec<BrushStamp>,
    pub active: Option<usize>,
    pub rotation: f32,
    pub use_falloff: bool,
    pub single_click: bool,
    pub follow_stroke_direction: bool,
}

impl Default for BrushStampSettings {
    fn default() -> Self {
        Self {
            stamps: BrushStamp::builtin_presets(),
            active: None,
            rotation: 0.0,
            use_falloff: false,
            single_click: false,
            follow_stroke_direction: false,
        }
    }
}

#[derive(Resource, Debug, Clone)]
pub struct TerrainBrush {
    pub enabled: bool,
    pub mode: TerrainBrushMode,
    pub radius: f32,
    pub strength: f32,
    pub falloff: f32,
    pub target_height: f32,
    pub pointer_over_ui: bool,
    pub last_stroke_pos: Option<Vec2>,
    pub stamp: BrushStampSettings,
}

impl Default for TerrainBrush {
    fn default() -> Self {
        Self {
            enabled: false,
            mode: TerrainBrushMode::Raise,
            radius: 35.0,
            strength: 20.0,
            falloff: 1.0,
            target_height: 0.0,
            pointer_over_ui: false,
            last_stroke_pos: None,
            stamp: BrushStampSettings::default(),
        }
    }
}


impl TerrainBrush {
    #[inline]
    pub fn evaluate_falloff(&self, norm_dist: f32) -> f32 {
        let d = norm_dist.clamp(0.0, 1.0);
        (0.5 * (1.0 + (d * std::f32::consts::PI).cos())).powf(self.falloff)
    }
}

#[derive(Debug, Clone, Default)]
pub struct ErosionStrokeState {
    pub active: bool,
    pub last_pos: Option<Vec2>,
    pub sources: HashMap<IVec2, TerrainHeightmap>,
    pub raw: HashMap<IVec2, TerrainHeightmap>,
    pub masks: HashMap<IVec2, Vec<f32>>,
}

impl ErosionStrokeState {
    pub fn reset(&mut self) {
        self.active = false;
        self.last_pos = None;
        self.sources.clear();
        self.raw.clear();
        self.masks.clear();
    }
}

/// Настройки и состояние отдельной кисти эрозии.
#[derive(Resource, Debug, Clone)]
pub struct ErosionBrush {
    pub radius: f32,
    pub strength: f32,
    pub stroke: ErosionStrokeState,
}

impl Default for ErosionBrush {
    fn default() -> Self {
        Self {
            radius: 35.0,
            strength: 20.0,
            stroke: ErosionStrokeState::default(),
        }
    }
}


#[derive(Message, Debug, Clone)]
pub enum TerrainCommand {
    CreateChunk {
        coord: IVec2,
        resolution: usize,
    },
    CreateChunkGrid {
        min: IVec2,
        max: IVec2,
        resolution: usize,
    },
    GenerateHills {
        seed: u32,
        amplitude: f32,
    },
    ResetFlat,
    StitchAllSeams,
    SaveAllChunks,
    LoadAllChunks,
    ImportHeightmapToChunk {
        coord: IVec2,
        path: PathBuf,
        min_height: f32,
        max_height: f32,
        resolution: usize,
    },
    ImportHeightmapToWorld {
        path: PathBuf,
        min_height: f32,
        max_height: f32,
        resolution: usize,
    },
    ImportBrushStamp {
        name: String,
        path: PathBuf,
    },
    ToggleAreaVisibility(IVec2),
    DeleteArea(IVec2),
    ToggleLandscapeVisibility,
    DeleteLandscape,
    AutoPaintLayers,
    ClearLayerWeights,
    ClearChunksMaterialOverride(Vec<Entity>),
}

pub struct TerrainPlugin;

impl Plugin for TerrainPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(
            MaterialPlugin::<TerrainEditorMaterial>::default()
        );
        app
        .init_resource::<ErosionBrush>()    
        .init_resource::<TerrainBrush>()
        .init_resource::<ActiveTerrain>()
        .init_resource::<TerrainErosionState>()
        .init_resource::<ChunkSpawnQueue>()
        .init_resource::<TerrainCutTool>()
        .init_resource::<TerrainPaintBrush>()
        .init_resource::<generator::TerrainRenderMode>()

        .add_message::<TerrainCommand>()
        .add_systems(Startup, setup_terrain_material)
        .add_message::<TerrainManagerCommand>()
        .add_systems(
            Update,
            (
                generator::tick_and_bake_gpu_chunks,

                handle_terrain_manager_commands,

                sync_terrain_material_assignments
                .after(handle_terrain_manager_commands),

                handle_terrain_commands,

                poll_terrain_import_tasks,
                process_chunk_spawn_queue,
                sculpt::update_terrain_sculpting,
                erosion::update_erosion_brush_gizmo,
                erosion::update_terrain_erosion_brush,

                erosion::clear_erosion_overrides
                .after(sculpt::update_terrain_sculpting),

                erosion::bake_terrain_erosion
                .after(erosion::clear_erosion_overrides),

                cut::update_terrain_cut_tool,
                sync_chunks_with_level_settings,
                update_terrain_distance_culling,
                paint::handle_terrain_paint_commands,
                paint::update_terrain_painting,
                root::apply_terrain_global_y,
                root::sync_terrain_visibility,
            ),
        );
    }
}




fn setup_terrain_material(
    mut commands: Commands,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let solid = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        perceptual_roughness: 0.9,
        reflectance: 0.1,
        ..default()
    });

    let wireframe = materials.add(StandardMaterial {
        base_color: Color::srgba(0.0, 0.0, 0.0, 0.0),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        cull_mode: None,
        ..default()
    });

    commands.insert_resource(SharedTerrainMaterial(solid));
    commands.insert_resource(TerrainWireframeMaterial(wireframe));
}

fn spawn_chunk_entity(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    material: Handle<StandardMaterial>,
    root_entity: Entity,
    terrain_id: TerrainId,
    coord: IVec2,
    hm: TerrainHeightmap,
) -> Entity {
    let mesh = meshes.add(hm.build_mesh(&NeighborHeights::default()));

    let ent = commands
        .spawn((
            Name::new(format!("Terrain_[{}, {}]", coord.x, coord.y)),
            LevelObject,
            TerrainChunk { terrain_id, coord },
            hm,
            Mesh3d(mesh),
            MeshMaterial3d(material),
            BigSpatialBundle {
                cell: CellCoord::new(coord.x as i64, 0, coord.y as i64),
                ..default()
            },
            Visibility::default(),
        ))
        .id();

    commands.entity(root_entity).add_child(ent);
    ent
}

#[inline]
pub fn chunk_to_area(coord: IVec2) -> IVec2 {
    IVec2::new(
        coord.x.div_euclid(AREA_SIZE_CHUNKS),
        coord.y.div_euclid(AREA_SIZE_CHUNKS),
    )
}

fn handle_terrain_commands(
    mut commands: Commands,
    mut reader: MessageReader<TerrainCommand>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut history: ResMut<crate::engine::history::EditorHistory>,
    active_terrain: Res<ActiveTerrain>,
    shared_mat: Option<Res<SharedTerrainMaterial>>,
    settings: Res<LevelSettings>,
    mut brush: ResMut<TerrainBrush>,
    terrain_roots: Query<(Entity, &TerrainRoot, &TerrainSettings)>,
    project_paths: Res<ProjectPaths>,
    mut chunks_q: Query<TerrainChunkItem>,
    hidden_q: Query<(), With<ManuallyHidden>>,
    bg_tasks: Res<BackgroundTasks>,
) {
    let Some(terrain_id) = active_terrain.id else { return };
    let Some((root_entity, terrain_settings)) = terrain_roots
        .iter()
        .find(|(_, root, _)| root.id == terrain_id)
        .map(|(entity, _, s)| (entity, s.clone()))
        else {
            return;
        };
    let Some(shared_mat) = shared_mat else { return };

    for cmd in reader.read() {
        match cmd {
            TerrainCommand::ImportHeightmapToChunk { coord, path, min_height, max_height, .. } => {
                spawn_chunk_import_task(&mut commands, &bg_tasks, &settings, &terrain_settings, terrain_id, *coord, path.clone(), *min_height, *max_height);
            }
            TerrainCommand::ImportHeightmapToWorld { path, min_height, max_height, .. } => {
                spawn_world_import_task(&mut commands, &bg_tasks, &settings, &terrain_settings, terrain_id, path.clone(), *min_height, *max_height);
            }
            TerrainCommand::ImportBrushStamp { name, path } => {
                if let Ok(mask) = GrayscaleGrid::from_image_file(path) {
                    brush.stamp.stamps.push(BrushStamp { name: name.clone(), mask });
                    brush.stamp.active = Some(brush.stamp.stamps.len() - 1);
                }
            }
            TerrainCommand::CreateChunk { coord, .. } => {
                for item in &chunks_q {
                    if item.chunk.terrain_id == terrain_id && item.chunk.coord == *coord {
                        commands.entity(item.entity).despawn();
                    }
                }
                let mut hm = TerrainHeightmap::new_flat(
                    terrain_settings.chunk_resolution.max(2),
                    settings.space.cell_edge_length,
                    terrain_settings.max_height.max(1.0),
                );
                let existing: Vec<_> = chunks_q.iter().filter(|i| i.chunk.terrain_id == terrain_id).map(|i| (i.chunk.coord, i.hm.clone())).collect();
                stitch_from_snapshot(*coord, &mut hm, &existing);

                let ent = spawn_chunk_entity(&mut commands, &mut meshes, shared_mat.0.clone(), root_entity, terrain_id, *coord, hm.clone());
                commands.entity(ent).insert(DirtyChunk);
                history.push(crate::engine::history::UndoAction::Spawned(vec![chunk_snapshot(ent, terrain_id, *coord, &hm, false)]));
            }
            TerrainCommand::CreateChunkGrid { min, max, .. } => {
                let mut spawned = Vec::new();
                let existing: Vec<_> = chunks_q.iter().filter(|i| i.chunk.terrain_id == terrain_id).map(|i| (i.chunk.coord, i.hm.clone())).collect();
                for z in min.y..=max.y {
                    for x in min.x..=max.x {
                        let coord = IVec2::new(x, z);
                        if existing.iter().any(|(c, _)| *c == coord) {
                            continue;
                        }
                        let mut hm = TerrainHeightmap::new_flat(
                            terrain_settings.chunk_resolution.max(2),
                            settings.space.cell_edge_length,
                            terrain_settings.max_height.max(1.0),
                        );
                        stitch_from_snapshot(coord, &mut hm, &existing);
                        let ent = spawn_chunk_entity(&mut commands, &mut meshes, shared_mat.0.clone(), root_entity, terrain_id, coord, hm.clone());
                        commands.entity(ent).insert(DirtyChunk);
                        spawned.push(chunk_snapshot(ent, terrain_id, coord, &hm, false));
                    }
                }
                if !spawned.is_empty() {
                    history.push(crate::engine::history::UndoAction::Spawned(spawned));
                }
            }
            TerrainCommand::GenerateHills { .. } => {
                history.begin_heights(terrain_id, "Generate Hills", chunks_q.iter().filter(|i| i.chunk.terrain_id == terrain_id).map(|i| (i.chunk.coord, &*i.hm)));
                let chunk_size = settings.space.cell_edge_length;
                let mut all_coords = HashSet::new();

                for mut item in &mut chunks_q {
                    if item.chunk.terrain_id == terrain_id {
                        generator::generate_hills(&mut item.hm, item.chunk.coord, chunk_size, terrain_settings.generation_seed, terrain_settings.generation_amplitude);
                        all_coords.insert(item.chunk.coord);
                        commands.entity(item.entity).insert(DirtyChunk);
                    }
                }
                rebuild_terrain_query_meshes(terrain_id, &all_coords, &chunks_q, &mut meshes);
                history.commit_heights(terrain_id, chunks_q.iter().filter(|i| i.chunk.terrain_id == terrain_id).map(|i| (i.chunk.coord, &*i.hm)));
            }
            TerrainCommand::ResetFlat => {
                history.begin_heights(terrain_id, "Reset Terrain Flat", chunks_q.iter().filter(|i| i.chunk.terrain_id == terrain_id).map(|i| (i.chunk.coord, &*i.hm)));
                let mut all_coords = HashSet::new();
                for mut item in &mut chunks_q {
                    if item.chunk.terrain_id == terrain_id {
                        item.hm.heights.fill(0.0);
                        all_coords.insert(item.chunk.coord);
                        commands.entity(item.entity).insert(DirtyChunk);
                    }
                }
                rebuild_terrain_query_meshes(terrain_id, &all_coords, &chunks_q, &mut meshes);
                history.commit_heights(terrain_id, chunks_q.iter().filter(|i| i.chunk.terrain_id == terrain_id).map(|i| (i.chunk.coord, &*i.hm)));
            }
            TerrainCommand::StitchAllSeams => {
                history.begin_heights(terrain_id, "Stitch Seams", chunks_q.iter().filter(|i| i.chunk.terrain_id == terrain_id).map(|i| (i.chunk.coord, &*i.hm)));
                let changed = stitch_all_query_heights(terrain_id, &mut chunks_q);
                rebuild_terrain_query_meshes(terrain_id, &changed, &chunks_q, &mut meshes);
                history.commit_heights(terrain_id, chunks_q.iter().filter(|i| i.chunk.terrain_id == terrain_id).map(|i| (i.chunk.coord, &*i.hm)));
            }
            TerrainCommand::SaveAllChunks => {
                if !project_paths.active { continue; }
                let terrain_dir = storage::terrain_directory(&project_paths.terrain_dir, terrain_id);
                for item in &chunks_q {
                    if item.chunk.terrain_id == terrain_id {
                        let mat_name = item.assigned.map(|a| a.instance_name.as_str());
                        let _ = storage::save_heightmap_binary(&terrain_dir, item.chunk.coord, &item.hm, mat_name);
                    }
                }
            }
            TerrainCommand::LoadAllChunks => {
                if !project_paths.active { continue; }
                let terrain_dir = storage::terrain_directory(&project_paths.terrain_dir, terrain_id);
                let Ok(loaded) = storage::load_all_heightmaps(&terrain_dir, settings.space.cell_edge_length) else { continue };
                for item in &chunks_q {
                    if item.chunk.terrain_id == terrain_id {
                        commands.entity(item.entity).despawn();
                    }
                }
                for (coord, hm, mat_override) in loaded {
                    let ent = spawn_chunk_entity(&mut commands, &mut meshes, shared_mat.0.clone(), root_entity, terrain_id, coord, hm);
                    commands.entity(ent).insert((DirtyChunk, DirtyWeightmap));
                    if let Some(inst_name) = mat_override {
                        commands.entity(ent).insert(crate::engine::materials::AssignedMaterial { instance_name: inst_name });
                    }
                }
            }
            TerrainCommand::ToggleAreaVisibility(area_coord) => {
                let any_vis = chunks_q.iter().any(|i| i.chunk.terrain_id == terrain_id && chunk_to_area(i.chunk.coord) == *area_coord && !hidden_q.contains(i.entity));
                for item in &chunks_q {
                    if item.chunk.terrain_id == terrain_id && chunk_to_area(item.chunk.coord) == *area_coord {
                        if any_vis { commands.entity(item.entity).insert(ManuallyHidden); }
                        else { commands.entity(item.entity).remove::<ManuallyHidden>(); }
                    }
                }
            }
            TerrainCommand::DeleteArea(area_coord) => {
                let mut deleted = Vec::new();
                for item in &chunks_q {
                    if item.chunk.terrain_id == terrain_id && chunk_to_area(item.chunk.coord) == *area_coord {
                        deleted.push(chunk_snapshot(item.entity, item.chunk.terrain_id, item.chunk.coord, &item.hm, hidden_q.contains(item.entity)));
                        commands.entity(item.entity).despawn();
                    }
                }
                if !deleted.is_empty() { history.push(crate::engine::history::UndoAction::Deleted(deleted)); }
            }
            TerrainCommand::ToggleLandscapeVisibility => {
                let any_vis = chunks_q.iter().any(|i| i.chunk.terrain_id == terrain_id && !hidden_q.contains(i.entity));
                for item in &chunks_q {
                    if item.chunk.terrain_id == terrain_id {
                        if any_vis { commands.entity(item.entity).insert(ManuallyHidden); }
                        else { commands.entity(item.entity).remove::<ManuallyHidden>(); }
                    }
                }
            }
            TerrainCommand::DeleteLandscape => {
                let mut deleted = Vec::new();
                for item in &chunks_q {
                    if item.chunk.terrain_id == terrain_id {
                        deleted.push(chunk_snapshot(item.entity, item.chunk.terrain_id, item.chunk.coord, &item.hm, hidden_q.contains(item.entity)));
                        commands.entity(item.entity).despawn();
                    }
                }
                if !deleted.is_empty() { history.push(crate::engine::history::UndoAction::Deleted(deleted)); }
            }
            TerrainCommand::AutoPaintLayers | TerrainCommand::ClearLayerWeights => {}
            TerrainCommand::ClearChunksMaterialOverride(entities) => {
                for &ent in entities {
                    if let Ok(mut ent_cmds) = commands.get_entity(ent) {
                        ent_cmds.remove::<crate::engine::materials::AssignedMaterial>().insert((DirtyChunk, DirtyWeightmap));
                    }
                }
            }
        }
    }
}

fn rebuild_terrain_query_meshes(
    terrain_id: TerrainId,
    coords: &HashSet<IVec2>,
    chunks_q: &Query<TerrainChunkItem>,
    meshes: &mut Assets<Mesh>,
) {
    let snapshot: Vec<_> = chunks_q
        .iter()
        .filter(|i| i.chunk.terrain_id == terrain_id)
        .map(|i| (i.chunk.coord, &*i.hm, i.mesh.0.clone()))
        .collect();
    generator::rebuild_meshes_seamless(coords, &snapshot, meshes);
}

fn stitch_from_snapshot(coord: IVec2, new_hm: &mut TerrainHeightmap, existing: &[(IVec2, TerrainHeightmap)]) {
    let res = new_hm.resolution;
    for (other_coord, other_hm) in existing {
        if other_hm.resolution != res { continue; }
        let diff = *other_coord - coord;
        if diff == IVec2::X { for z in 0..res { new_hm.set(res - 1, z, other_hm.get(0, z)); } }
        if diff == IVec2::NEG_X { for z in 0..res { new_hm.set(0, z, other_hm.get(res - 1, z)); } }
        if diff == IVec2::Y { for x in 0..res { new_hm.set(x, res - 1, other_hm.get(x, 0)); } }
        if diff == IVec2::NEG_Y { for x in 0..res { new_hm.set(x, 0, other_hm.get(x, res - 1)); } }
    }
}

fn stitch_all_query_heights(terrain_id: TerrainId, chunks_q: &mut Query<TerrainChunkItem>) -> HashSet<IVec2> {
    let map: HashMap<IVec2, (usize, Vec<f32>)> = chunks_q
        .iter()
        .filter(|i| i.chunk.terrain_id == terrain_id)
        .map(|i| (i.chunk.coord, (i.hm.resolution, i.hm.heights.clone())))
        .collect();

    let mut changed = HashSet::new();
    for mut item in chunks_q.iter_mut() {
        if item.chunk.terrain_id != terrain_id { continue; }
        let res = item.hm.resolution;
        let c = item.chunk.coord;
        let mut dirty = false;

        if let Some((r, h)) = map.get(&(c + IVec2::X)).filter(|(r, _)| *r == res) {
            for z in 0..res { let v = (item.hm.get(res - 1, z) + h[z * res]) * 0.5; item.hm.set(res - 1, z, v); }
            dirty = true;
        }
        if let Some((r, h)) = map.get(&(c + IVec2::NEG_X)).filter(|(r, _)| *r == res) {
            for z in 0..res { let v = (item.hm.get(0, z) + h[z * res + (res - 1)]) * 0.5; item.hm.set(0, z, v); }
            dirty = true;
        }
        if let Some((r, h)) = map.get(&(c + IVec2::Y)).filter(|(r, _)| *r == res) {
            for x in 0..res { let v = (item.hm.get(x, res - 1) + h[x]) * 0.5; item.hm.set(x, res - 1, v); }
            dirty = true;
        }
        if let Some((r, h)) = map.get(&(c + IVec2::NEG_Y)).filter(|(r, _)| *r == res) {
            for x in 0..res { let v = (item.hm.get(x, 0) + h[(res - 1) * res + x]) * 0.5; item.hm.set(x, 0, v); }
            dirty = true;
        }
        if dirty { changed.insert(c); }
    }
    changed
}

fn spawn_chunk_import_task(
    commands: &mut Commands,
    bg_tasks: &BackgroundTasks,
    settings: &LevelSettings,
    terrain_settings: &TerrainSettings,
    terrain_id: TerrainId,
    coord: IVec2,
    path: PathBuf,
    min_h: f32,
    max_h: f32,
) {
    let res = terrain_settings.chunk_resolution.max(2);
    let terrain_max_h = terrain_settings.max_height.max(min_h.abs()).max(max_h.abs());
    let cell_size = settings.space.cell_edge_length;
    let task_id = bg_tasks.start(format!("Импорт чанка [{}, {}]", coord.x, coord.y));
    let tasks_clone = bg_tasks.clone();

    let task = AsyncComputeTaskPool::get().spawn(async move {
        tasks_clone.update(task_id, 0.25, "Чтение Heightmap...");
        let grid = GrayscaleGrid::from_image_file(&path)?;
        let mut hm = TerrainHeightmap::new_flat(res, cell_size, terrain_max_h);
        let span = max_h - min_h;
        for z in 0..res {
            for x in 0..res {
                let u = x as f32 / (res - 1) as f32;
                let v = z as f32 / (res - 1) as f32;
                hm.set(x, z, min_h + grid.sample_bilinear(u, v) * span);
            }
        }
        Ok(vec![(coord, hm)])
    });

    commands.spawn(PendingImportTask { task_id, terrain_id, task, replace_all: false });
}

fn spawn_world_import_task(
    commands: &mut Commands,
    bg_tasks: &BackgroundTasks,
    settings: &LevelSettings,
    terrain_settings: &TerrainSettings,
    terrain_id: TerrainId,
    path: PathBuf,
    min_h: f32,
    max_h: f32,
) {
    let cell_size = settings.space.cell_edge_length;
    let [gx, gz] = settings.space.world_grid_size;
    let total_chunks = gx * gz;
    let res = if total_chunks > 1024 { 33 } else if total_chunks > 256 { 65 } else { terrain_settings.chunk_resolution.max(2) };
    let terrain_max_h = terrain_settings.max_height.max(min_h.abs()).max(max_h.abs());
    let task_id = bg_tasks.start(format!("Импорт карты мира ({gx}×{gz})"));
    let tasks_clone = bg_tasks.clone();

    let task = AsyncComputeTaskPool::get().spawn(async move {
        let grid = GrayscaleGrid::from_image_file(&path)?;
        let half_x = (gx as i32) / 2;
        let half_z = (gz as i32) / 2;
        let span = max_h - min_h;
        let mut result = Vec::with_capacity(total_chunks as usize);

        for iz in 0..gz {
            for ix in 0..gx {
                let coord = IVec2::new(ix as i32 - half_x, iz as i32 - half_z);
                let mut hm = TerrainHeightmap::new_flat(res, cell_size, terrain_max_h);
                for z in 0..res {
                    for x in 0..res {
                        let u = (ix as f32 + x as f32 / (res - 1) as f32) / gx as f32;
                        let v = (iz as f32 + z as f32 / (res - 1) as f32) / gz as f32;
                        hm.set(x, z, min_h + grid.sample_bilinear(u, v) * span);
                    }
                }
                result.push((coord, hm));
            }
        }
        Ok(result)
    });

    commands.spawn(PendingImportTask { task_id, terrain_id, task, replace_all: true });
}

fn sync_chunks_with_level_settings(
    settings: Res<LevelSettings>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut chunks_q: Query<(&TerrainChunk, &mut TerrainHeightmap, &Mesh3d)>,
) {
    if !settings.is_changed() {
        return;
    }

    let target_size = settings.space.cell_edge_length;
    let mut resized: std::collections::HashMap<TerrainId, HashSet<IVec2>> =
        std::collections::HashMap::new();

    for (chunk, mut hm, _) in &mut chunks_q {
        if (hm.size_meters - target_size).abs() > f32::EPSILON {
            hm.size_meters = target_size;
            resized
                .entry(chunk.terrain_id)
                .or_default()
                .insert(chunk.coord);
        }
    }

    for (terrain_id, coords) in resized {
        let snapshot: Vec<_> = chunks_q
            .iter()
            .filter(|(c, _, _)| c.terrain_id == terrain_id)
            .map(|(c, hm, m)| (c.coord, &*hm, m.0.clone()))
            .collect();

        generator::rebuild_meshes_seamless(&coords, &snapshot, &mut meshes);
    }
}

fn poll_terrain_import_tasks(
    mut commands: Commands,
    chunks_q: Query<(Entity, &TerrainChunk)>,
    mut tasks_q: Query<(Entity, &mut PendingImportTask)>,
    mut spawn_queue: ResMut<ChunkSpawnQueue>,
    bg_tasks: Res<BackgroundTasks>,
) {
    for (task_ent, mut pending) in &mut tasks_q {
        if let Some(result) = block_on(future::poll_once(&mut pending.task)) {
            commands.entity(task_ent).despawn();
            match result {
                Ok(new_chunks) => {
                    if pending.replace_all {
                        if let Some(old_id) = spawn_queue.active_task_id.take() {
                            bg_tasks.finish(old_id);
                        }
                        spawn_queue
                            .items
                            .retain(|(id, _, _)| *id != pending.terrain_id);

                        for (ent, chunk) in &chunks_q {
                            if chunk.terrain_id == pending.terrain_id {
                                commands.entity(ent).despawn();
                            }
                        }
                    } else {
                        for (coord, _) in &new_chunks {
                            for (ent, chunk) in &chunks_q {
                                if chunk.terrain_id == pending.terrain_id && chunk.coord == *coord {
                                    commands.entity(ent).despawn();
                                }
                            }
                        }
                    }

                    let count = new_chunks.len();
                    spawn_queue.items.extend(
                        new_chunks
                            .into_iter()
                            .map(|(coord, hm)| (pending.terrain_id, coord, hm)),
                    );

                    spawn_queue.active_task_id = Some(pending.task_id);
                    spawn_queue.total_count = spawn_queue.items.len();

                    bg_tasks.update(pending.task_id, 0.80, format!("Загрузка в GPU: 0/{count}"));
                }
                Err(err) => {
                    bg_tasks.finish(pending.task_id);
                    error!("Ошибка импорта: {err}");
                }
            }
        }
    }
}

fn process_chunk_spawn_queue(
    mut commands: Commands,
    mut queue: ResMut<ChunkSpawnQueue>,
    mut meshes: ResMut<Assets<Mesh>>,
    shared_mat: Option<Res<SharedTerrainMaterial>>,
    terrain_roots: Query<(Entity, &TerrainRoot)>,
    bg_tasks: Res<BackgroundTasks>,
) {
    if queue.items.is_empty() {
        return;
    }

    let Some(mat) = shared_mat else { return };
    for _ in 0..64 {
        let Some((terrain_id, coord, hm)) = queue.items.pop_front() else {
            break;
        };

        let Some(root_entity) = terrain_roots
            .iter()
            .find(|(_, root)| root.id == terrain_id)
            .map(|(entity, _)| entity)
        else {
            error!("Не найден TerrainRoot для Terrain {:?}", terrain_id);
            continue;
        };

        let ent = spawn_chunk_entity(
            &mut commands,
            &mut meshes,
            mat.0.clone(),
            root_entity,
            terrain_id,
            coord,
            hm,
        );
        commands.entity(ent).insert(DirtyChunk);
    }
    let remaining = queue.items.len();
    if remaining == 0 {
        if let Some(task_id) = queue.active_task_id.take() {
            bg_tasks.finish(task_id);
        }
        queue.total_count = 0;
    } else if let Some(task_id) = queue.active_task_id {
        let total = queue.total_count.max(1);
        let done = total.saturating_sub(remaining);
        let p = 0.80 + 0.20 * (done as f32 / total as f32);
        bg_tasks.update(task_id, p, format!("Загрузка в GPU: {done}/{total}"));
    }
}

fn update_terrain_distance_culling(
    settings: Res<LevelSettings>,
    cam_q: Query<(&Transform, &CellCoord), With<crate::engine::camera::FlyCamera>>,
    mut chunks_q: Query<(&TerrainChunk, &mut Visibility, Has<ManuallyHidden>)>,
) {
    let Ok((cam_tf, cam_cell)) = cam_q.single() else {
        return;
    };
    let chunk_size = settings.space.cell_edge_length;
    let cam_wx = cam_cell.x as f32 * chunk_size + cam_tf.translation.x;
    let cam_wz = cam_cell.z as f32 * chunk_size + cam_tf.translation.z;
    let height_bonus = (cam_tf.translation.y.max(0.0) * 1.5).min(chunk_size * 6.0);

    let base_dist = (settings.space.streaming_radius.max(2) as f32 * chunk_size) + height_bonus;

    let show_dist_sq = base_dist * base_dist;
    let hide_dist = base_dist + chunk_size * 0.5;
    let hide_dist_sq = hide_dist * hide_dist;
    for (chunk, mut vis, is_manually_hidden) in &mut chunks_q {
        if is_manually_hidden {
            if *vis != Visibility::Hidden {
                *vis = Visibility::Hidden;
            }
            continue;
        }
        let half_chunk = chunk_size * 0.5;
        let chunk_wx = chunk.coord.x as f32 * chunk_size;
        let chunk_wz = chunk.coord.y as f32 * chunk_size;
        /*
        let dx = chunk_wx - cam_wx;
        let dz = chunk_wz - cam_wz;
        let dist_sq = dx * dx + dz * dz;*/

        let dx = ((chunk_wx - cam_wx).abs() - half_chunk).max(0.0);
        let dz = ((chunk_wz - cam_wz).abs() - half_chunk).max(0.0);
        let dist_sq = dx * dx + dz * dz;

        let currently_visible = *vis != Visibility::Hidden;
        let should_be_visible = if currently_visible {
            dist_sq <= hide_dist_sq
        } else {
            dist_sq <= show_dist_sq
        };
        let target_vis = if should_be_visible {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *vis != target_vis {
            *vis = target_vis;
        }
    }
}

fn chunk_snapshot(
    entity: Entity,
    terrain_id: TerrainId,
    coord: IVec2,
    hm: &TerrainHeightmap,
    hidden: bool,
) -> crate::engine::history::EntitySnapshot {
    crate::engine::history::EntitySnapshot {
        orig_entity: entity,
        name: format!("Terrain_[{}, {}]", coord.x, coord.y),
        cell: CellCoord::new(coord.x as i64, 0, coord.y as i64),
        transform: Transform::default(),
        hidden,
        kind: crate::engine::history::SavedEntityKind::TerrainChunk {
            terrain_id,
            coord,
            hm: hm.clone(),
        },
        children: Vec::new(),
    }
}

fn handle_terrain_manager_commands(
    mut commands: Commands,
    mut reader: MessageReader<TerrainManagerCommand>,
    mut active: ResMut<ActiveTerrain>,
    settings: Res<LevelSettings>,
    project_paths: Res<crate::engine::project::ProjectPaths>,
    mut stream_state: ResMut<crate::engine::project::WorldStreamState>,
    mut spawn_queue: ResMut<ChunkSpawnQueue>,
    grid_root: Query<Entity, With<crate::engine::app::WorldGridRoot>>,
    mut roots: Query<(Entity, &mut TerrainRoot, &mut Name, &mut TerrainSettings)>,
    chunks: Query<(Entity, &TerrainChunk)>,
) {
    for command in reader.read() {
        match command {
            TerrainManagerCommand::SetVisibility { id, visible } => {
                if let Some((_, mut root, _, _)) =
                    roots.iter_mut().find(|(_, root, _, _)| root.id == *id)
                {
                    root.visible = *visible;
                }
            }
            TerrainManagerCommand::UpdateSettings { id, settings } => {
                if let Some((_, _, _, mut terrain_settings)) =
                    roots.iter_mut().find(|(_, root, _, _)| root.id == *id)
                {
                    *terrain_settings = settings.clone();
                    info!(
                        "Terrain Settings: id={:?}, preview_material='{}'",
                        id,
                        terrain_settings.preview_material
                    );
                }
            }
            TerrainManagerCommand::Create { name } => {
                let Ok(parent) = grid_root.single() else {
                    warn!("WorldGridRoot не найден");
                    continue;
                };

                let next_id = roots
                    .iter_mut()
                    .map(|(_, root, _, _)| root.id.0)
                    .max()
                    .unwrap_or(0)
                    .saturating_add(1);

                let id = TerrainId(next_id);
                let clean_name = if name.trim().is_empty() {
                    format!("Terrain_{:03}", next_id)
                } else {
                    name.trim().to_string()
                };

                spawn_terrain_root(
                    &mut commands,
                    parent,
                    id,
                    clean_name,
                    settings.space.cell_edge_length,
                    settings.space.switching_threshold,
                );

                active.select(id);
                info!("Создан Terrain {:?}", id);
            }

            TerrainManagerCommand::Select { id } => {
                if roots.iter_mut().any(|(_, root, _, _)| root.id == *id) {
                    active.select(*id);
                }
            }

            TerrainManagerCommand::Rename { id, name } => {
                let clean_name = name.trim();

                if clean_name.is_empty() {
                    continue;
                }

                for (_, mut root, mut entity_name, _) in roots.iter_mut() {
                    if root.id == *id {
                        root.name = clean_name.to_string();
                        *entity_name = Name::new(clean_name.to_string());
                        break;
                    }
                }
            }

            TerrainManagerCommand::Delete { id } => {
                let root_entity = roots
                    .iter_mut()
                    .find(|(_, root, _, _)| root.id == *id)
                    .map(|(entity, _, _, _)| entity);

                let Some(root_entity) = root_entity else {
                    continue;
                };

                // Удаляем загруженные чанки этого Terrain.
                for (entity, chunk) in &chunks {
                    if chunk.terrain_id == *id {
                        commands.entity(entity).despawn();
                    }
                }

                // Удаляем ожидающие чанки из очереди GPU.
                spawn_queue
                    .items
                    .retain(|(terrain_id, _, _)| terrain_id != id);

                if spawn_queue.items.is_empty() {
                    spawn_queue.total_count = 0;
                    spawn_queue.active_task_id = None;
                }

                // Удаляем данные из состояния стриминга.
                stream_state.available_chunks.remove(id);
                stream_state
                    .pending_chunks
                    .retain(|(terrain_id, _)| terrain_id != id);

                // Удаляем папку Terrain из проекта.
                if project_paths.active {
                    let terrain_dir = storage::terrain_directory(&project_paths.terrain_dir, *id);

                    if terrain_dir.exists() {
                        if let Err(err) = std::fs::remove_dir_all(&terrain_dir) {
                            error!(
                                "Не удалось удалить папку Terrain {:?}: {}",
                                terrain_dir, err
                            );
                        }
                    }
                }

                // Удаляем сам TerrainRoot.
                commands.entity(root_entity).despawn();

                // Если удалили активный Terrain — выбираем другой.
                if active.id == Some(*id) {
                    active.id = roots
                        .iter_mut()
                        .filter(|(_, root, _, _)| root.id != *id)
                        .map(|(_, root, _, _)| root.id)
                        .min_by_key(|terrain_id| terrain_id.0);
                }

                info!("Удалён Terrain {:?}", id);
            }
        }
    }
}


fn sync_terrain_material_assignments(
    mut commands: Commands,
    display_mode: Option<Res<TerrainDisplayMode>>,
    solid_material: Option<Res<SharedTerrainMaterial>>,
    wireframe_material: Option<Res<TerrainWireframeMaterial>>,
    material_cache: Option<Res<crate::engine::materials::CompiledMaterialCache>>,
    material_lib: Option<Res<crate::engine::materials::MaterialLibrary>>,
    mut graph_materials: ResMut<Assets<crate::engine::materials::GraphMaterial>>,
    mut images: ResMut<Assets<Image>>,
    terrain_roots: Query<(&TerrainRoot, &TerrainSettings)>,
    mut chunks: Query<(
        Entity,
        &TerrainChunk,
        &mut TerrainHeightmap,
        Option<&crate::engine::materials::AssignedMaterial>,
        Option<&mut MeshMaterial3d<crate::engine::materials::GraphMaterial>>,
        Has<DirtyWeightmap>,
        Has<bevy::pbr::wireframe::Wireframe>,
        Has<bevy::pbr::wireframe::Mesh3dWireframe>,
    )>,
) {
    use bevy::pbr::wireframe::{Wireframe, WireframeColor};

    let mode = display_mode
        .as_deref()
        .copied()
        .unwrap_or(TerrainDisplayMode::Preview);

    for (
        entity,
        chunk,
        mut hm,
        assigned,
        graph_mat_opt,
        dirty_weightmap,
        has_wireframe,
        has_wireframe_material,
    ) in &mut chunks
    {
        let Some((_, settings)) = terrain_roots
            .iter()
            .find(|(root, _)| root.id == chunk.terrain_id)
            else {
                continue;
            };

        if mode == TerrainDisplayMode::Wireframe {
            let Some(wireframe_material) = wireframe_material.as_ref() else { continue };
            if has_wireframe && has_wireframe_material && graph_mat_opt.is_none() && assigned.is_none() {
                continue;
            }
            commands
                .entity(entity)
                .remove::<MeshMaterial3d<crate::engine::materials::GraphMaterial>>()
                .remove::<MeshMaterial3d<StandardMaterial>>()
                .remove::<crate::engine::materials::AssignedMaterial>()
                .insert((
                    MeshMaterial3d(wireframe_material.0.clone()),
                    Wireframe,
                    WireframeColor { color: Color::srgb(0.15, 0.75, 1.0) },
                ));
            continue;
        }

        let material_name = match mode {
            TerrainDisplayMode::Editor => "MI_Terrain_Solid",
            TerrainDisplayMode::Preview => assigned
                .map(|a| a.instance_name.as_str())
                .unwrap_or(settings.preview_material.as_str()),
            TerrainDisplayMode::Wireframe => unreachable!(),
        };

        let Some(cache) = material_cache.as_ref() else { continue };
        let Some(base_handle) = cache.instance_handles.get(material_name) else {
            if let Some(solid) = solid_material.as_ref() {
                commands
                    .entity(entity)
                    .remove::<MeshMaterial3d<crate::engine::materials::GraphMaterial>>()
                    .remove::<Wireframe>()
                    .remove::<WireframeColor>()
                    .insert(MeshMaterial3d(solid.0.clone()));
            }
            continue;
        };
        let Some(base_mat) = graph_materials.get(base_handle).cloned() else { continue };

        let layer_count = material_lib
            .as_ref()
            .and_then(|lib| lib.instances.get(material_name))
            .and_then(|inst| material_lib.as_ref()?.graphs.get(&inst.parent_graph))
            .map(|g| g.layer_stack.layers.len().clamp(1, 32))
            .unwrap_or(1);

        hm.ensure_weight_layers(layer_count);

        let needs_new_mat = graph_mat_opt.is_none()
            || has_wireframe
            || assigned.is_some_and(|a| a.instance_name != material_name);

        if !needs_new_mat && !dirty_weightmap {
            continue;
        }

        let weightmap_handle = build_chunk_weightmap_image(&hm, layer_count, &mut images);
        let mut chunk_mat = base_mat;
        chunk_mat.params.layer_count = layer_count as u32;
        chunk_mat.params.active_layers_mask = hm.active_layers_mask();
        chunk_mat.terrain_weightmap_array = weightmap_handle;

        let handle = graph_materials.add(chunk_mat);
        let mut ent_cmds = commands.entity(entity);
        ent_cmds
            .remove::<MeshMaterial3d<StandardMaterial>>()
            .remove::<Wireframe>()
            .remove::<WireframeColor>()
            .remove::<DirtyWeightmap>()
            .insert(MeshMaterial3d(handle));

        if assigned.is_some() && mode == TerrainDisplayMode::Preview {
            ent_cmds.insert(crate::engine::materials::AssignedMaterial {
                instance_name: material_name.to_owned(),
            });
        }
    }
}

fn build_chunk_weightmap_image(
    hm: &TerrainHeightmap,
    layer_count: usize,
    images: &mut Assets<Image>,
) -> Handle<Image> {
    use bevy::asset::RenderAssetUsages;
    use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
    use bevy::render::render_resource::{
        Extent3d, TextureDimension, TextureFormat, TextureUsages,
        TextureViewDescriptor, TextureViewDimension,
    };

    let res = hm.resolution as u32;
    let count = layer_count.clamp(1, 32);
    let slice_bytes = (res * res) as usize;
    let mut data = Vec::with_capacity(slice_bytes * count);

    for layer_idx in 0..count {
        if let Some(layer) = hm.weight_layers.get(layer_idx) {
            if layer.len() == slice_bytes {
                data.extend_from_slice(layer);
                continue;
            }
        }
        data.extend(std::iter::repeat_n(if layer_idx == 0 { 255 } else { 0 }, slice_bytes));
    }

    let mut image = Image::new(
        Extent3d {
            width: res,
            height: res,
            depth_or_array_layers: count as u32,
        },
        TextureDimension::D2,
        data,
        TextureFormat::R8Unorm,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );

    image.texture_descriptor.usage |= TextureUsages::TEXTURE_BINDING;
    image.texture_view_descriptor = Some(TextureViewDescriptor {
        dimension: Some(TextureViewDimension::D2Array),
        ..default()
    });
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::ClampToEdge,
        address_mode_v: ImageAddressMode::ClampToEdge,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        ..default()
    });

    images.add(image)
}

