
use bevy::prelude::*;
use bevy::ecs::reflect::AppTypeRegistry;
use bevy::world_serialization::{
    DynamicWorld,
    DynamicWorldBuilder,
    DynamicWorldRoot,
};
use std::fs;
use std::path::Path;

use super::SceneObject;

/// Создаёт RON-представление ECS-компонентов объектов сцены.
///
/// Извлекаются только сущности с SceneObject.
/// Служебные ресурсы мира не сохраняются.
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

/// Сохраняет ECS-сцену в RON-файл.
///
/// Для последующей загрузки через Bevy используй расширение .scn.ron.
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

/// Запрашивает загрузку ECS-сцены.
///
/// asset_path — путь относительно папки assets.
/// Возвращает Entity корневого объекта загружаемой сцены.
///
/// Загрузка происходит асинхронно.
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
