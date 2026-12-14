
use bevy::prelude::*;
use bevy::ecs::entity::EntityHashMap;
use bevy::ecs::reflect::AppTypeRegistry;
use bevy::world_serialization::{
    DynamicWorld,
    DynamicWorldBuilder,
    DynamicWorldRoot,
};
use bevy::world_serialization::serde::WorldDeserializer;
use serde::de::DeserializeSeed;
use std::fs;
use std::path::Path;

use super::SceneObject;

/// Сериализует только объекты сохраняемой сцены.
pub fn serialize_scene_world(world: &World) -> Result<String, String> {
    let entities: Vec<Entity> = world
        .iter_entities()
        .filter(|entity| entity.contains::<SceneObject>())
        .map(|entity| entity.id())
        .collect();

    let type_registry = world.resource::<AppTypeRegistry>().read();

    let dynamic_world = DynamicWorldBuilder::from_world(
        world,
        &type_registry,
    )
        .deny_all_resources()
        .extract_entities(entities.into_iter())
        .remove_empty_entities()
        .build();

    dynamic_world
    .serialize(&type_registry)
    .map_err(|error| {
        format!("Ошибка сериализации ECS-сцены: {error}")
    })
}

/// Сохраняет ECS-сцену в RON.
pub fn save_dynamic_scene(
    world: &World,
    path: &Path,
) -> Result<(), String> {
    let serialized = serialize_scene_world(world)?;

    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| {
                format!("Не удалось создать папку сцены: {error}")
            })?;
    }

    let temporary_path = path.with_extension("scn.ron.tmp");

    fs::write(&temporary_path, serialized)
        .map_err(|error| {
            format!("Не удалось записать ECS-сцену: {error}")
        })?;

    fs::rename(&temporary_path, path)
        .map_err(|error| {
            format!("Не удалось заменить файл ECS-сцены: {error}")
        })?;

    Ok(())
}

/// Загружает ECS-сцену непосредственно из файла проекта.
///
/// Восстанавливает все зарегистрированные Reflect-компоненты.
/// Возвращает Entity загруженных объектов.
///
/// Важно: существующие объекты мира не удаляются.
pub fn load_dynamic_scene_into_world(
    world: &mut World,
    path: &Path,
) -> Result<Vec<Entity>, String> {
    let serialized = fs::read_to_string(path)
        .map_err(|error| {
            format!(
                "Не удалось прочитать сцену {}: {error}",
                path.display()
            )
        })?;

    // Клонируем реестр, чтобы не удерживать заимствование World.
    let app_type_registry =
        world.resource::<AppTypeRegistry>().clone();

    let type_registry = app_type_registry.read();

    // AssetServer нужен для восстановления Asset Handle.
    let mut asset_server =
        world.resource::<AssetServer>().clone();

    let mut deserializer = ron::Deserializer::from_str(&serialized)
        .map_err(|error| {
            format!("Ошибка разбора RON-сцены: {error}")
        })?;

    let dynamic_world = WorldDeserializer {
        type_registry: &type_registry,
        load_from_path: &mut asset_server,
    }
        .deserialize(&mut deserializer)
        .map_err(|error| {
            format!("Ошибка десериализации ECS-сцены: {error}")
        })?;

    let mut entity_map = EntityHashMap::new();

    dynamic_world
        .write_to_world_with(
            world,
            &mut entity_map,
            &type_registry,
        )
        .map_err(|error| {
            format!("Ошибка восстановления ECS-сцены: {error}")
        })?;

    Ok(entity_map.values().copied().collect())
}

/// Запрашивает асинхронную загрузку через AssetServer.
///
/// Путь относительно Assets.
pub fn spawn_dynamic_scene(
    commands: &mut Commands,
    asset_server: &AssetServer,
    asset_path: impl Into<String>,
) -> Entity {
    let handle = asset_server.load::<DynamicWorld>(asset_path.into());

    commands
    .spawn(DynamicWorldRoot(handle))
    .id()
}

/// Удаляет только Entity, принадлежащие сохраняемой сцене.
///
/// Камеры редактора, источники света и служебные Entity
/// без компонента SceneObject остаются нетронутыми.
///
/// Возвращает количество удалённых объектов.
pub fn clear_scene_objects(world: &mut World) -> usize {
    let entities: Vec<Entity> = world
        .iter_entities()
        .filter(|entity| entity.contains::<SceneObject>())
        .map(|entity| entity.id())
        .collect();

    let mut removed = 0;

    for entity in entities {
        if world.despawn(entity) {
            removed += 1;
        }
    }

    removed
}

/// Полностью заменяет объекты текущей сцены объектами из файла.
///
/// Сначала выполняется чтение и десериализация.
/// При ошибке чтения или разбора старая сцена сохраняется.
///
/// Важно: ошибка непосредственно при записи компонентов в World
/// может привести к частичной замене сцены.
pub fn replace_dynamic_scene_in_world(
    world: &mut World,
    path: &Path,
) -> Result<Vec<Entity>, String> {
    // 1. Читаем файл до изменения текущего World.
    let serialized = fs::read_to_string(path)
        .map_err(|error| {
            format!(
                "Не удалось прочитать сцену {}: {error}",
                path.display()
            )
        })?;

    // 2. Подготавливаем данные новой сцены.
    let app_type_registry =
        world.resource::<AppTypeRegistry>().clone();

    let type_registry = app_type_registry.read();

    let mut asset_server =
        world.resource::<AssetServer>().clone();

    let mut deserializer = ron::Deserializer::from_str(&serialized)
        .map_err(|error| {
            format!("Ошибка разбора RON-сцены: {error}")
        })?;

    let dynamic_world = WorldDeserializer {
        type_registry: &type_registry,
        load_from_path: &mut asset_server,
    }
        .deserialize(&mut deserializer)
        .map_err(|error| {
            format!("Ошибка десериализации ECS-сцены: {error}")
        })?;

    // 3. Только теперь удаляем старые игровые объекты.
    clear_scene_objects(world);

    // 4. Восстанавливаем новую сцену.
    let mut entity_map = EntityHashMap::new();

    dynamic_world
        .write_to_world_with(
            world,
            &mut entity_map,
            &type_registry,
        )
        .map_err(|error| {
            format!("Ошибка восстановления ECS-сцены: {error}")
        })?;

    Ok(entity_map.values().copied().collect())
}

