
use bevy::prelude::{Entity, World};
use std::path::PathBuf;

use crate::engine::world_io::ProjectManager;

use super::{
    clear_scene_objects,
    create_and_switch_world,
    load_active_scene,
    save_active_scene,
    switch_active_world,
};
use super::SceneDirtyState;

/// Единая точка управления проектом и активной ECS-сценой.
///
/// Создаётся из World и самостоятельно управляет ProjectManager.
pub struct ProjectSession<'w> {
    world: &'w mut World,
}

impl<'w> ProjectSession<'w> {
    pub fn new(world: &'w mut World) -> Self {
        Self { world }
    }

    /// Выполняет операцию с ProjectManager.
    ///
    /// Ресурс временно извлекается из World и обязательно
    /// возвращается обратно независимо от результата операции.
    fn with_manager<T>(
        &mut self,
        operation: impl FnOnce(
            &mut World,
            &mut ProjectManager,
        ) -> Result<T, String>,
    ) -> Result<T, String> {
        let mut projects = self
            .world
            .remove_resource::<ProjectManager>()
            .ok_or("ProjectManager не зарегистрирован")?;

        let result = operation(self.world, &mut projects);

        self.world.insert_resource(projects);

        result
    }

    /// Создаёт новый проект.
    pub fn create_project(
        &mut self,
        root: impl Into<PathBuf>,
        name: impl Into<String>,
    ) -> Result<(), String> {
        let root = root.into();
        let name = name.into();

        self.with_manager(move |world, projects| {
            projects.create_project(root, name)?;
            clear_scene_objects(world);
            world.resource_mut::<SceneDirtyState>().reset();
            Ok(())
        })
    }

    /// Открывает проект и загружает его активную сцену.
    pub fn open_project(
        &mut self,
        root: impl Into<PathBuf>,
    ) -> Result<Vec<Entity>, String> {
        let root = root.into();

        self.with_manager(move |world, projects| {
            let previous = projects.clone();

            projects.open_project(root)?;

            match load_active_scene(world, projects) {
                Ok(entities) => {
                    world.resource_mut::<SceneDirtyState>().reset();
                    Ok(entities)
                }
                Err(error) => {
                    *projects = previous;
                    Err(error)
                }
            }
        })
    }

    /// Сохраняет сцену, мир и манифест проекта.
    pub fn save(&mut self) -> Result<(), String> {
        self.with_manager(|world, projects| {
            save_active_scene(world, projects)?;
            projects.save_world()?;
            projects.save_project()?;

            world.resource_mut::<SceneDirtyState>().mark_saved();

            Ok(())
        })
    }

    /// Создаёт новый мир и переключается на него.
    pub fn create_world(
        &mut self,
        name: &str,
    ) -> Result<(), String> {
        self.with_manager(move |world, projects| {
            create_and_switch_world(world, projects, &name)?;

            world.resource_mut::<SceneDirtyState>().reset();

            Ok(())
        })
    }

    /// Переключается на существующий мир.
    pub fn switch_world(
        &mut self,
        name: &str,
    ) -> Result<Vec<Entity>, String> {
        self.with_manager(move |world, projects| {
            let entities = switch_active_world(world, projects, &name)?;

            world.resource_mut::<SceneDirtyState>().reset();

            Ok(entities)
        })
    }

    /// Закрывает проект после сохранения.
    pub fn close_project(&mut self) -> Result<(), String> {
        self.with_manager(|world, projects| {
            if projects.is_open() {
                save_active_scene(world, projects)?;
                projects.save_world()?;
                projects.save_project()?;
            }

            clear_scene_objects(world);
            world.resource_mut::<SceneDirtyState>().reset();
            projects.close_project();

            Ok(())
        })
    }

    /// Возвращает количество удалённых объектов сцены.
    pub fn clear_scene(&mut self) -> usize {
        clear_scene_objects(self.world)
    }
}
