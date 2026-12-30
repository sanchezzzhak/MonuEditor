use crate::engine::app::WorldGridRoot;
use crate::engine::generators::{generate_rock_mesh, CaveVolume, RockParams};
use crate::engine::settings::LevelSettings;
use crate::engine::assets::{AssetId, AssetRegistry, AssetStorage};
use crate::engine::materials::{
    MaterialGraphAsset,
    MaterialInstanceAsset,
};
use crate::engine::materials::storage::{
    save_material_graph,
    save_material_instance,
};
use crate::engine::terrain::{
    spawn_terrain_root, storage, ActiveTerrain, TerrainChunk, TerrainHeightmap, TerrainId,
    TerrainRoot, DirtyChunk, TerrainSettings
};
use crate::engine::world::{LevelObject, ManuallyHidden};
use bevy::prelude::*;
use big_space::prelude::CellCoord;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use crate::engine::camera::FlyCamera;
use std::collections::{HashMap, HashSet, VecDeque};
use crate::engine::environment::MonuEnvironmentSettings;
use bevy::ecs::query::QueryData;

#[derive(QueryData)]
pub struct SavedChunkItem {
    pub entity: Entity,
    pub chunk: &'static TerrainChunk,
    pub hm: &'static TerrainHeightmap,
    pub is_dirty: Has<DirtyChunk>,
    pub assigned: Option<&'static crate::engine::materials::AssignedMaterial>,
}


/// Уникальный постоянный идентификатор уровня.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash,
    Serialize, Deserialize,
)]
pub struct LevelId(pub u64);

/// Запись об уровне в манифесте проекта.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectLevelEntry {
    pub id: LevelId,
    pub name: String,

    /// Путь относительно корня проекта.
    pub manifest: PathBuf,
}

/// Главный файл проекта: MyGame.ron.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectDescriptor {
    pub version: u32,
    pub name: String,
    pub base_level_id: LevelId,

    #[serde(default)]
    pub levels: Vec<ProjectLevelEntry>,
}

/// Активный уровень редактора.
#[derive(Resource, Debug, Clone)]
pub struct ActiveLevel {
    pub id: LevelId,
    pub name: String,
    pub manifest_file: PathBuf,
}

impl Default for ActiveLevel {
    fn default() -> Self {
        Self {
            id: LevelId(1),
            name: "MainWorld".into(),
            manifest_file: PathBuf::from("Levels/MainWorld/Level.ron"),
        }
    }
}

/// Маркер на сгенерированной скале для сохранения её параметров в проект
#[derive(Component, Debug, Clone)]
pub struct GeneratedRockTag(pub RockParams);

/// Маркер на примитиве (куб / плоскость) для сохранения в проект
#[derive(Component, Debug, Clone, Serialize, Deserialize)]
pub enum PrimitiveKind {
    Cube { size: Vec3 },
    Plane { size: f32 },
}

#[derive(Component, Debug, Clone, Copy)]
pub struct GltfAssetTag {
    pub asset_id: AssetId,
    pub scene_index: usize,
}

#[derive(Component, Debug, Clone)]
pub struct ObjAssetTag(pub PathBuf);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum SavedEntityKind {
    Cube { size: Vec3 },
    Plane { size: f32 },
    GeneratedRock(RockParams),
    ObjMesh { path: PathBuf },
    Cave {
        bin_file: String,
        dims: [u32; 3],
        voxel_size: f32,
    },
    GltfMesh {
        asset_id: AssetId,
        #[serde(default)]
        scene_index: usize,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedEntity {
    pub name: String,
    pub cell: [i64; 3],
    pub translation: [f32; 3],
    pub rotation: [f32; 4],
    pub scale: [f32; 3],
    pub hidden: bool,
    pub kind: SavedEntityKind,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectManifest {
    pub version: u32,
    pub settings: LevelSettings,
    #[serde(default)]
    pub environment: MonuEnvironmentSettings,
    pub entities: Vec<SavedEntity>,

    #[serde(default)]
    pub terrains: Vec<SavedTerrain>,
}


#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedTerrain {
    pub id: TerrainId,
    pub name: String,

    #[serde(default)]
    pub settings: crate::engine::terrain::TerrainSettings,
    #[serde(default = "default_terrain_visibility")]
    pub visible: bool,
}




fn default_terrain_visibility() -> bool {
    true
}

#[derive(Message, Debug, Clone)]
pub enum ProjectCommand {
    SaveCurrentProject,
    SaveProjectAs(PathBuf),
    LoadProjectFrom(PathBuf),
    SwitchLevel(LevelId),
    CreateLevel(String),
}

/// Состояние потоковой загрузки/выгрузки открытого мира вокруг камеры
#[derive(Resource, Debug, Clone, Default)]
pub struct WorldStreamState {
    pub current_project_file: Option<PathBuf>,
    pub project_dir: Option<PathBuf>,
    pub terrain_dir: Option<PathBuf>,

    /// Доступные чанки каждого Terrain.
    pub available_chunks: HashMap<TerrainId, HashSet<IVec2>>,

    /// Очередь загрузки: ID ландшафта и координаты чанка.
    pub pending_chunks: VecDeque<(TerrainId, IVec2)>,

    /// Незагруженные объекты мира из манифеста.
    pub unloaded_entities: Vec<SavedEntity>,
}


/// Единый источник путей пользовательского проекта.
/// Все ресурсы хранятся внутри папки проекта, не внутри MonuEditor.
#[derive(Resource, Debug, Clone, Default)]
pub struct ProjectPaths {
    pub active: bool,
    pub root_dir: PathBuf,
    pub content_dir: PathBuf,
    pub materials_dir: PathBuf,
    pub material_graphs_dir: PathBuf,
    pub material_instances_dir: PathBuf,
    pub textures_dir: PathBuf,
    pub meshes_dir: PathBuf,
    pub data_dir: PathBuf,
    pub terrain_dir: PathBuf,
    pub caves_dir: PathBuf,
    pub config_dir: PathBuf,
    pub levels_dir: PathBuf,
    pub level_data_root_dir: PathBuf,
    pub level_data_dir: PathBuf,
}

impl ProjectPaths {
    pub fn from_project_file(project_file: &Path) -> Self {
        let root_dir = project_file
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf();

        let content_dir = root_dir.join("Content");
        let materials_dir = content_dir.join("Materials");
        let data_dir = root_dir.join("Data");
        let levels_dir = root_dir.join("Levels");
        let level_data_root_dir = data_dir.join("Levels");
        
        Self {
            active: true,
            root_dir: root_dir.clone(),
            content_dir: content_dir.clone(),
            materials_dir: materials_dir.clone(),
            material_graphs_dir: materials_dir.join("Graphs"),
            material_instances_dir: materials_dir.join("Instances"),
            textures_dir: content_dir.join("Textures"),
            meshes_dir: content_dir.join("Meshes"),
            data_dir: data_dir.clone(),
            terrain_dir: data_dir.join("Terrain"),
            caves_dir: data_dir.join("Caves"),
            config_dir: root_dir.join("Config"),
            levels_dir,
            level_data_root_dir: level_data_root_dir.clone(),
            level_data_dir: level_data_root_dir.join("Level_0000000000000001"),

        }
    }

    /// Пути конкретного уровня.
    pub fn for_level(&self, id: LevelId) -> Self {
        let mut paths = self.clone();

        let level_folder = format!("Level_{:016x}", id.0);

        paths.level_data_dir = paths.level_data_root_dir.join(&level_folder);
        paths.terrain_dir = paths.level_data_dir.join("Terrain");

        paths
    }

    /// Путь к манифесту уровня.
    pub fn level_manifest_path(
        &self,
        entry: &ProjectLevelEntry,
    ) -> PathBuf {
        self.root_dir.join(&entry.manifest)
    }

    // Создаем папки по массиву 
    pub fn create_directories(&self) -> std::io::Result<()> {
        for directory in [
            &self.content_dir,
            &self.material_graphs_dir,
            &self.material_instances_dir,
            &self.textures_dir,
            &self.meshes_dir,
            &self.terrain_dir,
            &self.caves_dir,
            &self.config_dir,
            &self.levels_dir,
            &self.level_data_root_dir,
        ] {
            fs::create_dir_all(directory)?;
        }

        Ok(())
    }
}


pub struct ProjectPersistencePlugin;

impl Plugin for ProjectPersistencePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WorldStreamState>()
            .init_resource::<ProjectPaths>()
            .init_resource::<ActiveLevel>()
            .init_resource::<AssetStorage>()
            .init_resource::<AssetRegistry>()
            .add_message::<ProjectCommand>()
            .add_systems(
                Update,
                (
                    handle_project_commands,
                    sync_asset_registry,
                    update_world_streaming,
                )
                .chain(),
            );
    }
}

/// Перестраивает реестр ресурсов при открытии другого проекта.
fn sync_asset_registry(
    project_paths: Res<ProjectPaths>,
    mut registry: ResMut<AssetRegistry>,
    mut storage: ResMut<AssetStorage>,
    mut last_content_dir: Local<Option<PathBuf>>,
) {
    if !project_paths.active {
        if last_content_dir.is_some() {
            *registry = AssetRegistry::default();
            storage.clear();
            *last_content_dir = None;
        }

        return;
    }

    let content_dir = project_paths.content_dir.clone();

    if last_content_dir.as_ref() == Some(&content_dir) {
        return;
    }

    match registry.rebuild(&content_dir) {
        Ok(()) => {
            storage.set_content_dir(content_dir.clone());

            info!(
                "Asset Registry обновлён: {} ресурсов",
                registry.len()
            );

            *last_content_dir = Some(content_dir);
        }
        Err(err) => {
            storage.clear();
            error!("Не удалось обновить Asset Registry: {err}");
            *last_content_dir = Some(content_dir);
        }
    }
}

pub fn save_cave_binary(path: &Path, vol: &CaveVolume) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Ошибка создания папки пещер: {e}"))?;
    }
    let mut bytes = Vec::with_capacity(16 + vol.density.len() * 4);
    bytes.extend_from_slice(&vol.dims.x.to_le_bytes());
    bytes.extend_from_slice(&vol.dims.y.to_le_bytes());
    bytes.extend_from_slice(&vol.dims.z.to_le_bytes());
    bytes.extend_from_slice(&vol.voxel_size.to_le_bytes());
    for &d in &vol.density {
        bytes.extend_from_slice(&d.to_le_bytes());
    }
    fs::write(path, bytes).map_err(|e| format!("Ошибка записи пещеры: {e}"))
}

pub fn load_cave_binary(path: &Path) -> Result<CaveVolume, String> {
    let bytes = fs::read(path).map_err(|e| format!("Ошибка чтения пещеры: {e}"))?;
    if bytes.len() < 16 {
        return Err("Повреждённый файл пещеры".into());
    }
    let nx = u32::from_le_bytes(bytes[0..4].try_into().unwrap());
    let ny = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
    let nz = u32::from_le_bytes(bytes[8..12].try_into().unwrap());
    let voxel_size = f32::from_le_bytes(bytes[12..16].try_into().unwrap());
    let count = (nx * ny * nz) as usize;
    if bytes.len() < 16 + count * 4 {
        return Err("Неполный буфер вокселей пещеры".into());
    }
    let mut density = Vec::with_capacity(count);
    for i in 0..count {
        let off = 16 + i * 4;
        density.push(f32::from_le_bytes(bytes[off..off + 4].try_into().unwrap()));
    }
    Ok(CaveVolume {
        dims: UVec3::new(nx, ny, nz),
        voxel_size,
        density,
    })
}



/// Главный обработчик команд проекта.
///
/// Здесь нет логики сериализации и работы с файлами.
/// Метод только определяет тип команды и передаёт управление
/// соответствующей функции сохранения или загрузки.
fn handle_project_commands(
    mut commands: Commands,
    mut reader: MessageReader<ProjectCommand>,
    mut settings: ResMut<LevelSettings>,
    mut env_settings: ResMut<MonuEnvironmentSettings>,
    mut stream_state: ResMut<WorldStreamState>,
    mut project_paths: ResMut<ProjectPaths>,
    mut active_terrain: ResMut<ActiveTerrain>,
    mut active_level: ResMut<ActiveLevel>,
    mut material_lib: ResMut<crate::engine::materials::MaterialLibrary>,
    mut asset_registry: ResMut<AssetRegistry>,
    terrain_roots: Query<(Entity, &TerrainRoot, &TerrainSettings)>,
    grid_root: Query<Entity, With<WorldGridRoot>>,
    chunks_q: Query<SavedChunkItem>,
    objects_q: Query<
    (
        Entity,
        Option<&Name>,
        &Transform,
        Option<&CellCoord>,
        Option<&ManuallyHidden>,
        Option<&PrimitiveKind>,
        Option<&GeneratedRockTag>,
        Option<&ObjAssetTag>,
        Option<&CaveVolume>,
        Option<&GltfAssetTag>,
    ),
    (With<LevelObject>, Without<TerrainChunk>),
    >,
) {
    for command in reader.read() {
        match command {
            ProjectCommand::SaveCurrentProject => {
                let Some(path) = stream_state.current_project_file.clone() else {
                    warn!("Невозможно сохранить проект: проект ещё не открыт.");
                    continue;
                };

                if let Err(err) = save_project(
                    &mut commands,
                    &path,
                    &settings,
                    &env_settings,
                    &mut stream_state,
                    &mut project_paths,
                    &mut *active_level,
                    &mut *material_lib,
                    &mut *asset_registry,
                    &terrain_roots,
                    &chunks_q,
                    &objects_q,
                ) {
                    error!("Ошибка сохранения проекта: {err}");
                }
            }

            ProjectCommand::SaveProjectAs(path) => {
                if let Err(err) = save_project(
                    &mut commands,
                    path,
                    &settings,
                    &env_settings,
                    &mut stream_state,
                    &mut project_paths,
                    &mut *active_level,
                    &mut *material_lib,
                    &mut *asset_registry,
                    &terrain_roots,
                    &chunks_q,
                    &objects_q,
                ) {
                    error!("Ошибка сохранения проекта: {err}");
                }
            }

            ProjectCommand::CreateLevel(name) => {
                let Some(project_file) = stream_state.current_project_file.clone() else {
                    warn!("Невозможно создать уровень: проект не открыт.");
                    continue;
                };

                // Сначала сохраняем текущую сцену и её настройки.
                if let Err(err) = save_project(
                    &mut commands,
                    &project_file,
                    &settings,
                    &env_settings,
                    &mut stream_state,
                    &mut project_paths,
                    &mut *active_level,
                    &mut *material_lib,
                    &mut *asset_registry,
                    &terrain_roots,
                    &chunks_q,
                    &objects_q,
                ) {
                    error!("Не удалось сохранить текущий уровень: {err}");
                    continue;
                }

                // Создаём файлы нового уровня и регистрируем его в проекте.
                let new_level_id = match create_level(
                    &project_file,
                    name,
                    &settings,
                ) {
                    Ok(id) => id,
                    Err(err) => {
                        error!("Не удалось создать уровень: {err}");
                        continue;
                    }
                };

                // Переключаемся на созданный пустой уровень.
                if let Err(err) = load_project(
                    &mut commands,
                    &project_file,
                    &mut *settings,
                    &mut *env_settings,
                    &mut stream_state,
                    &mut project_paths,
                    &mut active_terrain,
                    &mut active_level,
                    &terrain_roots,
                    &grid_root,
                    &chunks_q,
                    &objects_q,
                    Some(new_level_id),
                ) {
                    error!("Уровень создан, но переключиться на него не удалось: {err}");
                }
            }
            
            ProjectCommand::SwitchLevel(level_id) => {
                let Some(project_file) = stream_state.current_project_file.clone() else {
                    warn!("Невозможно переключить уровень: проект не открыт.");
                    continue;
                };

                // Сначала сохраняем текущий уровень.
                if let Err(err) = save_project(
                    &mut commands,
                    &project_file,
                    &settings,
                    &env_settings,
                    &mut stream_state,
                    &mut project_paths,
                    &mut *active_level,
                    &mut *material_lib,
                    &mut *asset_registry,
                    &terrain_roots,
                    &chunks_q,
                    &objects_q,
                ) {
                    error!("Не удалось сохранить текущий уровень: {err}");
                    continue;
                }

                // Затем загружаем выбранный уровень.
                if let Err(err) = load_project(
                    &mut commands,
                    &project_file,
                    &mut *settings,
                    &mut *env_settings,
                    &mut stream_state,
                    &mut project_paths,
                    &mut active_terrain,
                    &mut active_level,
                    &terrain_roots,
                    &grid_root,
                    &chunks_q,
                    &objects_q,
                    Some(*level_id),
                ) {
                    error!("Не удалось переключить уровень: {err}");
                }
            }

            ProjectCommand::LoadProjectFrom(path) => {
                if let Err(err) = load_project(
                    &mut commands,
                    path,
                    &mut *settings,
                    &mut *env_settings,
                    &mut stream_state,
                    &mut project_paths,
                    &mut active_terrain,
                    &mut active_level,
                    &terrain_roots,
                    &grid_root,
                    &chunks_q,
                    &objects_q,
                    None,
                ) {
                    error!("Ошибка загрузки проекта: {err}");
                }
            }
        }
    }
}


/// Сохраняет проект и активный уровень.
///
/// Порядок сохранения:
/// 1. Создаёт структуру папок проекта.
/// 2. Сохраняет изменённые чанки Terrain.
/// 3. Собирает объекты сцены.
/// 4. Сохраняет манифест уровня.
/// 5. Сохраняет главный дескриптор проекта.
fn save_project(
    commands: &mut Commands,
    project_file: &Path,
    settings: &LevelSettings,
    env_settings: &MonuEnvironmentSettings,
    stream_state: &mut WorldStreamState,
    project_paths: &mut ProjectPaths,
    active_level: &mut ActiveLevel,
    material_lib: &mut crate::engine::materials::MaterialLibrary,
    asset_registry: &mut AssetRegistry,
    terrain_roots: &Query<(Entity, &TerrainRoot, &TerrainSettings)>,
    chunks_q: &Query<SavedChunkItem>,
    objects_q: &Query<
    (
        Entity,
        Option<&Name>,
        &Transform,
        Option<&CellCoord>,
        Option<&ManuallyHidden>,
        Option<&PrimitiveKind>,
        Option<&GeneratedRockTag>,
        Option<&ObjAssetTag>,
        Option<&CaveVolume>,
        Option<&GltfAssetTag>,
    ),
    (With<LevelObject>, Without<TerrainChunk>),
    >,
) -> Result<(), String> {

    let is_new_project = !project_file.exists()
        || fs::read_to_string(project_file)
        .ok()
        .and_then(|text| ron::from_str::<ProjectDescriptor>(&text).ok())
        .is_none();
    
    // Получаем пути проекта и данные конкретного уровня.
    // Работаем с копией активного уровня.
    // Изменения попадут в ресурс ActiveLevel только после успешного сохранения.
    let project_base_paths = ProjectPaths::from_project_file(project_file);
    let mut level_for_save = active_level.clone();


    // Синхронизируем имя уровня с настройками интерфейса.
    // При необходимости переименовываем папку Levels/<Имя>.
    synchronize_active_level_name(
        &project_base_paths.root_dir,
        &mut level_for_save,
        &settings.level_name,
    )?;

    let paths = project_base_paths.for_level(active_level.id);

    paths
        .create_directories()
        .map_err(|err| format!("Не удалось создать структуру проекта: {err}"))?;

    if is_new_project {
        create_default_terrain_material_files(&paths)?;
    }    


    let data_dir = paths.level_data_dir.clone();
    let terrain_dir = paths.terrain_dir.clone();

    // Сохраняем только изменённые чанки.
    let saved_chunks = save_dirty_chunks(
        commands,
        chunks_q,
        &terrain_dir,
        stream_state,
    );

    // Собираем объекты сцены и сохраняем бинарные данные пещер.
    let saved_entities = collect_saved_entities(objects_q, &data_dir)?;

    // Сохраняем настройки и список Terrain активного уровня.
    let saved_terrains: Vec<SavedTerrain> = terrain_roots
        .iter()
        .map(|(_, terrain, terrain_settings)| SavedTerrain {
            id: terrain.id,
            name: terrain.name.clone(),
            visible: terrain.visible,
            settings: terrain_settings.clone(),
        })
        .collect();

    let manifest = ProjectManifest {
        version: 2,
        settings: settings.clone(),
        environment: env_settings.clone(),
        entities: saved_entities,
        terrains: saved_terrains,
    };

    // Формируем запись уровня для главного дескриптора проекта.
    // Формируем запись уже с обновлённым именем и путём.
    let level_entry = ProjectLevelEntry {
        id: level_for_save.id,
        name: level_for_save.name.clone(),
        manifest: level_for_save.manifest_file.clone(),
    };

    // Сначала записываем отдельный манифест уровня.
    let level_manifest_path =
        project_base_paths.level_manifest_path(&level_entry);

    if let Some(parent) = level_manifest_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| format!("Не удалось создать папку уровня: {err}"))?;
    }

    write_ron_file(&level_manifest_path, &manifest)
        .map_err(|err| format!("Не удалось сохранить манифест уровня: {err}"))?;

    // Обновляем дескриптор проекта, сохраняя записи остальных уровней.
    let descriptor = update_project_descriptor(
        project_file,
        &level_for_save,
    )?;

    write_ron_file(project_file, &descriptor)
        .map_err(|err| {
            format!(
                "Не удалось сохранить дескриптор проекта: {err}"
            )
        })?;

    // Фиксируем новое имя и путь активного уровня в ECS-ресурсе.
    *active_level = level_for_save;

    // Обновляем пути и состояние потоковой загрузки.
    stream_state.project_dir = Some(data_dir);
    stream_state.terrain_dir = Some(terrain_dir);
    stream_state.current_project_file = Some(project_file.to_path_buf());

    // Сохраняем модифицированные пресеты и проектные материалы в Content/Materials
    let graphs_to_reg = material_lib.save_dirty_graphs.clone();
    let instances_to_reg = material_lib.save_dirty_instances.clone();
    crate::engine::materials::storage::save_dirty_library_to_project(
        &paths.material_graphs_dir,
        &paths.material_instances_dir,
        material_lib,
    ).map_err(|err| format!("Ошибка сохранения материалов проекта: {err:#}"))?;

    for name in graphs_to_reg {
        let rel = PathBuf::from(format!("Materials/Graphs/{name}.mmat"));
        let _ = asset_registry.import(
            &paths.content_dir,
            &rel,
            crate::engine::assets::AssetKind::MaterialGraph,
        );
    }
    for name in instances_to_reg {
        let rel = PathBuf::from(format!("Materials/Instances/{name}.mmi"));
        let _ = asset_registry.import(
            &paths.content_dir,
            &rel,
            crate::engine::assets::AssetKind::MaterialInstance,
        );
    }

    *project_paths = paths;

    info!(
        "Проект и уровень сохранены. Изменённых чанков: {}. Файл: {:?}",
        saved_chunks,
        project_file
    );

    Ok(())
}


/// Сохраняет изменённые чанки всех Terrain.
///
/// Чанки без DirtyChunk пропускаются, так как их данные
/// уже находятся на диске. После успешной записи маркер
/// DirtyChunk снимается.
fn save_dirty_chunks(
    commands: &mut Commands,
    chunks_q: &Query<SavedChunkItem>,
    terrain_dir: &Path,
    stream_state: &mut WorldStreamState,
) -> usize {
    let mut saved_chunks = 0usize;

    for item in chunks_q.iter() {
        if !item.is_dirty {
            continue;
        }

        let terrain_data_dir =
            storage::terrain_directory(terrain_dir, item.chunk.terrain_id);

        let chunk_file = terrain_data_dir.join(format!(
            "chunk_{}_{}.bin",
            item.chunk.coord.x,
            item.chunk.coord.y,
        ));

        let mat_name = item.assigned.map(|a| a.instance_name.as_str());

        match storage::save_heightmap_to_path(&chunk_file, item.hm, mat_name) {
            Ok(()) => {
                commands.entity(item.entity).remove::<DirtyChunk>();

                stream_state
                    .available_chunks
                    .entry(item.chunk.terrain_id)
                    .or_default()
                    .insert(item.chunk.coord);

                saved_chunks += 1;
            }

            Err(err) => {
                error!("Ошибка сохранения чанка {:?}: {err}", chunk_file);
            }
        }
    }

    saved_chunks
}

/// Собирает объекты сцены в формат SavedEntity.
///
/// Для пещер дополнительно записывает отдельные бинарные файлы.
/// Остальные объекты хранят свои параметры непосредственно в манифесте.
fn collect_saved_entities(
    objects_q: &Query<
    (
        Entity,
        Option<&Name>,
        &Transform,
        Option<&CellCoord>,
        Option<&ManuallyHidden>,
        Option<&PrimitiveKind>,
        Option<&GeneratedRockTag>,
        Option<&ObjAssetTag>,
        Option<&CaveVolume>,
        Option<&GltfAssetTag>,
    ),
    (With<LevelObject>, Without<TerrainChunk>),
    >,
    data_dir: &Path,
) -> Result<Vec<SavedEntity>, String> {
    let mut saved_entities = Vec::new();
    let mut cave_idx = 0usize;

    for (
        _,
        name_opt,
        transform,
        cell_opt,
        hidden_opt,
        primitive_opt,
        rock_opt,
        obj_opt,
        cave_opt,
        gltf_opt
    ) in objects_q.iter()
        {
            // Определяем тип объекта и собираем его данные.
            let kind = if let Some(primitive) = primitive_opt {
                match primitive {
                    PrimitiveKind::Cube { size } => {
                        SavedEntityKind::Cube { size: *size }
                    }

                    PrimitiveKind::Plane { size } => {
                        SavedEntityKind::Plane { size: *size }
                    }
                }
            } else if let Some(rock) = rock_opt {
                SavedEntityKind::GeneratedRock(rock.0.clone())
            } else if let Some(obj_tag) = obj_opt {
                SavedEntityKind::ObjMesh {
                    path: obj_tag.0.clone(),
                }
            } else if let Some(volume) = cave_opt {
                // Геометрия пещеры хранится отдельно от манифеста.
                let rel_file = format!("Caves/cave_{cave_idx}.bin");
                cave_idx += 1;

                let full_cave_path = data_dir.join(&rel_file);

                save_cave_binary(&full_cave_path, volume)?;

                SavedEntityKind::Cave {
                    bin_file: rel_file,
                    dims: volume.dims.to_array(),
                    voxel_size: volume.voxel_size,
                }
            } else if let Some(gltf_tag) = gltf_opt {
                SavedEntityKind::GltfMesh {
                    asset_id: gltf_tag.asset_id,
                    scene_index: gltf_tag.scene_index,
                }
            } else {
                // Объекты без поддерживаемого типа сохранения пропускаются.
                continue;
            };

            let cell = cell_opt.copied().unwrap_or_default();

            saved_entities.push(SavedEntity {
                name: name_opt
                .map(|name| name.as_str().to_string())
                .unwrap_or_else(|| "Entity".into()),
                cell: [cell.x, cell.y, cell.z],
                translation: transform.translation.to_array(),
                rotation: transform.rotation.to_array(),
                scale: transform.scale.to_array(),
                hidden: hidden_opt.is_some(),
                kind,
            });
        }

    Ok(saved_entities)
}


/// Записывает структуру в RON-файл.
///
/// Используется для главного дескриптора проекта
/// и для манифестов отдельных уровней.
fn write_ron_file<T: Serialize>(
    path: &Path,
    value: &T,
) -> Result<(), String> {
    let text = ron::ser::to_string_pretty(
        value,
        ron::ser::PrettyConfig::default(),
    )
        .map_err(|err| format!("Ошибка сериализации RON: {err}"))?;

    fs::write(path, text)
    .map_err(|err| format!("Ошибка записи {:?}: {err}", path))
}


/// Создаёт новый пустой уровень и добавляет его в дескриптор проекта.
///
/// Новый уровень получает уникальный ID, отдельную папку и манифест.
/// Настройки мира копируются из текущего уровня, но объекты и Terrain
/// в новом уровне отсутствуют.
fn create_level(
    project_file: &Path,
    requested_name: &str,
    current_settings: &LevelSettings,
) -> Result<LevelId, String> {
    let name = requested_name.trim();

    if name.is_empty() {
        return Err("Имя уровня не может быть пустым.".into());
    }

    // Формируем безопасное имя папки.
    let mut folder_name = String::new();
    let mut previous_separator = false;

    for ch in name.chars() {
        if ch.is_alphanumeric() || ch == '-' || ch == '_' {
            folder_name.push(ch);
            previous_separator = false;
        } else if !previous_separator {
            folder_name.push('_');
            previous_separator = true;
        }
    }

    let folder_name = folder_name
        .trim_matches(|ch| ch == '_' || ch == '.')
        .to_string();

    if folder_name.is_empty() {
        return Err("Имя уровня не содержит допустимых символов.".into());
    }

    let project_text = fs::read_to_string(project_file)
        .map_err(|err| format!("Не удалось прочитать проект: {err}"))?;

    let mut descriptor: ProjectDescriptor =
        ron::from_str(&project_text)
        .map_err(|err| format!("Ошибка дескриптора проекта: {err}"))?;

    // Не допускаем совпадения имён уровней без учёта регистра.
    if descriptor.levels.iter().any(|level| {
        level.name.eq_ignore_ascii_case(name)
    }) {
        return Err(format!(
            "Уровень с именем '{}' уже существует.",
            name
        ));
    }

    let project_paths = ProjectPaths::from_project_file(project_file);

    let level_dir = project_paths.levels_dir.join(&folder_name);

    if level_dir.exists() {
        return Err(format!(
            "Папка уровня {:?} уже существует.",
            level_dir
        ));
    }

    // Генерируем ID на основе времени и проверяем его уникальность.
    let mut id_value = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|err| format!("Ошибка системного времени: {err}"))?
        .as_nanos() as u64;

    while descriptor.levels.iter().any(|level| level.id.0 == id_value) {
        id_value = id_value.wrapping_add(1);
    }

    let level_id = LevelId(id_value);

    let manifest_relative = PathBuf::from("Levels")
        .join(&folder_name)
        .join("Level.ron");

    let manifest_path = project_paths
        .root_dir
        .join(&manifest_relative);

    fs::create_dir_all(&level_dir)
        .map_err(|err| format!("Не удалось создать папку уровня: {err}"))?;

    // Копируем настройки текущего мира, но не переносим его содержимое.
    let mut new_settings = current_settings.clone();
    new_settings.level_name = name.to_string();

    let manifest = ProjectManifest {
        version: 2,
        settings: new_settings,
        environment: Default::default(),
        entities: Vec::new(),
        terrains: Vec::new(),
    };

    if let Err(err) = write_ron_file(&manifest_path, &manifest) {
        let _ = fs::remove_dir_all(&level_dir);
        return Err(format!("Не удалось создать манифест уровня: {err}"));
    }

    descriptor.levels.push(ProjectLevelEntry {
        id: level_id,
        name: name.to_string(),
        manifest: manifest_relative,
    });

    if let Err(err) = write_ron_file(project_file, &descriptor) {
        let _ = fs::remove_dir_all(&level_dir);
        return Err(format!("Не удалось обновить дескриптор проекта: {err}"));
    }

    info!("Создан новый уровень '{}', ID: {:016x}", name, level_id.0);

    Ok(level_id)
}


/// Загружает существующий дескриптор проекта и обновляет в нём
/// запись активного уровня.
///
/// Важно: остальные уровни сохраняются без изменений.
/// Это позволяет сохранять уровни независимо друг от друга,
/// не теряя список уровней проекта.
///
/// Если файл ещё не существует или содержит старый формат
/// ProjectManifest, создаётся новый дескриптор с активным уровнем.
fn update_project_descriptor(
    project_file: &Path,
    active_level: &ActiveLevel,
) -> Result<ProjectDescriptor, String> {
    let level_entry = ProjectLevelEntry {
        id: active_level.id,
        name: active_level.name.clone(),
        manifest: active_level.manifest_file.clone(),
    };

    // Пытаемся прочитать существующий дескриптор.
    if project_file.exists() {
        let project_text = fs::read_to_string(project_file)
            .map_err(|err| {
                format!(
                    "Не удалось прочитать дескриптор проекта {:?}: {err}",
                    project_file
                )
            })?;

        if let Ok(mut descriptor) =
            ron::from_str::<ProjectDescriptor>(&project_text)
        {
            // Если уровень уже зарегистрирован, обновляем его запись.
            // Если это новый уровень — добавляем его в список.
            if let Some(existing) = descriptor
                .levels
                .iter_mut()
                .find(|level| level.id == active_level.id)
            {
                *existing = level_entry;
            } else {
                descriptor.levels.push(level_entry);
            }

            // Проверяем, что базовый уровень всё ещё существует.
            // Если нет — назначаем активный уровень базовым.
            let base_level_exists = descriptor
                .levels
                .iter()
                .any(|level| level.id == descriptor.base_level_id);

            if !base_level_exists {
                descriptor.base_level_id = active_level.id;
            }

            // Имя проекта синхронизируем с именем файла.
            descriptor.name = project_file
                .file_stem()
                .and_then(|name| name.to_str())
                .unwrap_or("MonuProject")
                .to_string();

            return Ok(descriptor);
        }
    }

    // Новый проект или миграция старого формата.
    // Старый ProjectManifest не содержал списка уровней,
    // поэтому восстановить дополнительные записи из него невозможно.
    Ok(ProjectDescriptor {
        version: 1,
        name: project_file
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("MonuProject")
        .to_string(),
        base_level_id: active_level.id,
        levels: vec![level_entry],
    })
}

/// Приводит имя активного уровня и путь к его манифесту
/// в соответствие с именем, заданным в настройках редактора.
///
/// При переименовании перемещает всю папку уровня,
/// а не только файл Level.ron.
///
/// LevelId и папка Data/Levels/Level_ID не изменяются.
fn synchronize_active_level_name(
    project_root: &Path,
    active_level: &mut ActiveLevel,
    new_name: &str,
) -> Result<(), String> {
    let new_name = new_name.trim();

    if new_name.is_empty() {
        return Err("Имя уровня не может быть пустым.".into());
    }

    // Формируем безопасное имя папки.
    // Запрещённые символы и пробелы заменяем подчёркиванием.
    let mut folder_name = String::new();
    let mut previous_separator = false;

    for ch in new_name.chars() {
        if ch.is_alphanumeric() || ch == '-' || ch == '_' {
            folder_name.push(ch);
            previous_separator = false;
        } else if !previous_separator {
            folder_name.push('_');
            previous_separator = true;
        }
    }

    // Убираем лишние разделители по краям.
    let folder_name = folder_name
        .trim_matches(|ch| ch == '_' || ch == '.')
        .to_string();

    if folder_name.is_empty() {
        return Err("Имя уровня не содержит допустимых символов.".into());
    }

    // Новый путь относительно корня проекта.
    let new_manifest = PathBuf::from("Levels")
        .join(folder_name)
        .join("Level.ron");

    let old_manifest = active_level.manifest_file.clone();

    let old_dir = project_root
        .join(&old_manifest)
        .parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| "Некорректный старый путь уровня.".to_string())?;

    let new_dir = project_root
        .join(&new_manifest)
        .parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| "Некорректный новый путь уровня.".to_string())?;

    let old_file = project_root.join(&old_manifest);
    let new_file = project_root.join(&new_manifest);

    // Если путь изменился, перемещаем папку уровня.
    if old_dir != new_dir {
        // Не перезаписываем существующий уровень.
        if new_dir.exists() {
            return Err(format!(
                "Нельзя переименовать уровень: папка {:?} уже существует.",
                new_dir
            ));
        }

        if old_dir.exists() {
            // Создаём родительскую папку Levels, если её ещё нет.
            if let Some(parent) = new_dir.parent() {
                fs::create_dir_all(parent)
                    .map_err(|err| {
                        format!(
                            "Не удалось создать папку уровней: {err}"
                        )
                    })?;
            }

            // Перемещаем всю папку вместе с её содержимым.
            fs::rename(&old_dir, &new_dir)
                .map_err(|err| {
                    format!(
                        "Не удалось переименовать папку уровня {:?} в {:?}: {err}",
                        old_dir,
                        new_dir
                    )
                })?;
        } else {
            // Например, при первом сохранении через Save As.
            fs::create_dir_all(&new_dir)
                .map_err(|err| {
                    format!(
                        "Не удалось создать папку нового уровня: {err}"
                    )
                })?;
        }
    } else if old_file != new_file && old_file.exists() {
        // Если изменилось только имя файла манифеста.
        if new_file.exists() {
            return Err(format!(
                "Файл уровня {:?} уже существует.",
                new_file
            ));
        }

        fs::rename(&old_file, &new_file)
            .map_err(|err| {
                format!("Не удалось переименовать манифест уровня: {err}")
            })?;
    }

    // Обновляем данные уровня только после успешного перемещения.
    active_level.name = new_name.to_string();
    active_level.manifest_file = new_manifest;

    Ok(())
}


/// Загружает проект и восстанавливает активный уровень.
///
/// Поддерживает два формата:
/// - новый: главный ProjectDescriptor и отдельные Level.ron;
/// - старый: ProjectManifest непосредственно в файле проекта.
fn load_project(
    commands: &mut Commands,
    project_file: &Path,
    settings: &mut LevelSettings,
    env_settings: &mut MonuEnvironmentSettings,
    stream_state: &mut WorldStreamState,
    project_paths: &mut ProjectPaths,
    active_terrain: &mut ActiveTerrain,
    active_level: &mut ActiveLevel,
    terrain_roots: &Query<(Entity, &TerrainRoot, &TerrainSettings)>,
    grid_root: &Query<Entity, With<WorldGridRoot>>,
    chunks_q: &Query<SavedChunkItem>,
    objects_q: &Query<
    (
        Entity,
        Option<&Name>,
        &Transform,
        Option<&CellCoord>,
        Option<&ManuallyHidden>,
        Option<&PrimitiveKind>,
        Option<&GeneratedRockTag>,
        Option<&ObjAssetTag>,
        Option<&CaveVolume>,
        Option<&GltfAssetTag>,
    ),
    (With<LevelObject>, Without<TerrainChunk>),
    >,
    requested_level: Option<LevelId>,
) -> Result<(), String> {
    // Для восстановления объектов нужен корневой Entity мира.
    let root_entity = grid_root
        .single()
        .map_err(|_| "Не найден корневой Entity мира".to_string())?;

    // Читаем главный файл проекта.
    let project_text = fs::read_to_string(project_file)
        .map_err(|err| format!("Не удалось прочитать {:?}: {err}", project_file))?;

    let project_base_paths =
        ProjectPaths::from_project_file(project_file);

    // Определяем формат файла и загружаем манифест нужного уровня.
    let (manifest, loaded_level, is_new_format) =
        read_project_manifest(
            &project_text,
            &project_base_paths,
            requested_level,
        )?;



    // Очищаем чанки и объекты предыдущего уровня.
    clear_current_level(commands, chunks_q, objects_q, terrain_roots);

    *settings = manifest.settings.clone();
    *env_settings = manifest.environment.clone();
    
    // Определяем каталоги данных активного уровня.
    let paths = project_base_paths.for_level(loaded_level.id);

    paths
        .create_directories()
        .map_err(|err| format!("Не удалось создать структуру проекта: {err}"))?;

    let (data_dir, terrain_dir) = resolve_level_data_paths(
        project_file,
        &project_base_paths,
        &paths,
        is_new_format,
    );

    *project_paths = paths;
    *active_level = loaded_level;

    // Ищем все доступные чанки на диске.
    let mut available = scan_terrain_chunks(&terrain_dir);

    // Восстанавливаем Terrain и их настройки.
    let saved_terrains = restore_terrains(
        commands,
        root_entity,
        &manifest,
        &available,
        settings,
    );

    // Убираем чанки, которые больше не принадлежат существующим Terrain.
    let valid_terrain_ids: HashSet<TerrainId> = saved_terrains
        .iter()
        .map(|terrain| terrain.id)
        .collect();

    available.retain(|id, _| valid_terrain_ids.contains(id));

    // Выбираем первый Terrain как активный.
    active_terrain.id = saved_terrains
        .iter()
        .map(|terrain| terrain.id)
        .min_by_key(|id| id.0);

    // Передаём данные потоковой системе.
    stream_state.project_dir = Some(data_dir);
    stream_state.terrain_dir = Some(terrain_dir);
    stream_state.available_chunks = available;
    stream_state.pending_chunks.clear();
    stream_state.unloaded_entities = manifest.entities;
    stream_state.current_project_file = Some(project_file.to_path_buf());

    info!(
        "Уровень '{}' загружен. Запущена потоковая подгрузка.",
        active_level.name
    );

    Ok(())
}


/// Читает манифест проекта.
///
/// Если файл содержит ProjectDescriptor, открывает манифест
/// базового уровня. Если дескриптор не распознан, пробует
/// прочитать файл как старый ProjectManifest.
fn read_project_manifest(
    project_text: &str,
    project_paths: &ProjectPaths,
    requested_level: Option<LevelId>,
) -> Result<(ProjectManifest, ActiveLevel, bool), String> {
    match ron::from_str::<ProjectDescriptor>(project_text) {
        Ok(descriptor) => {
            let entry = if let Some(requested_id) = requested_level {
                descriptor
                .levels
                .iter()
                .find(|level| level.id == requested_id)
                .ok_or_else(|| {
                    format!("Уровень с ID {:?} не найден в проекте.", requested_id)
                })?
            } else {
                descriptor
                .levels
                .iter()
                .find(|level| level.id == descriptor.base_level_id)
                .or_else(|| descriptor.levels.first())
                .ok_or_else(|| "В проекте отсутствуют уровни".to_string())?
            };

            let level_path =
                project_paths.level_manifest_path(entry);

            let level_text = fs::read_to_string(&level_path)
                .map_err(|err| {
                    format!("Не удалось прочитать уровень {:?}: {err}", level_path)
                })?;

            let manifest = ron::from_str::<ProjectManifest>(&level_text)
                .map_err(|err| {
                    format!("Ошибка разбора манифеста уровня: {err}")
                })?;

            let active_level = ActiveLevel {
                id: entry.id,
                name: entry.name.clone(),
                manifest_file: entry.manifest.clone(),
            };

            Ok((manifest, active_level, true))
        }

        Err(_) => {
            // Старый формат: манифест находился непосредственно
            // в файле проекта, без отдельного ProjectDescriptor.
            let manifest = ron::from_str::<ProjectManifest>(project_text)
                .map_err(|err| {
                    format!("Ошибка разбора старого RON проекта: {err}")
                })?;

            Ok((manifest, ActiveLevel::default(), false))
        }
    }
}


/// Выбирает папки данных уровня с учётом старого формата.
///
/// Новый формат использует Data/Levels/Level_ID.
/// Старые проекты могут хранить Terrain в Data/Terrain
/// или в папке <имя проекта>_data/terrain.
fn resolve_level_data_paths(
    project_file: &Path,
    project_base_paths: &ProjectPaths,
    paths: &ProjectPaths,
    is_new_format: bool,
) -> (PathBuf, PathBuf) {
    if is_new_format {
        return (
            paths.level_data_dir.clone(),
            paths.terrain_dir.clone(),
        );
    }

    let stem = project_file
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("level");

    let legacy_data_dir = project_base_paths
        .root_dir
        .join(format!("{stem}_data"));

    let legacy_terrain_dir =
        legacy_data_dir.join("terrain");

    let old_terrain_dir =
        project_base_paths.terrain_dir.clone();

    let old_terrain_has_files = fs::read_dir(&old_terrain_dir)
        .map(|mut entries| entries.next().is_some())
        .unwrap_or(false);

    if old_terrain_has_files {
        (
            project_base_paths.data_dir.clone(),
            old_terrain_dir,
        )
    } else if legacy_terrain_dir.exists() {
        (
            legacy_data_dir,
            legacy_terrain_dir,
        )
    } else {
        (
            project_base_paths.data_dir.clone(),
            old_terrain_dir,
        )
    }
}


/// Сканирует папку Terrain и собирает координаты чанков.
///
/// Поддерживает старый формат, где файлы чанков лежали
/// непосредственно в папке Terrain, и новый формат
/// с отдельной папкой Terrain_<ID> для каждого ландшафта.
fn scan_terrain_chunks(
    terrain_dir: &Path,
) -> HashMap<TerrainId, HashSet<IVec2>> {
    let mut available: HashMap<TerrainId, HashSet<IVec2>> =
        HashMap::new();

    let Ok(entries) = fs::read_dir(terrain_dir) else {
        return available;
    };

    for entry in entries.flatten() {
        let path = entry.path();

        if !path.is_dir() {
            // Старый формат: chunk_X_Z.bin лежит прямо в Terrain.
            if let Some(file_stem) =
                path.file_stem().and_then(|name| name.to_str())
            {
                if let Some(coords) = file_stem.strip_prefix("chunk_") {
                    let parts: Vec<&str> = coords.split('_').collect();

                    if parts.len() == 2 {
                        if let (Ok(x), Ok(z)) = (
                            parts[0].parse::<i32>(),
                            parts[1].parse::<i32>(),
                        ) {
                            available
                                .entry(TerrainId(1))
                                .or_default()
                                .insert(IVec2::new(x, z));
                        }
                    }
                }
            }

            continue;
        }

        // Новый формат: Terrain_<ID>/chunk_X_Z.bin.
        let Some(folder_name) =
            path.file_name().and_then(|name| name.to_str())
            else {
                continue;
            };

        let Some(id_hex) = folder_name.strip_prefix("Terrain_") else {
            continue;
        };

        let Ok(id) = u64::from_str_radix(id_hex, 16) else {
            continue;
        };

        let terrain_id = TerrainId(id);
        let mut coords_set = HashSet::new();

        let Ok(chunk_files) = fs::read_dir(&path) else {
            available.insert(terrain_id, coords_set);
            continue;
        };

        for chunk_entry in chunk_files.flatten() {
            let chunk_path = chunk_entry.path();

            let Some(file_stem) =
                chunk_path.file_stem().and_then(|name| name.to_str())
            else {
                continue;
            };

            let Some(coords) = file_stem.strip_prefix("chunk_") else {
                continue;
            };

            let parts: Vec<&str> = coords.split('_').collect();

            if parts.len() != 2 {
                continue;
            }

            if let (Ok(x), Ok(z)) = (
                parts[0].parse::<i32>(),
                parts[1].parse::<i32>(),
            ) {
                coords_set.insert(IVec2::new(x, z));
            }
        }

        available.insert(terrain_id, coords_set);
    }

    available
}


/// Удаляет объекты предыдущего уровня.
///
/// Данные Terrain и объектов будут восстановлены из манифеста
/// и файлов активного уровня.
fn clear_current_level(
    commands: &mut Commands,
    chunks_q: &Query<SavedChunkItem>,
    objects_q: &Query<
        (
            Entity,
            Option<&Name>,
            &Transform,
            Option<&CellCoord>,
            Option<&ManuallyHidden>,
            Option<&PrimitiveKind>,
            Option<&GeneratedRockTag>,
            Option<&ObjAssetTag>,
            Option<&CaveVolume>,
            Option<&GltfAssetTag>,
        ),
        (With<LevelObject>, Without<TerrainChunk>),
    >,
    terrain_roots: &Query<(Entity, &TerrainRoot, &TerrainSettings)>,
) {
    // Удаляем загруженные чанки.
    for item in chunks_q.iter() {
        commands.entity(item.entity).despawn();
    }

    // Удаляем обычные объекты уровня.
    for (entity, _, _, _, _, _, _, _, _, _) in objects_q.iter() {
        commands.entity(entity).despawn();
    }

    // Удаляем корневые Entity всех Terrain предыдущего уровня.
    for (entity, _, _) in terrain_roots.iter() {
        commands.entity(entity).despawn();
    }
}


/// Создаёт TerrainRoot для каждого ландшафта из манифеста.
///
/// Если старый манифест не содержит списка Terrain,
/// восстанавливает их по найденным папкам чанков.
fn restore_terrains(
    commands: &mut Commands,
    root_entity: Entity,
    manifest: &ProjectManifest,
    available: &HashMap<TerrainId, HashSet<IVec2>>,
    settings: &LevelSettings,
) -> Vec<SavedTerrain> {
    let saved_terrains = if manifest.terrains.is_empty() {
        available
        .keys()
        .copied()
        .map(|id| SavedTerrain {
            id,
            name: format!("Terrain_{:03}", id.0),
            settings: TerrainSettings::default(),
            visible: true,
        })
        .collect()
    } else {
        manifest.terrains.clone()
    };

    for terrain in &saved_terrains {
        let entity = spawn_terrain_root(
            commands,
            root_entity,
            terrain.id,
            terrain.name.clone(),
            settings.space.cell_edge_length,
            settings.space.switching_threshold,
        );

        commands.entity(entity).insert(TerrainRoot {
            id: terrain.id,
            name: terrain.name.clone(),
            visible: terrain.visible,
            global_y_applied: 0.0,
        });

        commands
            .entity(entity)
            .insert(terrain.settings.clone());

        commands.entity(entity).insert(if terrain.visible {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }

    saved_terrains
}


/// Последовательная потоковая подгрузка чанков и объектов вокруг камеры (по 1 чанку и 2 объекта за кадр)
fn update_world_streaming(
    mut commands: Commands,
    settings: Res<LevelSettings>,
    mut stream_state: ResMut<WorldStreamState>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    grid_root: Query<Entity, With<WorldGridRoot>>,
    terrain_roots: Query<(Entity, &TerrainRoot)>,
    cam_q: Query<&CellCoord, With<FlyCamera>>,
    loaded_chunks_q: Query<(Entity, &TerrainChunk, Has<DirtyChunk>)>,
    asset_server: Res<AssetServer>,
    registry: Res<AssetRegistry>,
    project_paths: Res<ProjectPaths>,
) {
    let Ok(root_entity) = grid_root.single() else {
        return;
    };

    let Ok(cam_cell) = cam_q.single() else {
        return;
    };

    let Some(terrain_dir) = stream_state.terrain_dir.clone() else {
        return;
    };

    let cam_coord = IVec2::new(cam_cell.x as i32, cam_cell.z as i32);
    let load_radius = (settings.space.streaming_radius as i32 + 2).max(3);
    let unload_radius = load_radius + 3;

    // Учитываем ID Terrain вместе с координатами чанков.
    let mut loaded_set: HashSet<(TerrainId, IVec2)> = HashSet::new();

    // 1. Выгружаем дальние чистые чанки.
    for (ent, chunk, is_dirty) in &loaded_chunks_q {
        let dist = (chunk.coord - cam_coord).abs().max_element();

        if dist > unload_radius && !is_dirty {
            commands.entity(ent).despawn();
        } else {
            loaded_set.insert((chunk.terrain_id, chunk.coord));
        }
    }

    // 2. Формируем очередь загрузки по всем Terrain.
    if stream_state.pending_chunks.is_empty() {
        let mut candidates: Vec<(TerrainId, IVec2)> = stream_state
            .available_chunks
            .iter()
            .flat_map(|(terrain_id, coords)| {
                coords.iter().copied().map(|coord| (*terrain_id, coord))
            })
            .filter(|(terrain_id, coord)| {
                !loaded_set.contains(&(*terrain_id, *coord))
                && (*coord - cam_coord).abs().max_element() <= load_radius
            })
            .collect();

        candidates.sort_by_key(|(_, coord)| {
            (*coord - cam_coord).length_squared()
        });

        stream_state.pending_chunks.extend(candidates);
    }

    // 3. Загружаем максимум один чанк за кадр.
    if let Some((terrain_id, coord)) = stream_state.pending_chunks.pop_front() {
        if !loaded_set.contains(&(terrain_id, coord)) {
            let Some((terrain_root_entity, _)) = terrain_roots
                .iter()
                .find(|(_, root)| root.id == terrain_id)
                else {
                    warn!("Не найден TerrainRoot для Terrain {:?}", terrain_id);
                    return;
                };

            let terrain_data_dir =
                storage::terrain_directory(&terrain_dir, terrain_id);

            let chunk_path = terrain_data_dir.join(format!(
                "chunk_{}_{}.bin",
                coord.x,
                coord.y
            ));

            if let Ok((hm, mat_override)) =
                storage::load_heightmap_binary(&chunk_path, settings.space.cell_edge_length)
            {
                let mesh = meshes.add(hm.build_mesh(&Default::default()));

                let mat = materials.add(StandardMaterial {
                    base_color: Color::WHITE,
                    perceptual_roughness: 0.9,
                    reflectance: 0.1,
                    ..default()
                });

                let mut ent_cmds = commands.spawn((
                    Name::new(format!(
                        "Terrain_{:016x}_[{}, {}]",
                        terrain_id.0,
                        coord.x,
                        coord.y
                    )),
                    LevelObject,
                    TerrainChunk { terrain_id, coord },
                    hm,
                    crate::engine::terrain::DirtyWeightmap,
                    Mesh3d(mesh),
                    MeshMaterial3d(mat),
                    Transform::default(),
                    Visibility::default(),
                    CellCoord::new(
                        coord.x as i64,
                        0,
                        coord.y as i64,
                    ),
                ));

                if let Some(inst_name) = mat_override {
                    ent_cmds.insert(crate::engine::materials::AssignedMaterial {
                        instance_name: inst_name,
                    });
                }

                let ent = ent_cmds.id();
                commands.entity(terrain_root_entity).add_child(ent);
            }

        }
    }

    // 4. Подгружаем до двух объектов из манифеста за кадр.
    if !stream_state.unloaded_entities.is_empty() {
        let Some(data_dir) = stream_state.project_dir.clone() else {
            return;
        };

        stream_state.unloaded_entities.sort_by_key(|e| {
            let dx = e.cell[0] - cam_cell.x;
            let dz = e.cell[2] - cam_cell.z;
            dx * dx + dz * dz
        });

        let batch_count = stream_state.unloaded_entities.len().min(2);

        for item in stream_state.unloaded_entities.drain(0..batch_count) {
            let cell = CellCoord::new(
                item.cell[0],
                item.cell[1],
                item.cell[2],
            );

            let tf = Transform {
                translation: Vec3::from(item.translation),
                rotation: Quat::from_array(item.rotation),
                scale: Vec3::from(item.scale),
            };

            let mut ent_cmds = commands.spawn((
                Name::new(item.name),
                LevelObject,
                tf,
                if item.hidden {
                    Visibility::Hidden
                } else {
                    Visibility::default()
                },
                cell,
            ));

            if item.hidden {
                ent_cmds.insert(ManuallyHidden);
            }

            match item.kind {
                SavedEntityKind::GltfMesh {
                    asset_id,
                    scene_index,
                } => {
                    let Some(path) = registry.resolve(
                        &project_paths.content_dir,
                        asset_id,
                    ) else {
                        error!("Не найден GLB с AssetId {:?}", asset_id);
                        continue;
                    };

                    let scene_handle = asset_server
                        .load_builder()
                        .override_unapproved()
                        .load(
                            bevy::gltf::GltfAssetLabel::Scene(scene_index)
                            .from_asset(path.clone())
                        );

                    ent_cmds.insert((
                        GltfAssetTag {
                            asset_id,
                            scene_index,
                        },
                        bevy::prelude::WorldAssetRoot(scene_handle),
                    ));
                }
                
                SavedEntityKind::ObjMesh { path } => {
                    match crate::engine::obj_loader::load_obj_mesh(&path) {
                        Ok(raw_mesh) => {
                            let mesh = meshes.add(raw_mesh);
                            let mat = materials.add(StandardMaterial {
                                base_color: Color::srgb(0.75, 0.75, 0.78),
                                perceptual_roughness: 0.85,
                                ..default()
                            });

                            ent_cmds.insert((
                                ObjAssetTag(path),
                                Mesh3d(mesh),
                                MeshMaterial3d(mat),
                            ));
                        }
                        Err(err) => {
                            error!(
                                "Не удалось загрузить OBJ {:?} из проекта: {err}",
                                path
                            );
                        }
                    }
                }

                SavedEntityKind::Cube { size } => {
                    let mesh = meshes.add(Cuboid::from_size(size));
                    let mat = materials.add(Color::srgb(0.65, 0.72, 0.80));

                    ent_cmds.insert((
                        PrimitiveKind::Cube { size },
                        Mesh3d(mesh),
                        MeshMaterial3d(mat),
                    ));
                }

                SavedEntityKind::Plane { size } => {
                    let mesh = meshes.add(
                        Plane3d::default().mesh().size(size, size)
                    );
                    let mat = materials.add(Color::srgb(0.45, 0.55, 0.45));

                    ent_cmds.insert((
                        PrimitiveKind::Plane { size },
                        Mesh3d(mesh),
                        MeshMaterial3d(mat),
                    ));
                }

                SavedEntityKind::GeneratedRock(params) => {
                    let mesh = meshes.add(generate_rock_mesh(&params));
                    let mat = materials.add(StandardMaterial {
                        base_color: Color::srgb(0.65, 0.63, 0.60),
                        perceptual_roughness: 0.92,
                        ..default()
                    });

                    ent_cmds.insert((
                        GeneratedRockTag(params),
                        Mesh3d(mesh),
                        MeshMaterial3d(mat),
                    ));
                }

                SavedEntityKind::Cave { bin_file, .. } => {
                    let cave_path = data_dir.join(bin_file);

                    if let Ok(vol) = load_cave_binary(&cave_path) {
                        let mesh = meshes.add(vol.build_mesh());
                        let mat = materials.add(StandardMaterial {
                            base_color: Color::WHITE,
                            perceptual_roughness: 0.92,
                            double_sided: true,
                            cull_mode: None,
                            ..default()
                        });

                        ent_cmds.insert((
                            vol,
                            Mesh3d(mesh),
                            MeshMaterial3d(mat),
                        ));
                    }
                }
            }

            let id = ent_cmds.id();
            commands.entity(root_entity).add_child(id);
        }
    }
}

fn create_default_terrain_material_files(
    paths: &ProjectPaths,
) -> Result<(), String> {
    let graph_path = paths
        .material_graphs_dir
        .join("M_Terrain_Solid.mmat");

    let instance_path = paths
        .material_instances_dir
        .join("MI_Terrain_Solid.mmi");

    if !graph_path.exists() {
        let graph = MaterialGraphAsset::preset_terrain_solid();

        save_material_graph(&graph_path, &graph)
            .map_err(|e| format!("Не удалось создать M_Terrain_Solid: {e}"))?;
    }

    if !instance_path.exists() {
        let instance = MaterialInstanceAsset {
            name: "MI_Terrain_Solid".into(),
            parent_graph: "M_Terrain_Solid".into(),
            scalar_overrides: HashMap::new(),
            vector_overrides: HashMap::new(),
            texture_overrides: HashMap::new(),
        };

        save_material_instance(&instance_path, &instance)
            .map_err(|e| format!("Не удалось создать MI_Terrain_Solid: {e}"))?;
    }

    Ok(())
}

