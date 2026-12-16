
use bevy::prelude::World;
use std::path::PathBuf;

use crate::engine::world_io::ProjectManager;

use super::{
    clear_scene_objects,
    load_dynamic_scene_into_world,
    replace_dynamic_scene_in_world,
    save_dynamic_scene,
};

/// Возвращает путь к файлу сцены активного мира.
fn active_scene_path(
    projects: &ProjectManager,
) -> Result<PathBuf, String> {
    let project = projects
        .current()
        .ok_or("Нет открытого проекта")?;

    let world = project
        .active_world
        .as_ref()
        .ok_or("Нет активного мира")?;

    Ok(project.paths.scene_file(&world.name))
}

/// Сохраняет ECS-сцену активного мира.
pub fn save_active_scene(
    world: &World,
    projects: &ProjectManager,
) -> Result<(), String> {
    let path = active_scene_path(projects)?;
    save_dynamic_scene(world, &path)
}

/// Загружает ECS-сцену активного мира.
///
/// Если файл сцены отсутствует, активный мир считается пустым.
/// Служебные Entity редактора не удаляются.
pub fn load_active_scene(
    world: &mut World,
    projects: &ProjectManager,
) -> Result<Vec<bevy::prelude::Entity>, String> {
    let path = active_scene_path(projects)?;

    if !path.is_file() {
        clear_scene_objects(world);
        return Ok(Vec::new());
    }

    replace_dynamic_scene_in_world(world, &path)
}

/// Закрывает ECS-сцену, удаляя только её объекты.
pub fn close_active_scene(world: &mut World) -> usize {
    clear_scene_objects(world)
}

/// Добавляет содержимое файла сцены к существующему World,
/// не удаляя уже находящиеся в нём объекты.
pub fn append_active_scene(
    world: &mut World,
    projects: &ProjectManager,
) -> Result<Vec<bevy::prelude::Entity>, String> {
    let path = active_scene_path(projects)?;

    if !path.is_file() {
        return Err(format!(
            "Файл сцены не найден: {}",
            path.display()
        ));
    }

    load_dynamic_scene_into_world(world, &path)
}


/// Переключает активный мир.
///
/// 1. Сохраняет текущую сцену.
/// 2. Открывает манифест нового мира.
/// 3. Загружает сцену нового мира.
/// 4. При ошибке загрузки возвращает прежний активный мир.
pub fn switch_active_world(
    world: &mut World,
    projects: &mut ProjectManager,
    next_world_name: &str,
) -> Result<Vec<bevy::prelude::Entity>, String> {
    let previous_world_name = projects
        .current()
        .and_then(|project| project.active_world.as_ref())
        .map(|world| world.name.clone())
        .ok_or("Нет активного мира")?;

    // Сохраняем текущий мир до переключения.
    save_active_scene(world, projects)?;

    // Открываем манифест нового мира.
    projects.open_world(next_world_name)?;

    // Загружаем его ECS-сцену.
    match load_active_scene(world, projects) {
        Ok(entities) => Ok(entities),

        Err(load_error) => {
            // Возвращаем прежний активный мир.
            let restore_result =
                projects.open_world(&previous_world_name);

            match restore_result {
                Ok(()) => Err(format!(
                    "Не удалось загрузить мир '{}': {}. \
                     Возвращён предыдущий мир '{}'.",
                    next_world_name,
                    load_error,
                    previous_world_name,
                )),

                Err(load_error) => {
                    // Возвращаем прежний мир и его ECS-сцену.
                    let restore_result = projects
                        .open_world(&previous_world_name)
                        .and_then(|_| {
                            load_active_scene(world, projects).map(|_| ())
                        });

                    match restore_result {
                        Ok(()) => Err(format!(
                            "Не удалось загрузить мир '{}': {}. \
                             Предыдущий мир '{}' и его сцена восстановлены.",
                            next_world_name,
                            load_error,
                            previous_world_name,
                        )),

                        Err(restore_error) => Err(format!(
                            "Не удалось загрузить мир '{}': {}. \
                             Также не удалось восстановить предыдущий \
                             мир '{}': {}",
                            next_world_name,
                            load_error,
                            previous_world_name,
                            restore_error,
                        )),
                    }
                }
            }
        }
    }
}


/// Создаёт новый мир и переключает на него ECS-сцену.
///
/// Если сейчас открыт другой мир, его сцена сначала сохраняется.
/// После успешного создания нового мира старые SceneObject удаляются.
/// Новый мир начинается с пустой сцены.
pub fn create_and_switch_world(
    world: &mut World,
    projects: &mut ProjectManager,
    world_name: &str,
) -> Result<(), String> {
    // Сохраняем предыдущую сцену, если активный мир существует.
    let has_active_world = projects
        .current()
        .and_then(|project| project.active_world.as_ref())
        .is_some();

    if has_active_world {
        save_active_scene(world, projects)?;
    }

    // Создаём новый мир.
    // ProjectManager самостоятельно назначает его активным.
    projects.create_world(world_name)?;

    // Новый мир пока не содержит объектов.
    clear_scene_objects(world);

    Ok(())
}
