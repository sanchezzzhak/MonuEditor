use bevy::prelude::Resource;
use std::fs;
use std::path::{Component, Path, PathBuf};

use super::{
    manifest::{
        ProjectManifest,
        WorldManifest,
        PROJECT_FORMAT_VERSION,
        WORLD_FORMAT_VERSION,
    },
    paths::ProjectPaths,
};

/// Открытый проект.
#[derive(Debug, Clone)]
pub struct OpenedProject {
    pub manifest: ProjectManifest,
    pub paths: ProjectPaths,
    pub active_world: Option<WorldManifest>,
}

/// Управление жизненным циклом проекта.
#[derive(Resource, Debug, Default, Clone)]
pub struct ProjectManager {
    current: Option<OpenedProject>,
}

impl ProjectManager {
    pub fn current(&self) -> Option<&OpenedProject> {
        self.current.as_ref()
    }

    pub fn is_open(&self) -> bool {
        self.current.is_some()
    }

    pub fn close_project(&mut self) {
        self.current = None;
    }

    /// Создаёт новый проект и стандартный Main_World.
    pub fn create_project(
        &mut self,
        root: impl Into<PathBuf>,
        name: impl Into<String>,
    ) -> Result<(), String> {
        let root = root.into();
        let name = name.into();

        if name.trim().is_empty() {
            return Err("Название проекта не может быть пустым".into());
        }

        if root.join("project.monu").exists() {
            return Err(format!(
                "Проект уже существует: {}",
                root.display()
            ));
        }

        let manifest = ProjectManifest {
            name,
            ..Default::default()
        };

        validate_relative_path(&manifest.worlds_dir)?;
        validate_relative_path(&manifest.assets_dir)?;
        validate_relative_path(&manifest.settings_dir)?;
        validate_name(&manifest.default_world)?;

        let paths = ProjectPaths::from_manifest(&root, &manifest);

        fs::create_dir_all(paths.root())
            .map_err(|e| format!("Не удалось создать папку проекта: {e}"))?;

        fs::create_dir_all(paths.worlds_dir())
            .map_err(|e| format!("Не удалось создать Worlds: {e}"))?;

        fs::create_dir_all(paths.assets_dir())
            .map_err(|e| format!("Не удалось создать Assets: {e}"))?;

        fs::create_dir_all(paths.settings_dir())
            .map_err(|e| format!("Не удалось создать Settings: {e}"))?;

        let world = WorldManifest::new(&manifest.default_world);
        create_world_files(&paths, &world)?;

        write_ron(&paths.project_manifest(), &manifest)?;

        self.current = Some(OpenedProject {
            manifest,
            paths,
            active_world: Some(world),
        });

        Ok(())
    }

    /// Открывает существующий проект.
    pub fn open_project(
        &mut self,
        root: impl Into<PathBuf>,
    ) -> Result<(), String> {
        let root = root.into();
        let manifest_path = root.join("project.monu");

        if !manifest_path.is_file() {
            return Err(format!(
                "Файл проекта не найден: {}",
                manifest_path.display()
            ));
        }

        let text = fs::read_to_string(&manifest_path)
            .map_err(|e| format!("Не удалось прочитать project.monu: {e}"))?;

        let manifest: ProjectManifest = ron::from_str(&text)
            .map_err(|e| format!("Ошибка project.monu: {e}"))?;

        if manifest.format_version != PROJECT_FORMAT_VERSION {
            return Err(format!(
                "Неподдерживаемая версия проекта: {}. Поддерживается: {}",
                manifest.format_version,
                PROJECT_FORMAT_VERSION
            ));
        }

        validate_relative_path(&manifest.worlds_dir)?;
        validate_relative_path(&manifest.assets_dir)?;
        validate_relative_path(&manifest.settings_dir)?;
        validate_name(&manifest.default_world)?;

        let paths = ProjectPaths::from_manifest(&root, &manifest);

        if !paths.worlds_dir().is_dir() {
            return Err(format!(
                "Папка Worlds не найдена: {}",
                paths.worlds_dir().display()
            ));
        }

        if !paths.assets_dir().is_dir() {
            return Err(format!(
                "Папка Assets не найдена: {}",
                paths.assets_dir().display()
            ));
        }

        if !paths.settings_dir().is_dir() {
            return Err(format!(
                "Папка Settings не найдена: {}",
                paths.settings_dir().display()
            ));
        }

        let default_world_path =
            paths.world_manifest(&manifest.default_world);

        let active_world = if default_world_path.is_file() {
            Some(read_world_manifest(&default_world_path)?)
        } else {
            None
        };

        self.current = Some(OpenedProject {
            manifest,
            paths,
            active_world,
        });

        Ok(())
    }

    /// Сохраняет манифест активного проекта.
    pub fn save_project(&self) -> Result<(), String> {
        let project = self.current.as_ref()
            .ok_or("Нет открытого проекта")?;

        write_ron(
            &project.paths.project_manifest(),
            &project.manifest,
        )
    }

    /// Создаёт новый мир в активном проекте.
    pub fn create_world(
        &mut self,
        name: impl Into<String>,
    ) -> Result<(), String> {
        let name = name.into();
        validate_name(&name)?;

        let project = self.current.as_mut()
            .ok_or("Нет открытого проекта")?;

        let world_path = project.paths.world_dir(&name);

        if world_path.exists() {
            return Err(format!(
                "Мир уже существует: {}",
                world_path.display()
            ));
        }

        let world = WorldManifest::new(&name);

        create_world_files(&project.paths, &world)?;

        project.active_world = Some(world);

        Ok(())
    }

    /// Открывает мир по имени.
    pub fn open_world(
        &mut self,
        name: &str,
    ) -> Result<(), String> {
        validate_name(name)?;

        let project = self.current.as_mut()
            .ok_or("Нет открытого проекта")?;

        let path = project.paths.world_manifest(name);
        let world = read_world_manifest(&path)?;

        project.active_world = Some(world);

        Ok(())
    }

    /// Возвращает список корректных миров активного проекта.
    pub fn list_worlds(&self) -> Result<Vec<String>, String> {
        let project = self.current.as_ref()
            .ok_or("Нет открытого проекта")?;

        let worlds_dir = project.paths.worlds_dir();

        let entries = fs::read_dir(&worlds_dir)
            .map_err(|e| format!(
                "Не удалось прочитать папку Worlds: {e}"
            ))?;

        let mut worlds = Vec::new();

        for entry in entries {
            let entry = entry
                .map_err(|e| format!("Ошибка чтения Worlds: {e}"))?;

            if !entry.path().is_dir() {
                continue;
            }

            let manifest_path = entry.path().join("world.monu");

            if !manifest_path.is_file() {
                continue;
            }

            let world = read_world_manifest(&manifest_path)?;
            worlds.push(world.name);
        }

        worlds.sort();
        Ok(worlds)
    }

    /// Сохраняет манифест активного мира.
    pub fn save_world(&self) -> Result<(), String> {
        let project = self.current.as_ref()
            .ok_or("Нет открытого проекта")?;

        let world = project.active_world.as_ref()
            .ok_or("Нет открытого мира")?;

        let path = project.paths.world_manifest(&world.name);

        write_ron(&path, world)
    }
}

fn create_world_files(
    paths: &ProjectPaths,
    world: &WorldManifest,
) -> Result<(), String> {
    validate_name(&world.name)?;
    validate_relative_path(&world.terrain_dir)?;
    validate_relative_path(&world.entities_dir)?;

    let world_dir = paths.world_dir(&world.name);

    fs::create_dir_all(world_dir.join(&world.terrain_dir))
        .map_err(|e| format!("Не удалось создать Terrain: {e}"))?;

    fs::create_dir_all(world_dir.join(&world.entities_dir))
        .map_err(|e| format!("Не удалось создать Entities: {e}"))?;

    write_ron(
        &paths.world_manifest(&world.name),
        world,
    )
}

fn read_world_manifest(path: &Path) -> Result<WorldManifest, String> {
    if !path.is_file() {
        return Err(format!(
            "Манифест мира не найден: {}",
            path.display()
        ));
    }

    let text = fs::read_to_string(path)
        .map_err(|e| format!("Не удалось прочитать world.monu: {e}"))?;

    let world: WorldManifest = ron::from_str(&text)
        .map_err(|e| format!("Ошибка world.monu: {e}"))?;

    if world.format_version != WORLD_FORMAT_VERSION {
        return Err(format!(
            "Неподдерживаемая версия мира: {}. Поддерживается: {}",
            world.format_version,
            WORLD_FORMAT_VERSION
        ));
    }

    validate_name(&world.name)?;
    validate_relative_path(&world.terrain_dir)?;
    validate_relative_path(&world.entities_dir)?;

    Ok(world)
}

fn write_ron<T: serde::Serialize>(
    path: &Path,
    value: &T,
) -> Result<(), String> {
    let text = ron::ser::to_string_pretty(
        value,
        ron::ser::PrettyConfig::default(),
    )
        .map_err(|e| format!("Ошибка сериализации: {e}"))?;

    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Не удалось создать папку: {e}"))?;
    }

    fs::write(path, text)
    .map_err(|e| format!(
        "Не удалось сохранить {}: {e}",
        path.display()
    ))
}

fn validate_name(name: &str) -> Result<(), String> {
    if name.trim().is_empty() {
        return Err("Имя не может быть пустым".into());
    }

    const FORBIDDEN_CHARS: [char; 9] = [
        '\\', '/', ':', '*', '?', '"', '<', '>', '|',
    ];

    if let Some(ch) = name.chars().find(|ch| FORBIDDEN_CHARS.contains(ch)) {
        return Err(format!(
            "Имя содержит недопустимый символ: {ch}"
        ));
    }

    let path = Path::new(name);
    let mut components = path.components();

    match (components.next(), components.next()) {
        (Some(Component::Normal(_)), None) => Ok(()),
        _ => Err(format!("Недопустимое имя: {name}")),
    }
}

fn validate_relative_path(path: &str) -> Result<(), String> {
    let path = Path::new(path);

    if path.as_os_str().is_empty() {
        return Err("Относительный путь не может быть пустым".into());
    }

    for component in path.components() {
        if !matches!(component, Component::Normal(_)) {
            return Err(format!(
                "Недопустимый относительный путь: {}",
                path.display()
            ));
        }
    }

    Ok(())
}
