use crate::app::WorldGridRoot;
use crate::generators::{generate_rock_mesh, CaveVolume, RockParams};
use crate::settings::LevelSettings;
use crate::terrain::{
    spawn_terrain_root, storage, ActiveTerrain, TerrainChunk, TerrainHeightmap, TerrainId,
    TerrainRoot, DirtyChunk, TerrainSettings
};
use crate::world::{LevelObject, ManuallyHidden};
use bevy::prelude::*;
use big_space::prelude::CellCoord;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use crate::camera::FlyCamera;
use std::collections::{HashMap, HashSet, VecDeque};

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
    pub entities: Vec<SavedEntity>,

    #[serde(default)]
    pub terrains: Vec<SavedTerrain>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedTerrain {
    pub id: TerrainId,
    pub name: String,

    #[serde(default)]
    pub settings: crate::terrain::TerrainSettings,
}

#[derive(Message, Debug, Clone)]
pub enum ProjectCommand {
    SaveCurrentProject,
    SaveProjectAs(PathBuf),
    LoadProjectFrom(PathBuf),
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
            .add_message::<ProjectCommand>()
            .add_systems(Update, (handle_project_commands, update_world_streaming));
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


fn handle_project_commands(
    mut commands: Commands,
    mut reader: MessageReader<ProjectCommand>,
    mut settings: ResMut<LevelSettings>,
    mut stream_state: ResMut<WorldStreamState>,
    mut project_paths: ResMut<ProjectPaths>,
    mut active_terrain: ResMut<ActiveTerrain>,
    mut active_level: ResMut<ActiveLevel>,
    terrain_roots: Query<(Entity, &TerrainRoot, &TerrainSettings)>,
    grid_root: Query<Entity, With<WorldGridRoot>>,
    chunks_q: Query<(Entity, &TerrainChunk, &TerrainHeightmap, Has<DirtyChunk>)>,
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
    ),
    (With<LevelObject>, Without<TerrainChunk>),
    >,
) {
    let Ok(root_entity) = grid_root.single() else {
        return;
    };

    for cmd in reader.read() {
        let target_save_path = match cmd {
            ProjectCommand::SaveProjectAs(path) => Some(path.clone()),
            ProjectCommand::SaveCurrentProject => {
                stream_state.current_project_file.clone()
            }
            ProjectCommand::LoadProjectFrom(_) => None,
        };

        // ============================================================
        // SAVE PROJECT
        // ============================================================
        if let Some(ron_path) = target_save_path {
            let project_base_paths =
                ProjectPaths::from_project_file(&ron_path);

            let paths = project_base_paths.for_level(active_level.id);

            if let Err(err) = paths.create_directories() {
                error!("Не удалось создать структуру проекта: {err}");
                continue;
            }

            let data_dir = paths.level_data_dir.clone();
            let terrain_dir = paths.terrain_dir.clone();

            // Сохраняем изменённые чанки активного уровня.
            let mut saved_chunks = 0usize;

            for (entity, chunk, heightmap, is_dirty) in &chunks_q {
                if !is_dirty {
                    continue;
                }

                let terrain_data_dir =
                    storage::terrain_directory(
                        &terrain_dir,
                        chunk.terrain_id,
                    );

                let chunk_file = terrain_data_dir.join(format!(
                    "chunk_{}_{}.bin",
                    chunk.coord.x,
                    chunk.coord.y,
                ));

                if let Err(err) =
                    storage::save_heightmap_to_path(&chunk_file, heightmap)
                {
                    error!("Ошибка сохранения чанка: {err}");
                } else {
                    commands.entity(entity).remove::<DirtyChunk>();

                    stream_state
                        .available_chunks
                        .entry(chunk.terrain_id)
                        .or_default()
                        .insert(chunk.coord);

                    saved_chunks += 1;
                }
            }

            // Сохраняем объекты уровня.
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
            ) in &objects_q
                {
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
                        let rel_file =
                            format!("Caves/cave_{cave_idx}.bin");
                        cave_idx += 1;

                        let full_cave_path = data_dir.join(&rel_file);

                        if let Err(err) =
                            save_cave_binary(&full_cave_path, volume)
                        {
                            error!("{err}");
                            continue;
                        }

                        SavedEntityKind::Cave {
                            bin_file: rel_file,
                            dims: volume.dims.to_array(),
                            voxel_size: volume.voxel_size,
                        }
                    } else {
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

            // Сохраняем параметры всех Terrain активного уровня.
            let saved_terrains: Vec<SavedTerrain> = terrain_roots
                .iter()
                .map(|(_, terrain, terrain_settings)| SavedTerrain {
                    id: terrain.id,
                    name: terrain.name.clone(),
                    settings: terrain_settings.clone(),
                })
                .collect();

            let manifest = ProjectManifest {
                version: 2,
                settings: settings.clone(),
                entities: saved_entities,
                terrains: saved_terrains,
            };

            // Путь к файлу-манифесту текущего уровня.
            let level_entry = ProjectLevelEntry {
                id: active_level.id,
                name: active_level.name.clone(),
                manifest: active_level.manifest_file.clone(),
            };

            let level_manifest_path =
                project_base_paths.level_manifest_path(&level_entry);

            if let Some(parent) = level_manifest_path.parent() {
                if let Err(err) = fs::create_dir_all(parent) {
                    error!("Не удалось создать папку уровня: {err}");
                    continue;
                }
            }

            let level_text = match ron::ser::to_string_pretty(
                &manifest,
                ron::ser::PrettyConfig::default(),
            ) {
                Ok(text) => text,
                Err(err) => {
                    error!("Ошибка сериализации уровня: {err}");
                    continue;
                }
            };

            if let Err(err) =
                fs::write(&level_manifest_path, level_text)
            {
                error!("Ошибка сохранения уровня: {err}");
                continue;
            }

            // Пока в проекте сохраняется один активный уровень.
            // Список уровней будет расширен при реализации менеджера уровней.
            let descriptor = ProjectDescriptor {
                version: 1,
                name: ron_path
                .file_stem()
                .and_then(|name| name.to_str())
                .unwrap_or("MonuProject")
                .to_string(),
                base_level_id: active_level.id,
                levels: vec![level_entry],
            };

            let descriptor_text = match ron::ser::to_string_pretty(
                &descriptor,
                ron::ser::PrettyConfig::default(),
            ) {
                Ok(text) => text,
                Err(err) => {
                    error!("Ошибка сериализации проекта: {err}");
                    continue;
                }
            };

            if let Err(err) =
                fs::write(&ron_path, descriptor_text)
            {
                error!("Ошибка сохранения файла проекта: {err}");
                continue;
            }

            stream_state.project_dir = Some(data_dir);
            stream_state.terrain_dir = Some(terrain_dir);
            stream_state.current_project_file =
                Some(ron_path.clone());

            *project_paths = paths;

            info!(
                "Проект и уровень сохранены ({} изменённых чанков): {:?}",
                saved_chunks,
                ron_path
            );

            continue;
        }

        // ============================================================
        // LOAD PROJECT
        // ============================================================
        let ProjectCommand::LoadProjectFrom(ron_path) = cmd else {
            continue;
        };

        let ron_text = match fs::read_to_string(ron_path) {
            Ok(text) => text,
            Err(err) => {
                error!(
                    "Не удалось прочитать файл проекта {:?}: {err}",
                    ron_path
                );
                continue;
            }
        };

        let project_base_paths =
            ProjectPaths::from_project_file(ron_path);

        // Пробуем новый формат — ProjectDescriptor.
        // Если это старый формат, читаем ProjectManifest напрямую.
        let (manifest, loaded_level, is_project_descriptor) =
            match ron::from_str::<ProjectDescriptor>(&ron_text) {
                Ok(descriptor) => {
                    let Some(entry) = descriptor
                        .levels
                        .iter()
                        .find(|level| {
                            level.id == descriptor.base_level_id
                        })
                        .or_else(|| descriptor.levels.first())
                        else {
                            error!(
                                "В проекте отсутствуют уровни: {:?}",
                                ron_path
                            );
                            continue;
                        };

                    let level_path =
                        project_base_paths.level_manifest_path(entry);

                    let level_text = match fs::read_to_string(&level_path) {
                        Ok(text) => text,
                        Err(err) => {
                            error!(
                                "Не удалось прочитать уровень {:?}: {err}",
                                level_path
                            );
                            continue;
                        }
                    };

                    let level_manifest =
                        match ron::from_str::<ProjectManifest>(&level_text) {
                            Ok(manifest) => manifest,
                            Err(err) => {
                                error!(
                                    "Ошибка разбора манифеста уровня: {err}"
                                );
                                continue;
                            }
                        };

                    (
                        level_manifest,
                        ActiveLevel {
                            id: entry.id,
                            name: entry.name.clone(),
                            manifest_file: entry.manifest.clone(),
                        },
                        true,
                    )
                }

                Err(_) => {
                    // Совместимость со старым форматом:
                    // ProjectManifest хранился прямо в MyGame.ron.
                    let old_manifest =
                        match ron::from_str::<ProjectManifest>(&ron_text) {
                            Ok(manifest) => manifest,
                            Err(err) => {
                                error!(
                                    "Ошибка разбора RON проекта: {err}"
                                );
                                continue;
                            }
                        };

                    (
                        old_manifest,
                        ActiveLevel::default(),
                        false,
                    )
                }
            };

        // Запоминаем Terrain старой сцены до их удаления.
        let previous_terrains: Vec<SavedTerrain> = terrain_roots
            .iter()
            .map(|(_, terrain, terrain_settings)| SavedTerrain {
                id: terrain.id,
                name: terrain.name.clone(),
                settings: terrain_settings.clone(),
            })
            .collect();

        // Очищаем чанки предыдущего уровня.
        for (entity, _, _, _) in &chunks_q {
            commands.entity(entity).despawn();
        }

        // Очищаем объекты предыдущего уровня.
        for (entity, _, _, _, _, _, _, _, _) in &objects_q {
            commands.entity(entity).despawn();
        }

        *settings = manifest.settings.clone();

        // Определяем каталоги данных активного уровня.
        let paths =
            project_base_paths.for_level(loaded_level.id);

        if let Err(err) = paths.create_directories() {
            error!("Не удалось создать структуру проекта: {err}");
            continue;
        }

        let stem = ron_path
            .file_stem()
            .and_then(|name| name.to_str())
            .unwrap_or("level");

        let legacy_data_dir = project_base_paths
            .root_dir
            .join(format!("{stem}_data"));

        let legacy_terrain_dir =
            legacy_data_dir.join("terrain");

        let (data_dir, terrain_dir) = if is_project_descriptor {
            // Новый формат: данные отдельно для каждого уровня.
            (
                paths.level_data_dir.clone(),
                paths.terrain_dir.clone(),
            )
        } else {
            // Старый формат: сначала проверяем Data/Terrain.
            let old_terrain_dir =
                project_base_paths.terrain_dir.clone();

            let old_terrain_has_files =
                fs::read_dir(&old_terrain_dir)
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
        };

        *project_paths = paths;
        *active_level = loaded_level;

        // Сканируем чанки отдельно для каждого Terrain.
        let mut available: HashMap<TerrainId, HashSet<IVec2>> =
            HashMap::new();

        if let Ok(entries) = fs::read_dir(&terrain_dir) {
            for entry in entries.flatten() {
                let path = entry.path();

                if !path.is_dir() {
                    // Старый формат: чанки лежали прямо в Data/Terrain.
                    if let Some(file_stem) =
                        path.file_stem().and_then(|name| name.to_str())
                    {
                        if let Some(coords) =
                            file_stem.strip_prefix("chunk_")
                        {
                            let parts: Vec<&str> =
                                coords.split('_').collect();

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

                let Some(folder_name) =
                    path.file_name().and_then(|name| name.to_str())
                    else {
                        continue;
                    };

                let Some(id_hex) =
                    folder_name.strip_prefix("Terrain_")
                    else {
                        continue;
                    };

                let Ok(id) = u64::from_str_radix(id_hex, 16) else {
                    continue;
                };

                let terrain_id = TerrainId(id);
                let mut coords_set = HashSet::new();

                if let Ok(chunk_files) = fs::read_dir(&path) {
                    for chunk_entry in chunk_files.flatten() {
                        let chunk_path = chunk_entry.path();

                        let Some(file_stem) = chunk_path
                            .file_stem()
                            .and_then(|name| name.to_str())
                            else {
                                continue;
                            };

                        let Some(coords) =
                            file_stem.strip_prefix("chunk_")
                            else {
                                continue;
                            };

                        let parts: Vec<&str> =
                            coords.split('_').collect();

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
                }

                available.insert(terrain_id, coords_set);
            }
        }

        // Удаляем TerrainRoot предыдущего уровня.
        for (entity, _, _) in &terrain_roots {
            commands.entity(entity).despawn();
        }

        // Восстанавливаем Terrain из манифеста.
        // Для старых проектов без списка terrains используем
        // найденные чанки и сохранённые параметры старой сцены.
        let saved_terrains: Vec<SavedTerrain> =
            if manifest.terrains.is_empty() {
                available
                .keys()
                .copied()
                .map(|id| {
                    let (name, terrain_settings) = previous_terrains
                        .iter()
                        .find(|terrain| terrain.id == id)
                        .map(|terrain| {
                            (
                                terrain.name.clone(),
                                terrain.settings.clone(),
                            )
                        })
                        .unwrap_or_else(|| {
                            (
                                format!("Terrain_{}", id.0),
                                TerrainSettings::default(),
                            )
                        });

                    SavedTerrain {
                        id,
                        name,
                        settings: terrain_settings,
                    }
                })
                .collect()
            } else {
                manifest.terrains.clone()
            };

        // Оставляем чанки только существующих Terrain.
        let valid_terrain_ids: HashSet<TerrainId> =
            saved_terrains
            .iter()
            .map(|terrain| terrain.id)
            .collect();

        available.retain(|id, _| valid_terrain_ids.contains(id));

        // Создаём TerrainRoot и восстанавливаем настройки.
        for terrain in &saved_terrains {
            let entity = spawn_terrain_root(
                &mut commands,
                root_entity,
                terrain.id,
                terrain.name.clone(),
                settings.space.cell_edge_length,
                settings.space.switching_threshold,
            );

            commands
                .entity(entity)
                .insert(terrain.settings.clone());
        }

        active_terrain.id = saved_terrains
            .iter()
            .map(|terrain| terrain.id)
            .min_by_key(|id| id.0);

        // Обновляем состояние потоковой загрузки.
        stream_state.project_dir = Some(data_dir);
        stream_state.terrain_dir = Some(terrain_dir);
        stream_state.available_chunks = available;
        stream_state.pending_chunks.clear();
        stream_state.unloaded_entities = manifest.entities;
        stream_state.current_project_file =
            Some(ron_path.clone());

        info!(
            "Уровень '{}' загружен, запущена потоковая подгрузка.",
            active_level.name
        );
    }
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

            if let Ok(hm) =
                storage::load_heightmap_binary(&chunk_path, settings.space.cell_edge_length)
            {
                let mesh = meshes.add(hm.build_mesh(&Default::default()));

                let mat = materials.add(StandardMaterial {
                    base_color: Color::WHITE,
                    perceptual_roughness: 0.9,
                    reflectance: 0.1,
                    ..default()
                });

                let ent = commands
                    .spawn((
                        Name::new(format!(
                            "Terrain_{:016x}_[{}, {}]",
                            terrain_id.0,
                            coord.x,
                            coord.y
                        )),
                        LevelObject,
                        TerrainChunk { terrain_id, coord },
                        hm,
                        Mesh3d(mesh),
                        MeshMaterial3d(mat),
                        Transform::default(),
                        Visibility::default(),
                        CellCoord::new(
                            coord.x as i64,
                            0,
                            coord.y as i64,
                        ),
                    ))
                    .id();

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
                SavedEntityKind::ObjMesh { path } => {
                    match crate::obj_loader::load_obj_mesh(&path) {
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
