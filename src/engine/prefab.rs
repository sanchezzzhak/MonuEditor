
use crate::engine::assets::AssetId;
use bevy::prelude::Component;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::Path;
use crate::engine::assets::{AssetKind, AssetRegistry, AssetStorage};

/// Версия формата Prefab.
pub const PREFAB_FORMAT_VERSION: u32 = 1;

/// Описание Prefab.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrefabDocument {
    pub version: u32,
    pub name: String,
    pub entities: Vec<PrefabEntity>,
}

/// Объект внутри Prefab.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrefabEntity {
    /// Уникален только внутри одного Prefab.
    pub local_id: u32,

    /// Локальный родитель. None означает корневой объект.
    pub parent: Option<u32>,

    pub name: String,

    #[serde(default)]
    pub transform: PrefabTransform,

    #[serde(default)]
    pub hidden: bool,

    pub kind: PrefabEntityKind,
}

/// Transform в формате, независимом от Bevy Entity.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrefabTransform {
    pub translation: [f32; 3],
    pub rotation: [f32; 4],
    pub scale: [f32; 3],
}

impl Default for PrefabTransform {
    fn default() -> Self {
        Self {
            translation: [0.0; 3],
            rotation: [0.0, 0.0, 0.0, 1.0],
            scale: [1.0; 3],
        }
    }
}

/// Поддерживаемые типы объектов Prefab.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum PrefabEntityKind {
    Empty,

    Cube {
        size: [f32; 3],
    },

    Plane {
        size: f32,
    },

    GltfMesh {
        asset_id: AssetId,
        #[serde(default)]
        scene_index: usize,
    },

    /// Ссылка на другой Prefab.
    NestedPrefab {
        asset_id: AssetId,
    },
}

/// Информация об объекте, принадлежащем экземпляру Prefab.
///
/// instance_id общий для всех объектов одного размещённого экземпляра.
/// source_prefab указывает на Prefab, в котором определён local_id.
/// nested_path содержит local_id вложенных Prefab по пути от корня.
#[derive(Component, Debug, Clone)]
pub struct PrefabEntityTag {
    pub instance_id: u64,
    pub source_prefab: AssetId,
    pub local_id: u32,
    pub nested_path: Vec<u32>,
}

impl PrefabDocument {
    /// Проверяет структуру и уникальность локальных ID.
    pub fn validate(&self) -> Result<(), String> {
        if self.version != PREFAB_FORMAT_VERSION {
            return Err(format!(
                "Неподдерживаемая версия Prefab: {}",
                self.version
            ));
        }

        if self.name.trim().is_empty() {
            return Err("Имя Prefab не может быть пустым".into());
        }

        if self.entities.is_empty() {
            return Err("Prefab не содержит объектов".into());
        }

        let mut ids = HashSet::new();

        for entity in &self.entities {
            if !ids.insert(entity.local_id) {
                return Err(format!(
                    "Повторяющийся local_id: {}",
                    entity.local_id
                ));
            }
        }

        let roots = self.entities
            .iter()
            .filter(|entity| entity.parent.is_none())
            .count();

        if roots != 1 {
            return Err(format!(
                "Prefab должен иметь один корневой объект, найдено: {roots}"
            ));
        }

        for entity in &self.entities {
            if let Some(parent) = entity.parent {
                if parent == entity.local_id {
                    return Err(format!(
                        "Объект {} не может быть родителем самому себе",
                        entity.local_id
                    ));
                }

                if !ids.contains(&parent) {
                    return Err(format!(
                        "Родитель {} объекта {} не найден",
                        parent,
                        entity.local_id
                    ));
                }
            }
        }

        // Проверяем циклы в иерархии Entity.
        for entity in &self.entities {
            let mut visited = HashSet::new();
            let mut current = Some(entity.local_id);

            while let Some(id) = current {
                if !visited.insert(id) {
                    return Err(format!(
                        "Обнаружен цикл иерархии около local_id {id}"
                    ));
                }

                current = self.entities
                    .iter()
                    .find(|item| item.local_id == id)
                    .and_then(|item| item.parent);
            }
        }

        Ok(())
    }

    /// Возвращает уникальные зависимости Prefab.
    pub fn dependencies(&self) -> Vec<AssetId> {
        let mut result = Vec::new();
        let mut unique = HashSet::new();

        for entity in &self.entities {
            let id = match &entity.kind {
                PrefabEntityKind::GltfMesh { asset_id, .. } => {
                    Some(*asset_id)
                }
                PrefabEntityKind::NestedPrefab { asset_id } => {
                    Some(*asset_id)
                }
                _ => None,
            };

            if let Some(id) = id {
                if unique.insert(id) {
                    result.push(id);
                }
            }
        }

        result
    }

    /// Сохраняет Prefab в RON.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        self.validate()?;

        let text = ron::ser::to_string_pretty(
            self,
            ron::ser::PrettyConfig::default(),
        )
            .map_err(|e| format!("Ошибка сериализации Prefab: {e}"))?;

        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!(
                    "Не удалось создать папку Prefab: {e}"
                ))?;
        }

        fs::write(path, text)
        .map_err(|e| format!(
            "Не удалось сохранить Prefab {}: {e}",
            path.display()
        ))
    }

    /// Загружает и проверяет Prefab из RON.
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = fs::read_to_string(path)
            .map_err(|e| format!(
                "Не удалось прочитать Prefab {}: {e}",
                path.display()
            ))?;

        let document: Self = ron::from_str(&text)
            .map_err(|e| format!(
                "Ошибка чтения Prefab {}: {e}",
                path.display()
            ))?;

        document.validate()?;

        Ok(document)
    }


    /// Загружает Prefab по постоянному AssetId.
    pub fn load_asset(
        storage: &AssetStorage,
        registry: &AssetRegistry,
        id: AssetId,
    ) -> Result<Self, String> {
        let text = storage.read_text_of_kind(
            registry,
            id,
            AssetKind::Prefab,
        )?;

        let document: Self = ron::from_str(&text)
            .map_err(|e| format!("Ошибка чтения Prefab: {e}"))?;

        document.validate()?;
        Self::validate_dependencies(&document, registry)?;

        Ok(document)
    }

    /// Сохраняет Prefab и обновляет зависимости в Asset Registry.
    pub fn save_asset(
        &self,
        storage: &AssetStorage,
        registry: &mut AssetRegistry,
        id: AssetId,
    ) -> Result<(), String> {
        self.validate()?;
        Self::validate_dependencies(self, registry)?;

        let path = storage.resolve_path(registry, id)?;

        let text = ron::ser::to_string_pretty(
            self,
            ron::ser::PrettyConfig::default(),
        ).map_err(|e| format!("Ошибка сериализации Prefab: {e}"))?;

        fs::write(&path, text)
            .map_err(|e| format!("Ошибка сохранения Prefab: {e}"))?;

        registry.update_dependencies(
            id,
            &path,
            self.dependencies(),
        )?;

        Ok(())
    }

    /// Проверяет существование и типы всех ссылок Prefab.
    fn validate_dependencies(
        document: &Self,
        registry: &AssetRegistry,
    ) -> Result<(), String> {
        for entity in &document.entities {
            match &entity.kind {
                PrefabEntityKind::GltfMesh { asset_id, .. } => {
                    let record = registry.get(*asset_id)
                        .ok_or_else(|| format!(
                            "Mesh {:?} не найден",
                            asset_id
                        ))?;

                    if record.metadata.kind != AssetKind::Mesh {
                        return Err(format!(
                            "Ожидался Mesh, получен {:?}",
                            record.metadata.kind
                        ));
                    }
                }

                PrefabEntityKind::NestedPrefab { asset_id } => {
                    let record = registry.get(*asset_id)
                        .ok_or_else(|| format!(
                            "Вложенный Prefab {:?} не найден",
                            asset_id
                        ))?;

                    if record.metadata.kind != AssetKind::Prefab {
                        return Err(format!(
                            "Ожидался Prefab, получен {:?}",
                            record.metadata.kind
                        ));
                    }
                }

                _ => {}
            }
        }

        Ok(())
    }

}
