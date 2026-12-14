
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::Path;

use super::{SceneObject, SceneObjectId};

/// Версия формата файла сцены.
pub const SCENE_FORMAT_VERSION: u32 = 1;

/// Сериализуемые данные одного объекта.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SceneObjectData {
    pub id: SceneObjectId,

    #[serde(default)]
    pub name: String,

    #[serde(default = "default_translation")]
    pub translation: [f32; 3],

    #[serde(default = "default_rotation")]
    pub rotation: [f32; 4],

    #[serde(default = "default_scale")]
    pub scale: [f32; 3],
}

fn default_translation() -> [f32; 3] {
    [0.0, 0.0, 0.0]
}

fn default_rotation() -> [f32; 4] {
    [0.0, 0.0, 0.0, 1.0]
}

fn default_scale() -> [f32; 3] {
    [1.0, 1.0, 1.0]
}

impl SceneObjectData {
    fn from_entity(entity: EntityRef<'_>) -> Option<Self> {
        let id = *entity.get::<SceneObjectId>()?;

        let name = entity
            .get::<Name>()
            .map(|name| name.as_str().to_owned())
            .unwrap_or_default();

        let transform = entity
            .get::<Transform>()
            .cloned()
            .unwrap_or_default();

        Some(Self {
            id,
            name,
            translation: transform.translation.to_array(),
            rotation: transform.rotation.to_array(),
            scale: transform.scale.to_array(),
        })
    }

    fn spawn(&self, world: &mut World) -> Entity {
        let mut entity = world.spawn((
            SceneObject,
            self.id,
            Transform {
                translation: Vec3::from_array(self.translation),
                rotation: Quat::from_array(self.rotation),
                scale: Vec3::from_array(self.scale),
            },
        ));

        if !self.name.is_empty() {
            entity.insert(Name::new(self.name.clone()));
        }

        entity.id()
    }
}

/// Документ сцены Monu.
///
/// Содержит данные объектов, которые можно сохранить
/// независимо от внутреннего Bevy Entity.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SceneDocument {
    pub format_version: u32,

    pub name: String,

    #[serde(default)]
    pub objects: Vec<SceneObjectData>,
}

impl SceneDocument {
    /// Создаёт пустой документ.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            format_version: SCENE_FORMAT_VERSION,
            name: name.into(),
            objects: Vec::new(),
        }
    }

    /// Собирает данные объектов из ECS World.
    pub fn capture(
        world: &World,
        name: impl Into<String>,
    ) -> Self {
        let objects = world
            .iter_entities()
            .filter(|entity| entity.contains::<SceneObject>())
            .filter_map(SceneObjectData::from_entity)
            .collect();

        Self {
            format_version: SCENE_FORMAT_VERSION,
            name: name.into(),
            objects,
        }
    }

    /// Проверяет документ перед загрузкой.
    pub fn validate(&self) -> Result<(), String> {
        if self.format_version != SCENE_FORMAT_VERSION {
            return Err(format!(
                "Неподдерживаемая версия сцены: {}. Поддерживается: {}",
                self.format_version,
                SCENE_FORMAT_VERSION
            ));
        }

        let mut ids = HashSet::new();

        for object in &self.objects {
            if !ids.insert(object.id) {
                return Err(format!(
                    "Повторяющийся SceneObjectId: {:?}",
                    object.id
                ));
            }

            if object.translation.iter().any(|v| !v.is_finite())
                || object.rotation.iter().any(|v| !v.is_finite())
                || object.scale.iter().any(|v| !v.is_finite())
            {
                return Err(format!(
                    "Объект {:?} содержит некорректный Transform",
                    object.id
                ));
            }

            let rotation = Quat::from_array(object.rotation);

            if rotation.length_squared() < 0.000001 {
                return Err(format!(
                    "Объект {:?} имеет нулевое вращение",
                    object.id
                ));
            }
        }

        Ok(())
    }

    /// Добавляет объекты документа в ECS World.
    ///
    /// Существующие сущности не удаляются.
    /// Перед загрузкой новой сцены вызывающий код должен
    /// самостоятельно очистить старую сцену.
    pub fn spawn_into(
        &self,
        world: &mut World,
    ) -> Result<Vec<Entity>, String> {
        self.validate()?;

        let mut spawned = Vec::with_capacity(self.objects.len());

        for object in &self.objects {
            spawned.push(object.spawn(world));
        }

        Ok(spawned)
    }

    /// Сохраняет документ в RON.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        self.validate()?;

        let text = ron::ser::to_string_pretty(
            self,
            ron::ser::PrettyConfig::default(),
        )
            .map_err(|e| format!("Ошибка сериализации сцены: {e}"))?;

        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Ошибка создания папки сцены: {e}"))?;
        }

        let temporary_path = path.with_extension("ron.tmp");

        fs::write(&temporary_path, text)
            .map_err(|e| format!("Ошибка записи сцены: {e}"))?;

        fs::rename(&temporary_path, path)
            .map_err(|e| format!("Ошибка замены файла сцены: {e}"))?;

        Ok(())
    }

    /// Загружает документ из RON.
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = fs::read_to_string(path)
            .map_err(|e| format!(
                "Не удалось прочитать сцену {}: {e}",
                path.display()
            ))?;

        let document: Self = ron::from_str(&text)
            .map_err(|e| format!("Ошибка формата сцены: {e}"))?;

        document.validate()?;

        Ok(document)
    }
}
