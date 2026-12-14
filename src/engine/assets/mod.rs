pub mod watcher;

use bevy::prelude::*;
use serde::{Deserialize, Serialize};
pub use watcher::{
    AssetChangeKind,
    AssetContentChanged,
    AssetWatcherPlugin,
    MonuAssetEvent,
};
use std::collections::{HashMap, HashSet};
//use std::ffi::OsString;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// Постоянный идентификатор ресурса.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AssetId(pub u128);

impl serde::Serialize for AssetId {
    fn serialize<S>(
        &self,
        serializer: S,
    ) -> Result<S::Ok, S::Error>
        where
        S: serde::Serializer,
        {
            serializer.serialize_str(&format!("{:032x}", self.0))
        }
}

impl<'de> serde::Deserialize<'de> for AssetId {
    fn deserialize<D>(
        deserializer: D,
    ) -> Result<Self, D::Error>
        where
        D: serde::Deserializer<'de>,
        {
            let value = String::deserialize(deserializer)?;

            u128::from_str_radix(value.trim_start_matches("0x"), 16)
            .map(AssetId)
            .map_err(serde::de::Error::custom)
        }
}

/// Тип ресурса Monu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AssetKind {
    Mesh,
    Texture,
    MaterialGraph,
    MaterialInstance,
    Cave,
    Prefab,
    Audio,
    Animation,
    Other,
}

/// Метаданные ресурса, сохраняемые рядом с файлом.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssetMetadata {
    pub version: u32,
    pub id: AssetId,
    pub kind: AssetKind,

    #[serde(default)]
    pub source: Option<PathBuf>,

    #[serde(default)]
    pub dependencies: Vec<AssetId>,
}

/// Запись общего реестра.
#[derive(Debug, Clone)]
pub struct AssetRecord {
    pub metadata: AssetMetadata,

    /// Путь относительно Content.
    pub path: PathBuf,
}

/// Тип обнаруженной проблемы в ресурсах.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssetDiagnosticKind {
    MissingDependency,
    PrefabCycle,
}

/// Одна проблема в Asset Registry.
#[derive(Debug, Clone)]
pub struct AssetDiagnostic {
    pub kind: AssetDiagnosticKind,
    /// Ресурс, в котором обнаружена проблема.
    pub asset: AssetId,
    /// Связанный ресурс, если применимо.
    pub related: Option<AssetId>,
    pub message: String,
}

/// Общий реестр ресурсов проекта.
#[derive(Resource, Debug, Default)]
pub struct AssetRegistry {
    by_id: HashMap<AssetId, AssetRecord>,
    by_path: HashMap<PathBuf, AssetId>,

    /// Обратный граф: ID зависимости -> ресурсы, которые от неё зависят.
    dependents: HashMap<AssetId, HashSet<AssetId>>,
}

static NEXT_ASSET_ID: AtomicU64 = AtomicU64::new(1);

const METADATA_SUFFIX: &str = ".meta.ron";
const METADATA_VERSION: u32 = 1;

impl AssetId {
    fn generate() -> Self {
        let time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();

        let sequence =
            NEXT_ASSET_ID.fetch_add(1, Ordering::Relaxed) as u128;

        Self((time << 32) ^ sequence)
    }
}

impl AssetRegistry {
    /// Перестраивает реестр по метаданным внутри Content.
    ///
    /// Старый реестр сохраняется, если обнаружена ошибка.
    pub fn rebuild(&mut self, content_dir: &Path) -> Result<(), String> {
        let mut next = Self::default();

        if !content_dir.exists() {
            *self = next;
            return Ok(());
        }

        let mut pending = vec![content_dir.to_path_buf()];

        while let Some(directory) = pending.pop() {
            let entries = fs::read_dir(&directory)
                .map_err(|e| format!(
                    "Не удалось прочитать {}: {e}",
                    directory.display()
                ))?;

            for entry in entries {
                let entry = entry.map_err(|e| e.to_string())?;
                let path = entry.path();
                let file_type = entry.file_type()
                    .map_err(|e| e.to_string())?;

                if file_type.is_dir() {
                    pending.push(path);
                    continue;
                }

                if !file_type.is_file() {
                    continue;
                }

                let Some(name) = path.file_name().and_then(|n| n.to_str())
                    else {
                        continue;
                    };

                if !name.ends_with(METADATA_SUFFIX) {
                    continue;
                }

                let metadata_text = fs::read_to_string(&path)
                    .map_err(|e| format!(
                        "Не удалось прочитать метаданные {}: {e}",
                        path.display()
                    ))?;

                let metadata: AssetMetadata =
                    ron::from_str(&metadata_text)
                    .map_err(|e| format!(
                        "Ошибка метаданных {}: {e}",
                        path.display()
                    ))?;

                let asset_name = name
                    .strip_suffix(METADATA_SUFFIX)
                    .ok_or("Некорректное имя metadata-файла")?;

                let asset_path = path
                    .parent()
                    .unwrap_or(content_dir)
                    .join(asset_name);

                let relative_path = asset_path
                    .strip_prefix(content_dir)
                    .map_err(|e| e.to_string())?
                    .to_path_buf();

                if !asset_path.is_file() {
                    return Err(format!(
                        "Файл ресурса не найден: {}",
                        asset_path.display()
                    ));
                }

                if next.by_id.contains_key(&metadata.id) {
                    return Err(format!(
                        "Повторяющийся AssetId: {:?}",
                        metadata.id
                    ));
                }

                if next.by_path.contains_key(&relative_path) {
                    return Err(format!(
                        "Повторяющийся путь ресурса: {}",
                        relative_path.display()
                    ));
                }

                next.by_path.insert(
                    relative_path.clone(),
                    metadata.id,
                );

                next.by_id.insert(
                    metadata.id,
                    AssetRecord {
                        metadata,
                        path: relative_path,
                    },
                );
            }
        }

        // Построение графа при загрузке проекта
        next.rebuild_dependency_index();

        *self = next;
        Ok(())
    }

    /// Копирует внешний файл в Content и регистрирует его как Asset.
    /// При совпадении имени подбирает свободное имя, не перезаписывая файлы.
    pub fn import_file(
        &mut self,
        content_dir: &Path,
        source_path: &Path,
        kind: AssetKind,
    ) -> Result<AssetId, String> {
        if !source_path.is_file() {
            return Err(format!(
                "Исходный файл не найден: {}",
                source_path.display()
            ));
        }

        let file_name = source_path
            .file_name()
            .ok_or("Не удалось определить имя файла")?;

        let folder = match kind {
            AssetKind::Mesh => "Meshes",
            AssetKind::Texture => "Textures",
            AssetKind::MaterialGraph => "Materials/Graphs",
            AssetKind::MaterialInstance => "Materials/Instances",
            AssetKind::Cave => "Caves",
            AssetKind::Prefab => "Prefabs",
            AssetKind::Audio => "Audio",
            AssetKind::Animation => "Animations",
            AssetKind::Other => "Other",
        };

        let target_dir = content_dir.join(folder);
        fs::create_dir_all(&target_dir)
            .map_err(|e| format!("Не удалось создать папку: {e}"))?;

        let stem = source_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Asset");

        let extension = source_path.extension();

        let mut index = 0u32;

        let (target_path, relative_path) = loop {
            let name = if index == 0 {
                file_name.to_os_string()
            } else if let Some(ext) = extension {
                let mut name = std::ffi::OsString::from(
                    format!("{stem}_{index}")
                );
                name.push(".");
                name.push(ext);
                name
            } else {
                std::ffi::OsString::from(format!("{stem}_{index}"))
            };

            let candidate = target_dir.join(name);
            let mut metadata_candidate =
                candidate.as_os_str().to_os_string();
            metadata_candidate.push(METADATA_SUFFIX);
            let metadata_candidate = PathBuf::from(metadata_candidate);

            if !candidate.exists() && !metadata_candidate.exists() {
                let relative = candidate
                    .strip_prefix(content_dir)
                    .map_err(|e| e.to_string())?
                    .to_path_buf();

                break (candidate, relative);
            }

            index += 1;
        };

        fs::copy(source_path, &target_path)
            .map_err(|e| format!("Ошибка копирования ресурса: {e}"))?;

        let id = match self.register(content_dir, &relative_path, kind) {
            Ok(id) => id,
            Err(error) => {
                let _ = fs::remove_file(&target_path);
                return Err(error);
            }
        };

        let source = match source_path.canonicalize() {
            Ok(path) => path,
            Err(error) => {
                let _ = self.remove_path(content_dir, &relative_path);
                let _ = fs::remove_file(&target_path);
                return Err(format!(
                    "Не удалось сохранить путь исходного файла: {error}"
                ));
            }
        };

        if let Err(error) = self.set_source(content_dir, id, Some(source)) {
            let _ = self.remove_path(content_dir, &relative_path);
            let _ = fs::remove_file(&target_path);
            return Err(error);
        }

        Ok(id)
    }

    /// Импортирует файл в Content и создаёт метаданные.
    /// Если файл уже зарегистрирован, возвращает существующий AssetId.
    pub fn import(
        &mut self,
        content_dir: &Path,
        relative_path: &Path,
        kind: AssetKind,
    ) -> Result<AssetId, String> {
        validate_relative_path(relative_path)?;

        if let Some(id) = self.id_for_path(relative_path) {
            return Ok(id);
        }

        let full_path = content_dir.join(relative_path);

        if !full_path.is_file() {
            return Err(format!(
                "Файл для импорта не найден: {}",
                full_path.display()
            ));
        }

        let mut metadata_path = full_path.as_os_str().to_os_string();
        metadata_path.push(METADATA_SUFFIX);
        let metadata_path = PathBuf::from(metadata_path);

        if metadata_path.exists() {
            return Err(format!(
                "Метаданные уже существуют, но ресурс отсутствует в Registry. \
                 Выполните rebuild: {}",
                metadata_path.display()
            ));
        }

        self.register(content_dir, relative_path, kind)
    }

    /// Регистрирует существующий файл как Asset.
    ///
    /// Создаёт sidecar-файл с постоянным AssetId.
    pub fn register(
        &mut self,
        content_dir: &Path,
        relative_path: &Path,
        kind: AssetKind,
    ) -> Result<AssetId, String> {
        validate_relative_path(relative_path)?;

        if self.by_path.contains_key(relative_path) {
            return Err(format!(
                "Ресурс уже зарегистрирован: {}",
                relative_path.display()
            ));
        }

        let full_path = content_dir.join(relative_path);

        if !full_path.is_file() {
            return Err(format!(
                "Файл ресурса не найден: {}",
                full_path.display()
            ));
        }

        let mut metadata_path = full_path.as_os_str().to_os_string();
        metadata_path.push(METADATA_SUFFIX);
        let metadata_path = PathBuf::from(metadata_path);

        if metadata_path.exists() {
            return Err(format!(
                "Метаданные уже существуют: {}",
                metadata_path.display()
            ));
        }

        let id = loop {
            let candidate = AssetId::generate();

            if !self.by_id.contains_key(&candidate) {
                break candidate;
            }
        };

        let metadata = AssetMetadata {
            version: METADATA_VERSION,
            id,
            kind,
            source: None,
            dependencies: Vec::new(),
        };

        let text = ron::ser::to_string_pretty(
            &metadata,
            ron::ser::PrettyConfig::default(),
        )
            .map_err(|e| e.to_string())?;

        fs::write(&metadata_path, text)
            .map_err(|e| format!(
                "Не удалось сохранить метаданные: {e}"
            ))?;

        self.by_path.insert(relative_path.to_path_buf(), id);

        self.by_id.insert(
            id,
            AssetRecord {
                metadata,
                path: relative_path.to_path_buf(),
            },
        );

        Ok(id)
    }

    /// Получает запись по AssetId.
    pub fn get(&self, id: AssetId) -> Option<&AssetRecord> {
        self.by_id.get(&id)
    }

    /// Получает ID по относительному пути.
    pub fn id_for_path(&self, path: &Path) -> Option<AssetId> {
        self.by_path.get(path).copied()
    }

    /// Удаляет ресурс из Registry и его sidecar metadata.
    pub fn remove_path(
        &mut self,
        content_dir: &Path,
        relative_path: &Path,
    ) -> Result<Option<AssetId>, String> {
        validate_relative_path(relative_path)?;

        let full_path = content_dir.join(relative_path);

        let mut metadata_path = full_path.as_os_str().to_os_string();
        metadata_path.push(METADATA_SUFFIX);
        let metadata_path = PathBuf::from(metadata_path);

        if metadata_path.exists() {
            fs::remove_file(&metadata_path).map_err(|e| {
                format!(
                    "Не удалось удалить metadata {}: {e}",
                    metadata_path.display()
                )
            })?;
        }

        let Some(id) = self.by_path.remove(relative_path) else {
            return Ok(None);
        };

        if let Some(record) = self.by_id.remove(&id) {
            for dependency in record.metadata.dependencies {
                if let Some(dependents) = self.dependents.get_mut(&dependency) {
                    dependents.remove(&id);

                    if dependents.is_empty() {
                        self.dependents.remove(&dependency);
                    }
                }
            }
        }

        Ok(Some(id))
    }


    /// Устанавливает исходный файл ресурса.
    fn set_source(
        &mut self,
        content_dir: &Path,
        id: AssetId,
        source: Option<PathBuf>,
    ) -> Result<(), String> {
        let record = self.by_id.get(&id)
            .ok_or_else(|| format!("AssetId {:?} не найден", id))?;

        let mut metadata = record.metadata.clone();
        metadata.source = source;

        let asset_path = content_dir.join(&record.path);
        let mut metadata_path = asset_path.as_os_str().to_os_string();
        metadata_path.push(METADATA_SUFFIX);

        let serialized = ron::ser::to_string_pretty(
            &metadata,
            ron::ser::PrettyConfig::default(),
        ).map_err(|e| e.to_string())?;

        fs::write(&metadata_path, serialized)
            .map_err(|e| format!(
                "Не удалось сохранить metadata: {e}"
            ))?;

        self.by_id.get_mut(&id).unwrap().metadata = metadata;

        Ok(())
    }

    /// Повторно импортирует исходный файл, сохраняя AssetId.
    pub fn reimport(
        &mut self,
        content_dir: &Path,
        id: AssetId,
    ) -> Result<(), String> {
        let record = self.by_id.get(&id)
            .ok_or_else(|| format!("AssetId {:?} не найден", id))?;

        let source = record.metadata.source.clone()
            .ok_or_else(|| format!(
                "Для ресурса {:?} не сохранён исходный файл",
                id
            ))?;

        if !source.is_file() {
            return Err(format!(
                "Исходный файл не найден: {}",
                source.display()
            ));
        }

        let target = content_dir.join(&record.path);

        // Сначала полностью читаем источник.
        // Ошибка чтения не затронет текущий ресурс.
        let bytes = fs::read(&source)
            .map_err(|e| format!(
                "Не удалось прочитать источник {}: {e}",
                source.display()
            ))?;

        let file_name = target.file_name()
            .and_then(|name| name.to_str())
            .ok_or("Некорректное имя целевого ресурса")?;

        let temp = target.with_file_name(format!(
            ".{file_name}.reimport.tmp"
        ));

        let backup = target.with_file_name(format!(
            ".{file_name}.reimport.bak"
        ));

        if temp.exists() || backup.exists() {
            return Err(
                "Обнаружены временные файлы предыдущего Reimport".into()
            );
        }

        fs::write(&temp, bytes)
            .map_err(|e| format!(
                "Не удалось записать временный файл: {e}"
            ))?;

        // Сохраняем оригинал до замены.
        if let Err(error) = fs::rename(&target, &backup) {
            let _ = fs::remove_file(&temp);
            return Err(format!(
                "Не удалось создать резервную копию ресурса: {error}"
            ));
        }

        if let Err(error) = fs::rename(&temp, &target) {
            let rollback = fs::rename(&backup, &target);
            let _ = fs::remove_file(&temp);

            if let Err(rollback_error) = rollback {
                return Err(format!(
                    "Reimport не выполнен: {error}. \
                     Не удалось восстановить оригинал: {rollback_error}"
                ));
            }

            return Err(format!(
                "Не удалось заменить ресурс: {error}"
            ));
        }

        if let Err(error) = fs::remove_file(&backup) {
            warn!(
                "Не удалось удалить резервную копию {}: {}",
                backup.display(),
                error
            );
        }

        info!("Asset reimported: {:?}", id);

        Ok(())
    }

    /// Получает абсолютный путь к ресурсу.
    pub fn resolve(
        &self,
        content_dir: &Path,
        id: AssetId,
    ) -> Option<PathBuf> {
        self.by_id
        .get(&id)
        .map(|record| content_dir.join(&record.path))
    }


    /// Обновляет зависимости ресурса и сохраняет их в sidecar metadata.
    pub fn update_dependencies(
        &mut self,
        id: AssetId,
        asset_path: &Path,
        dependencies: Vec<AssetId>,
    ) -> Result<(), String> {
        let record = self.by_id.get(&id)
            .ok_or_else(|| format!("AssetId {:?} не найден", id))?;

        let old_dependencies = record.metadata.dependencies.clone();
        let mut unique = std::collections::HashSet::new();

        for dependency in &dependencies {
            if !self.by_id.contains_key(dependency) {
                return Err(format!(
                    "Зависимость {:?} не найдена в Asset Registry",
                    dependency
                ));
            }

            if !unique.insert(*dependency) {
                return Err(format!(
                    "Повторяющаяся зависимость {:?}",
                    dependency
                ));
            }
        }

        if record.metadata.kind == AssetKind::Prefab {
            self.check_prefab_cycles(id, &dependencies)?;
        }

        let mut metadata = record.metadata.clone();
        metadata.dependencies = dependencies;

        let mut metadata_path = asset_path.as_os_str().to_os_string();
        metadata_path.push(METADATA_SUFFIX);
        let metadata_path = PathBuf::from(metadata_path);

        let serialized = ron::ser::to_string_pretty(
            &metadata,
            ron::ser::PrettyConfig::default(),
        ).map_err(|e| e.to_string())?;

        fs::write(&metadata_path, serialized)
            .map_err(|e| format!(
                "Не удалось обновить metadata {}: {e}",
                metadata_path.display()
            ))?;

        if let Some(record) = self.by_id.get_mut(&id) {
            record.metadata = metadata.clone();
        }
        
        self.replace_dependency_edges(
            id,
            &old_dependencies,
            &metadata.dependencies,
        );

        Ok(())
    }


    /// Полностью перестраивает обратный граф зависимостей.
    fn rebuild_dependency_index(&mut self) {
        self.dependents.clear();

        for (owner_id, record) in &self.by_id {
            for dependency_id in &record.metadata.dependencies {
                self.dependents
                    .entry(*dependency_id)
                    .or_default()
                    .insert(*owner_id);
            }
        }
    }

    /// Обновляет обратные связи одного ресурса.
    fn replace_dependency_edges(
        &mut self,
        owner: AssetId,
        old_dependencies: &[AssetId],
        new_dependencies: &[AssetId],
    ) {
        for dependency in old_dependencies {
            if let Some(dependents) = self.dependents.get_mut(dependency) {
                dependents.remove(&owner);

                if dependents.is_empty() {
                    self.dependents.remove(dependency);
                }
            }
        }

        for dependency in new_dependencies {
            self.dependents
                .entry(*dependency)
                .or_default()
                .insert(owner);
        }
    }

    /// Возвращает ресурсы, напрямую зависящие от указанного ресурса.
    pub fn direct_dependents(&self, id: AssetId) -> Vec<AssetId> {
        let mut result: Vec<_> = self.dependents
            .get(&id)
            .into_iter()
            .flat_map(|items| items.iter().copied())
            .collect();

        result.sort_by_key(|item| item.0);
        result
    }

    /// Возвращает все ресурсы, зависящие от указанного,
    /// включая транзитивные зависимости.
    pub fn all_dependents(&self, id: AssetId) -> Vec<AssetId> {
        let mut result = HashSet::new();
        let mut visited = HashSet::new();
        let mut stack = vec![id];

        while let Some(current) = stack.pop() {
            if !visited.insert(current) {
                continue;
            }

            if let Some(dependents) = self.dependents.get(&current) {
                for dependent in dependents {
                    if result.insert(*dependent) {
                        stack.push(*dependent);
                    }
                }
            }
        }

        let mut result: Vec<_> = result.into_iter().collect();
        result.sort_by_key(|item| item.0);
        result
    }

    /// Возвращает непосредственные зависимости ресурса.
    pub fn dependencies_of(&self, id: AssetId) -> Option<&[AssetId]> {
        self.by_id
        .get(&id)
        .map(|record| record.metadata.dependencies.as_slice())
    }

    /// Проверяет, есть ли у ресурса отсутствующие зависимости.
    pub fn missing_dependencies(&self, id: AssetId) -> Vec<AssetId> {
        let Some(record) = self.by_id.get(&id) else {
            return Vec::new();
        };

        record.metadata.dependencies
        .iter()
        .filter(|dependency| !self.by_id.contains_key(dependency))
        .copied()
        .collect()
    }


    /// Проверяет целостность всех зарегистрированных ресурсов.
    ///
    /// Проверяет отсутствующие зависимости и циклы Prefab.
    /// Ничего не изменяет в Registry.
    pub fn validate_integrity(&self) -> Vec<AssetDiagnostic> {
        let mut diagnostics = Vec::new();

        // Проверяем отсутствующие зависимости.
        for (id, record) in &self.by_id {
            for dependency in &record.metadata.dependencies {
                if !self.by_id.contains_key(dependency) {
                    diagnostics.push(AssetDiagnostic {
                        kind: AssetDiagnosticKind::MissingDependency,
                        asset: *id,
                        related: Some(*dependency),
                        message: format!(
                            "Ресурс {:?} ссылается на отсутствующий ресурс {:?}",
                            id,
                            dependency
                        ),
                    });
                }
            }
        }

        // Проверяем циклы среди Prefab.
        let mut states: HashMap<AssetId, u8> = HashMap::new();
        let mut reported = HashSet::new();

        for (id, record) in &self.by_id {
            if record.metadata.kind != AssetKind::Prefab {
                continue;
            }

            if states.get(id).copied().unwrap_or(0) == 0 {
                self.visit_prefab_cycles(
                    *id,
                    &mut states,
                    &mut reported,
                    &mut diagnostics,
                );
            }
        }

        diagnostics
    }

    /// DFS-проверка циклических зависимостей Prefab.
    fn visit_prefab_cycles(
        &self,
        current: AssetId,
        states: &mut HashMap<AssetId, u8>,
        reported: &mut HashSet<(AssetId, AssetId)>,
        diagnostics: &mut Vec<AssetDiagnostic>,
    ) {
        // 1 = посещается, 2 = полностью обработан.
        states.insert(current, 1);

        let dependencies = match self.by_id.get(&current) {
            Some(record) => record.metadata.dependencies.clone(),
            None => return,
        };

        for dependency in dependencies {
            let Some(record) = self.by_id.get(&dependency) else {
                continue;
            };

            if record.metadata.kind != AssetKind::Prefab {
                continue;
            }

            match states.get(&dependency).copied().unwrap_or(0) {
                1 => {
                    if reported.insert((current, dependency)) {
                        diagnostics.push(AssetDiagnostic {
                            kind: AssetDiagnosticKind::PrefabCycle,
                            asset: current,
                            related: Some(dependency),
                            message: format!(
                                "Циклическая зависимость Prefab: {:?} -> {:?}",
                                current,
                                dependency
                            ),
                        });
                    }
                }

                0 => {
                    self.visit_prefab_cycles(
                        dependency,
                        states,
                        reported,
                        diagnostics,
                    );
                }

                _ => {}
            }
        }

        states.insert(current, 2);
    }

    /// Проверяет, не создадут ли зависимости цикл Prefab.
    fn check_prefab_cycles(
        &self,
        owner: AssetId,
        dependencies: &[AssetId],
    ) -> Result<(), String> {
        let mut stack = dependencies.to_vec();
        let mut visited = std::collections::HashSet::new();

        while let Some(current) = stack.pop() {
            if current == owner {
                return Err(format!(
                    "Обнаружена циклическая зависимость Prefab: {:?}",
                    owner
                ));
            }

            if !visited.insert(current) {
                continue;
            }

            let Some(record) = self.by_id.get(&current) else {
                continue;
            };

            if record.metadata.kind != AssetKind::Prefab {
                continue;
            }

            stack.extend(record.metadata.dependencies.iter().copied());
        }

        Ok(())
    }

    /// Количество зарегистрированных ресурсов.
    pub fn len(&self) -> usize {
        self.by_id.len()
    }

    pub fn is_empty(&self) -> bool {
        self.by_id.is_empty()
    }
    
    /// Очищает реестр ресурсов.
    pub fn clear(&mut self) {
        self.by_id.clear();
        self.by_path.clear();
        self.dependents.clear();
    }

}


/// Единый доступ к файлам ресурсов проекта.
#[derive(Resource, Debug, Default)]
pub struct AssetStorage {
    content_dir: Option<PathBuf>,
}

impl AssetStorage {
    /// Устанавливает Content активного проекта.
    pub fn set_content_dir(&mut self, path: PathBuf) {
        self.content_dir = Some(path);
    }

    /// Отключает хранилище при закрытии проекта.
    pub fn clear(&mut self) {
        self.content_dir = None;
    }

    /// Возвращает безопасный абсолютный путь ресурса.
    pub fn resolve_path(
        &self,
        registry: &AssetRegistry,
        id: AssetId,
    ) -> Result<PathBuf, String> {
        let content_dir = self.content_dir.as_ref()
            .ok_or("Asset Storage: проект не открыт")?;

        let path = registry.resolve(content_dir, id)
            .ok_or_else(|| format!("AssetId {:?} не найден", id))?;

        let root = content_dir.canonicalize()
            .map_err(|e| format!("Не удалось определить Content: {e}"))?;

        let resolved = path.canonicalize()
            .map_err(|e| format!(
                "Файл ресурса не найден: {} ({e})",
                path.display()
            ))?;

        if !resolved.starts_with(&root) {
            return Err("Ресурс находится за пределами Content".into());
        }

        if !resolved.is_file() {
            return Err(format!("Ресурс не является файлом: {}", resolved.display()));
        }

        Ok(resolved)
    }

    /// Проверяет тип ресурса.
    pub fn check_kind(
        &self,
        registry: &AssetRegistry,
        id: AssetId,
        expected: AssetKind,
    ) -> Result<(), String> {
        let record = registry.get(id)
            .ok_or_else(|| format!("AssetId {:?} не найден", id))?;

        if record.metadata.kind != expected {
            return Err(format!(
                "Неверный тип ресурса: ожидался {:?}, получен {:?}",
                expected,
                record.metadata.kind
            ));
        }

        Ok(())
    }

    /// Читает ресурс как последовательность байтов.
    pub fn read_bytes(
        &self,
        registry: &AssetRegistry,
        id: AssetId,
    ) -> Result<Vec<u8>, String> {
        let path = self.resolve_path(registry, id)?;

        std::fs::read(&path)
        .map_err(|e| format!(
            "Не удалось прочитать ресурс {}: {e}",
            path.display()
        ))
    }

    /// Читает ресурс как последовательность байтов с проверкой типа.
    pub fn read_bytes_of_kind(
        &self,
        registry: &AssetRegistry,
        id: AssetId,
        expected: AssetKind,
    ) -> Result<Vec<u8>, String> {
        self.check_kind(registry, id, expected)?;
        self.read_bytes(registry, id)
    }

    /// Читает текстовый ресурс.
    pub fn read_text(
        &self,
        registry: &AssetRegistry,
        id: AssetId,
    ) -> Result<String, String> {
        let bytes = self.read_bytes(registry, id)?;

        String::from_utf8(bytes)
        .map_err(|e| format!("Ресурс не является UTF-8 текстом: {e}"))
    }

    /// Читает текстовый ресурс с проверкой типа.
    pub fn read_text_of_kind(
        &self,
        registry: &AssetRegistry,
        id: AssetId,
        expected: AssetKind,
    ) -> Result<String, String> {
        self.check_kind(registry, id, expected)?;
        self.read_text(registry, id)
    }

    /// Возвращает текущую папку ресурсов.
    pub fn content_dir(&self) -> Option<&Path> {
        self.content_dir.as_deref()
    }

    /// Возвращает корневую папку Assets или ошибку, если проект не открыт.
    fn require_content_dir(&self) -> Result<&Path, String> {
        self.content_dir
        .as_deref()
        .ok_or_else(|| "Asset Storage: проект не открыт".to_string())
    }

    /// Перестраивает реестр ресурсов активного проекта.
    pub fn rebuild(
        &self,
        registry: &mut AssetRegistry,
    ) -> Result<(), String> {
        let content_dir = self.require_content_dir()?;
        registry.rebuild(content_dir)
    }

    /// Импортирует внешний файл в Assets и регистрирует его.
    pub fn import_file(
        &self,
        registry: &mut AssetRegistry,
        source_path: &Path,
        kind: AssetKind,
    ) -> Result<AssetId, String> {
        let content_dir = self.require_content_dir()?;
        registry.import_file(content_dir, source_path, kind)
    }

    /// Повторно импортирует ресурс по его исходному файлу.
    pub fn reimport(
        &self,
        registry: &mut AssetRegistry,
        id: AssetId,
    ) -> Result<(), String> {
        let content_dir = self.require_content_dir()?;
        registry.reimport(content_dir, id)
    }

    /// Регистрирует уже существующий файл внутри Assets.
    pub fn register(
        &self,
        registry: &mut AssetRegistry,
        relative_path: &Path,
        kind: AssetKind,
    ) -> Result<AssetId, String> {
        let content_dir = self.require_content_dir()?;
        registry.register(content_dir, relative_path, kind)
    }

    /// Импортирует файл, который уже находится внутри Assets.
    pub fn import(
        &self,
        registry: &mut AssetRegistry,
        relative_path: &Path,
        kind: AssetKind,
    ) -> Result<AssetId, String> {
        let content_dir = self.require_content_dir()?;
        registry.import(content_dir, relative_path, kind)
    }

    /// Обновляет зависимости ресурса без передачи абсолютного пути.
    pub fn update_dependencies(
        &self,
        registry: &mut AssetRegistry,
        id: AssetId,
        dependencies: Vec<AssetId>,
    ) -> Result<(), String> {
        let asset_path = self.resolve_path(registry, id)?;

        registry.update_dependencies(
            id,
            &asset_path,
            dependencies,
        )
    }
    
}

/// Запрещаем абсолютные пути и выход за пределы Content.
fn validate_relative_path(path: &Path) -> Result<(), String> {
    if path.as_os_str().is_empty() {
        return Err("Путь ресурса пуст".into());
    }

    for component in path.components() {
        if !matches!(component, Component::Normal(_)) {
            return Err(format!(
                "Недопустимый путь ресурса: {}",
                path.display()
            ));
        }
    }

    Ok(())
}


/// Определяет тип импортируемого ресурса по расширению файла.
pub fn detect_asset_kind(path: &Path) -> AssetKind {
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    match extension.as_str() {
        "obj" | "fbx" | "gltf" | "glb" => AssetKind::Mesh,
        "png" | "jpg" | "jpeg" | "tga" | "ktx2" => AssetKind::Texture,
        "mmat" => AssetKind::MaterialGraph,
        "mmi" => AssetKind::MaterialInstance,
        "prefab" => AssetKind::Prefab,
        "wav" | "ogg" | "mp3" => AssetKind::Audio,
        "anim" => AssetKind::Animation,
        _ => AssetKind::Other,
    }
}

