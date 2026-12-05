
use anyhow::{bail, Context, Result};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::fs;
use std::sync::atomic::{AtomicU64, Ordering};

use super::storage::{
    collect_asset_paths,
    load_material_graph,
    load_material_instance,
    save_material_instance,
    save_material_graph
};

/// Индекс файлов Material Graph и Material Instance.
///
/// Registry хранит пути к файлам, а не копии самих ассетов.
/// Содержимое материалов остаётся в MaterialLibrary.
#[derive(Debug, Clone, Default)]
pub struct MaterialAssetRegistry {
    graphs: HashMap<String, PathBuf>,
    instances: HashMap<String, PathBuf>,
    instance_parents: HashMap<String, String>,
}
/// Material Instance с отсутствующим родительским графом.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingParentGraph {
    pub instance_name: String,
    pub parent_graph: String,
    pub instance_path: PathBuf,
}

/// Material Graph нельзя удалить, пока на него ссылаются инстансы.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphInUse {
    pub graph_name: String,
    pub instance_names: Vec<String>,
}

/// Material Instance, который потребуется обновить
/// при переименовании родительского графа.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphRenameInstance {
    pub instance_name: String,
    pub instance_path: PathBuf,
}

/// План переименования Material Graph.
///
/// Создание плана не изменяет файлы и Registry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphRenamePlan {
    pub old_name: String,
    pub new_name: String,
    pub graph_path: PathBuf,
    pub new_graph_path: PathBuf,
    pub dependent_instances: Vec<GraphRenameInstance>,
}

static RENAME_FILE_COUNTER: AtomicU64 = AtomicU64::new(0);

fn rename_sidecar_path(path: &Path, suffix: &str) -> Result<PathBuf> {
    let parent = path.parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));

    let file_name = path.file_name()
        .context("У файла отсутствует имя")?
        .to_string_lossy();

    for _ in 0..100 {
        let id = RENAME_FILE_COUNTER.fetch_add(1, Ordering::Relaxed);

        let candidate = parent.join(format!(
            ".{file_name}.{}.{}.{suffix}",
            std::process::id(),
            id,
        ));

        if !candidate.exists() {
            return Ok(candidate);
        }
    }

    bail!("Не удалось создать временный путь для переименования");
}

impl MaterialAssetRegistry {
    /// Полностью перестраивает индекс из файловой системы.
    ///
    /// Если обнаружена ошибка чтения или дублирование имени,
    /// предыдущий индекс остаётся без изменений.
    pub fn rebuild(
        &mut self,
        graph_directory: impl AsRef<Path>,
        instance_directory: impl AsRef<Path>,
    ) -> Result<()> {
        let mut next = Self::default();

        let graph_paths = collect_asset_paths(
            graph_directory.as_ref(),
            "mmat",
        )?;

        for path in graph_paths {
            let graph = load_material_graph(&path)
                .with_context(|| {
                    format!(
                        "Не удалось проиндексировать Material Graph: {}",
                        path.display()
                    )
                })?;

            let name = graph.name;

            if next.graphs.insert(name.clone(), path.clone()).is_some() {
                bail!(
                    "Material Graph с именем '{}' встречается несколько раз",
                    name
                );
            }
        }

        let instance_paths = collect_asset_paths(
            instance_directory.as_ref(),
            "mmi",
        )?;

        for path in instance_paths {
            let instance = load_material_instance(&path)
                .with_context(|| {
                    format!(
                        "Не удалось проиндексировать Material Instance: {}",
                        path.display()
                    )
                })?;

            let name = instance.name.clone();

            if next.instances.insert(name.clone(), path.clone()).is_some() {
                bail!(
                    "Material Instance с именем '{}' встречается несколько раз",
                    name
                );
            }

            next.instance_parents.insert(
                name,
                instance.parent_graph,
            );
        }

        // Заменяем индекс только после успешного сканирования.
        *self = next;

        Ok(())
    }

    /// Возвращает имена всех Material Instance,
    /// которые используют указанный Material Graph.
    ///
    /// Результат отсортирован по имени.
    pub fn instances_for_graph<'a>(
        &'a self,
        graph_name: &str,
    ) -> Vec<&'a str> {
        let mut result: Vec<&str> = self.instance_parents
            .iter()
            .filter_map(|(instance_name, parent_graph)| {
                if parent_graph == graph_name {
                    Some(instance_name.as_str())
                } else {
                    None
                }
            })
            .collect();

        result.sort_unstable();
        result
    }

    /// Находит Material Instance, родительские графы которых отсутствуют.
    ///
    /// Результат отсортирован по имени инстанса.
    pub fn missing_parent_graphs(&self) -> Vec<MissingParentGraph> {
        let mut result = Vec::new();

        for (instance_name, parent_graph) in &self.instance_parents {
            if !self.graphs.contains_key(parent_graph) {
                if let Some(instance_path) = self.instances.get(instance_name) {
                    result.push(MissingParentGraph {
                        instance_name: instance_name.clone(),
                        parent_graph: parent_graph.clone(),
                        instance_path: instance_path.clone(),
                    });
                }
            }
        }

        result.sort_by(|a, b| {
            a.instance_name.cmp(&b.instance_name)
        });

        result
    }

    /// Возвращает путь к Material Graph.
    pub fn graph_path(&self, name: &str) -> Option<&Path> {
        self.graphs.get(name).map(PathBuf::as_path)
    }

    /// Строит план переименования Material Graph.
    ///
    /// Проверяет:
    /// - существование графа в Registry;
    /// - корректность нового имени;
    /// - отсутствие другого графа с таким именем;
    /// - отсутствие файла назначения;
    /// - доступность всех Material Instance для проверки зависимостей.
    ///
    /// Метод ничего не изменяет на диске или в Registry.
    pub fn plan_graph_rename(
        &self,
        old_name: &str,
        new_name: &str,
    ) -> Result<GraphRenamePlan> {
        if new_name.trim().is_empty() {
            bail!("Новое имя Material Graph не может быть пустым");
        }

        if new_name != new_name.trim() {
            bail!("Имя Material Graph не должно содержать пробелы по краям");
        }

        if new_name.contains('/') || new_name.contains('\\') {
            bail!("Имя Material Graph не должно содержать разделители пути");
        }

        if new_name == "." || new_name == ".." {
            bail!("Недопустимое имя Material Graph");
        }

        if new_name.to_ascii_lowercase().ends_with(".mmat") {
            bail!("Указывай имя без расширения .mmat");
        }

        if old_name == new_name {
            bail!("Новое имя совпадает с текущим");
        }

        let graph_path = self
            .graphs
            .get(old_name)
            .with_context(|| {
                format!(
                    "Material Graph '{}' отсутствует в Registry",
                    old_name
                )
            })?
            .clone();

        if !graph_path.is_file() {
            bail!(
                "Файл Material Graph не найден: {}",
                graph_path.display()
            );
        }

        if self.graphs.contains_key(new_name) {
            bail!(
                "Material Graph '{}' уже зарегистрирован",
                new_name
            );
        }

        let parent_directory = graph_path
            .parent()
            .context("Не удалось определить папку Material Graph")?;

        let new_graph_path = parent_directory
            .join(format!("{new_name}.mmat"));

        if new_graph_path.exists() {
            bail!(
                "Файл назначения уже существует: {}",
                new_graph_path.display()
            );
        }

        let mut dependent_instances = Vec::new();

        for (instance_name, instance_path) in &self.instances {
            let instance = load_material_instance(instance_path)
                .with_context(|| {
                    format!(
                        "Не удалось проверить Material Instance '{}': {}",
                        instance_name,
                        instance_path.display()
                    )
                })?;

            if instance.parent_graph == old_name {
                dependent_instances.push(GraphRenameInstance {
                    instance_name: instance_name.clone(),
                    instance_path: instance_path.clone(),
                });
            }
        }

        dependent_instances.sort_by(|a, b| {
            a.instance_name.cmp(&b.instance_name)
        });

        Ok(GraphRenamePlan {
            old_name: old_name.to_owned(),
            new_name: new_name.to_owned(),
            graph_path,
            new_graph_path,
            dependent_instances,
        })
    }

    /// Переименовывает Material Graph и обновляет все зависимые инстансы.
    ///
    /// Файлы сначала подготавливаются отдельно. Исходные файлы сохраняются
    /// как резервные копии до завершения установки новых версий.
    pub fn rename_graph(
        &mut self,
        old_name: &str,
        new_name: &str,
    ) -> Result<GraphRenamePlan> {
        let plan = self.plan_graph_rename(old_name, new_name)?;

        let mut graph = load_material_graph(&plan.graph_path)?;

        if graph.name != old_name {
            bail!(
                "Имя внутри Material Graph '{}' не совпадает с именем Registry '{}'",
                graph.name,
                old_name
            );
        }

        graph.name = new_name.to_owned();

        let mut updated_instances = Vec::new();

        for dependent in &plan.dependent_instances {
            let mut instance = load_material_instance(&dependent.instance_path)?;

            if instance.name != dependent.instance_name {
                bail!(
                    "Имя Material Instance '{}' не совпадает с Registry '{}'",
                    instance.name,
                    dependent.instance_name
                );
            }

            if instance.parent_graph != old_name {
                bail!(
                    "Родительский граф Material Instance '{}' изменился после построения плана",
                    instance.name
                );
            }

            instance.parent_graph = new_name.to_owned();

            updated_instances.push((
                dependent.instance_path.clone(),
                instance,
            ));
        }

        // Подготавливаем все новые файлы, не затрагивая исходные.
        let mut staged_files: Vec<(PathBuf, PathBuf)> = Vec::new();

        let graph_stage = rename_sidecar_path(&plan.graph_path, "rename_tmp")?;

        if let Err(error) = save_material_graph(&graph_stage, &graph) {
            return Err(error).context("Не удалось подготовить новый Material Graph");
        }

        staged_files.push((graph_stage, plan.new_graph_path.clone()));

        for (instance_path, instance) in &updated_instances {
            let stage_path = match rename_sidecar_path(instance_path, "rename_tmp") {
                Ok(path) => path,
                Err(error) => {
                    for (stage, _) in &staged_files {
                        let _ = fs::remove_file(stage);
                    }
                    return Err(error);
                }
            };

            if let Err(error) = save_material_instance(&stage_path, instance) {
                for (stage, _) in &staged_files {
                    let _ = fs::remove_file(stage);
                }
                let _ = fs::remove_file(&stage_path);

                return Err(error).context(format!(
                    "Не удалось подготовить Material Instance '{}'",
                    instance.name
                ));
            }

            staged_files.push((stage_path, instance_path.clone()));
        }

        // Создаём резервные копии исходных файлов.
        let mut backups: Vec<(PathBuf, PathBuf)> = Vec::new();

        let mut original_paths = vec![plan.graph_path.clone()];
        original_paths.extend(
            updated_instances.iter().map(|(path, _)| path.clone())
        );

        for original in &original_paths {
            let backup = match rename_sidecar_path(original, "rename_backup") {
                Ok(path) => path,
                Err(error) => {
                    for (stage, _) in &staged_files {
                        let _ = fs::remove_file(stage);
                    }
                    for (backup, original) in backups.iter().rev() {
                        let _ = fs::rename(backup, original);
                    }
                    return Err(error);
                }
            };

            if let Err(error) = fs::rename(original, &backup) {
                for (stage, _) in &staged_files {
                    let _ = fs::remove_file(stage);
                }
                for (backup, original) in backups.iter().rev() {
                    let _ = fs::rename(backup, original);
                }

                return Err(error).with_context(|| {
                    format!("Не удалось сохранить резервную копию: {}", original.display())
                });
            }

            backups.push((backup, original.clone()));
        }

        // Устанавливаем подготовленные файлы.
        let mut installed_paths: Vec<PathBuf> = Vec::new();

        for (stage, target) in &staged_files {
            if let Err(error) = fs::rename(stage, target) {
                // Убираем уже установленные файлы.
                for installed in installed_paths.iter().rev() {
                    let _ = fs::remove_file(installed);
                }

                // Восстанавливаем исходные файлы.
                for (backup, original) in backups.iter().rev() {
                    let _ = fs::rename(backup, original);
                }

                // Убираем оставшиеся временные файлы.
                for (remaining, _) in &staged_files {
                    let _ = fs::remove_file(remaining);
                }

                return Err(error).with_context(|| {
                    format!("Не удалось установить файл: {}", target.display())
                });
            }

            installed_paths.push(target.clone());
        }

        // Операция завершена. Резервные копии больше не нужны.
        for (backup, _) in &backups {
            let _ = fs::remove_file(backup);
        }

        // Обновляем Registry только после успешной установки файлов.
        self.graphs.remove(old_name);
        self.graphs.insert(new_name.to_owned(), plan.new_graph_path.clone());

        for parent_graph in self.instance_parents.values_mut() {
            if parent_graph == old_name {
                *parent_graph = new_name.to_owned();
            }
        }

        Ok(plan)
    }

    /// Возвращает путь к Material Instance.
    pub fn instance_path(&self, name: &str) -> Option<&Path> {
        self.instances.get(name).map(PathBuf::as_path)
    }

    /// Удаляет граф из Registry, только если на него не ссылаются инстансы.
    ///
    /// Файл на диске не удаляется — метод изменяет только Registry.
    /// Если граф используется, возвращает список зависимых инстансов.
    pub fn unregister_graph_if_unused(
        &mut self,
        graph_name: &str,
    ) -> Result<Option<PathBuf>, GraphInUse> {
        let mut instances: Vec<String> = self
            .instances_for_graph(graph_name)
            .into_iter()
            .map(str::to_owned)
            .collect();

        instances.sort_unstable();

        if !instances.is_empty() {
            return Err(GraphInUse {
                graph_name: graph_name.to_owned(),
                instance_names: instances,
            });
        }

        Ok(self.graphs.remove(graph_name))
    }

    /// Убирает Material Graph из индекса.
    /// Сам файл на диске не удаляется.
    pub fn unregister_graph(
        &mut self,
        name: &str,
    ) -> Option<PathBuf> {
        self.graphs.remove(name)
    }

    /// Убирает Material Instance из индекса.
    /// Сам файл на диске не удаляется.
    pub fn unregister_instance(
        &mut self,
        name: &str,
    ) -> Option<PathBuf> {
        self.instance_parents.remove(name);
        self.instances.remove(name)
    }

    pub fn graph_count(&self) -> usize {
        self.graphs.len()
    }

    pub fn instance_count(&self) -> usize {
        self.instances.len()
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::materials::storage::{
        save_material_graph,
        save_material_instance,
    };
    use crate::materials::graph::{
        MaterialGraphAsset,
        MaterialInstanceAsset,
    };
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn test_directory() -> PathBuf {
        std::env::temp_dir().join(format!(
            "monu_registry_{}",
            SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
        ))
    }

    #[test]
    fn registry_finds_nested_assets() {
        let root = test_directory();
        let graphs = root.join("Materials");
        let instances = root.join("Instances");

        let graph_dir = graphs.join("Terrain").join("Rock");
        let instance_dir = instances.join("Terrain").join("Rock");

        fs::create_dir_all(&graph_dir).unwrap();
        fs::create_dir_all(&instance_dir).unwrap();

        let graph = MaterialGraphAsset::empty("M_Rock");

        save_material_graph(
            graph_dir.join("M_Rock.mmat"),
            &graph,
        ).unwrap();

        let instance = MaterialInstanceAsset {
            name: "MI_Rock".into(),
            parent_graph: "M_Rock".into(),
            scalar_overrides: Default::default(),
            vector_overrides: Default::default(),
            textures: Vec::new(),
        };

        save_material_instance(
            instance_dir.join("MI_Rock.mmi"),
            &instance,
        ).unwrap();

        let mut registry = MaterialAssetRegistry::default();

        registry.rebuild(&graphs, &instances).unwrap();

        assert_eq!(registry.graph_count(), 1);
        assert_eq!(registry.instance_count(), 1);

        assert!(registry.graph_path("M_Rock").is_some());
        assert!(registry.instance_path("MI_Rock").is_some());

        fs::remove_dir_all(root).ok();
    }

    #[test]
    fn failed_rebuild_preserves_previous_registry() {
        let root = test_directory();
        let graphs = root.join("Materials");
        let instances = root.join("Instances");

        fs::create_dir_all(&graphs).unwrap();
        fs::create_dir_all(&instances).unwrap();

        let graph = MaterialGraphAsset::empty("M_Original");

        save_material_graph(
            graphs.join("M_Original.mmat"),
            &graph,
        ).unwrap();

        let mut registry = MaterialAssetRegistry::default();

        registry.rebuild(&graphs, &instances).unwrap();

        assert!(registry.graph_path("M_Original").is_some());

        // Добавляем второй файл с тем же именем.
        save_material_graph(
            graphs.join("M_Duplicate.mmat"),
            &graph,
        ).unwrap();

        let result = registry.rebuild(&graphs, &instances);

        assert!(result.is_err());

        // Старый индекс должен сохраниться.
        assert_eq!(registry.graph_count(), 1);
        assert!(registry.graph_path("M_Original").is_some());

        fs::remove_dir_all(root).ok();
    }

    #[test]
    fn registry_finds_instances_for_graph() {
        let root = test_directory();
        let graphs = root.join("Materials");
        let instances = root.join("Instances");

        fs::create_dir_all(&graphs).unwrap();
        fs::create_dir_all(&instances).unwrap();

        save_material_graph(
            graphs.join("M_Rock.mmat"),
            &MaterialGraphAsset::empty("M_Rock"),
        ).unwrap();

        for name in ["MI_Rock_B", "MI_Rock_A"] {
            let instance = MaterialInstanceAsset {
                name: name.into(),
                parent_graph: "M_Rock".into(),
                scalar_overrides: Default::default(),
                vector_overrides: Default::default(),
                textures: Vec::new(),
            };

            save_material_instance(
                instances.join(format!("{name}.mmi")),
                &instance,
            ).unwrap();
        }

        let mut registry = MaterialAssetRegistry::default();
        registry.rebuild(&graphs, &instances).unwrap();

        let result = registry.instances_for_graph("M_Rock");

        assert_eq!(result, vec!["MI_Rock_A", "MI_Rock_B"]);

        assert!(registry.instances_for_graph("M_Other").is_empty());

        let error = registry
            .unregister_graph_if_unused("M_Rock")
            .unwrap_err();

        assert_eq!(error.graph_name, "M_Rock");
        assert_eq!(
            error.instance_names,
            vec![
                "MI_Rock_A".to_string(),
                "MI_Rock_B".to_string(),
            ]
        );

        // Граф остался в Registry.
        assert!(registry.graph_path("M_Rock").is_some());

        registry.unregister_instance("MI_Rock_A");
        registry.unregister_instance("MI_Rock_B");

        let removed = registry
            .unregister_graph_if_unused("M_Rock")
            .unwrap();

        assert!(removed.is_some());
        assert!(registry.graph_path("M_Rock").is_none());

        fs::remove_dir_all(root).ok();
    }

    #[test]
    fn registry_detects_missing_parent_graph() {
        let root = test_directory();
        let graphs = root.join("Materials");
        let instances = root.join("Instances");

        fs::create_dir_all(&graphs).unwrap();
        fs::create_dir_all(&instances).unwrap();

        let instance = MaterialInstanceAsset {
            name: "MI_Orphan".into(),
            parent_graph: "M_Missing".into(),
            scalar_overrides: Default::default(),
            vector_overrides: Default::default(),
            textures: Vec::new(),
        };

        save_material_instance(
            instances.join("MI_Orphan.mmi"),
            &instance,
        ).unwrap();

        let mut registry = MaterialAssetRegistry::default();
        registry.rebuild(&graphs, &instances).unwrap();

        let missing = registry.missing_parent_graphs();

        assert_eq!(missing.len(), 1);
        assert_eq!(missing[0].instance_name, "MI_Orphan");
        assert_eq!(missing[0].parent_graph, "M_Missing");

        fs::remove_dir_all(root).ok();
    }

    #[test]
    fn registry_plans_graph_rename_with_dependents() {
        let root = test_directory();
        let graphs = root.join("Materials");
        let instances = root.join("Instances");

        fs::create_dir_all(&graphs).unwrap();
        fs::create_dir_all(&instances).unwrap();

        save_material_graph(
            graphs.join("M_Rock.mmat"),
            &MaterialGraphAsset::empty("M_Rock"),
        ).unwrap();

        for name in ["MI_Rock_B", "MI_Rock_A"] {
            let instance = MaterialInstanceAsset {
                name: name.into(),
                parent_graph: "M_Rock".into(),
                scalar_overrides: Default::default(),
                vector_overrides: Default::default(),
                textures: Vec::new(),
            };

            save_material_instance(
                instances.join(format!("{name}.mmi")),
                &instance,
            ).unwrap();
        }

        let mut registry = MaterialAssetRegistry::default();
        registry.rebuild(&graphs, &instances).unwrap();

        let plan = registry
            .plan_graph_rename("M_Rock", "M_Stone")
            .unwrap();

        assert_eq!(plan.old_name, "M_Rock");
        assert_eq!(plan.new_name, "M_Stone");

        assert_eq!(
            plan.graph_path,
            graphs.join("M_Rock.mmat")
        );

        assert_eq!(
            plan.new_graph_path,
            graphs.join("M_Stone.mmat")
        );

        assert_eq!(
            plan.dependent_instances
            .iter()
            .map(|item| item.instance_name.as_str())
            .collect::<Vec<_>>(),
            vec!["MI_Rock_A", "MI_Rock_B"]
        );

        // План не должен изменять Registry.
        assert!(registry.graph_path("M_Rock").is_some());
        assert!(registry.graph_path("M_Stone").is_none());

        // Файлы также остаются на прежних местах.
        assert!(graphs.join("M_Rock.mmat").exists());
        assert!(!graphs.join("M_Stone.mmat").exists());

        fs::remove_dir_all(root).ok();
    }

    #[test]
    fn registry_rejects_graph_rename_to_existing_name() {
        let root = test_directory();
        let graphs = root.join("Materials");
        let instances = root.join("Instances");

        fs::create_dir_all(&graphs).unwrap();
        fs::create_dir_all(&instances).unwrap();

        save_material_graph(
            graphs.join("M_Rock.mmat"),
            &MaterialGraphAsset::empty("M_Rock"),
        ).unwrap();

        save_material_graph(
            graphs.join("M_Stone.mmat"),
            &MaterialGraphAsset::empty("M_Stone"),
        ).unwrap();

        let mut registry = MaterialAssetRegistry::default();
        registry.rebuild(&graphs, &instances).unwrap();

        let result = registry.plan_graph_rename("M_Rock", "M_Stone");

        assert!(result.is_err());

        assert!(registry.graph_path("M_Rock").is_some());
        assert!(registry.graph_path("M_Stone").is_some());

        fs::remove_dir_all(root).ok();
    }

    #[test]
    fn registry_renames_graph_and_updates_dependents() {
        let root = test_directory();
        let graphs = root.join("Materials");
        let instances = root.join("Instances");

        fs::create_dir_all(&graphs).unwrap();
        fs::create_dir_all(&instances).unwrap();

        save_material_graph(
            graphs.join("M_Rock.mmat"),
            &MaterialGraphAsset::empty("M_Rock"),
        ).unwrap();

        for name in ["MI_Rock_A", "MI_Rock_B"] {
            let instance = MaterialInstanceAsset {
                name: name.into(),
                parent_graph: "M_Rock".into(),
                scalar_overrides: Default::default(),
                vector_overrides: Default::default(),
                textures: Vec::new(),
            };

            save_material_instance(
                instances.join(format!("{name}.mmi")),
                &instance,
            ).unwrap();
        }

        let mut registry = MaterialAssetRegistry::default();
        registry.rebuild(&graphs, &instances).unwrap();

        let plan = registry.rename_graph("M_Rock", "M_Stone").unwrap();

        assert_eq!(plan.old_name, "M_Rock");
        assert_eq!(plan.new_name, "M_Stone");

        assert!(registry.graph_path("M_Rock").is_none());
        assert!(registry.graph_path("M_Stone").is_some());

        assert!(!graphs.join("M_Rock.mmat").exists());
        assert!(graphs.join("M_Stone.mmat").exists());

        let graph = load_material_graph(graphs.join("M_Stone.mmat")).unwrap();
        assert_eq!(graph.name, "M_Stone");

        for name in ["MI_Rock_A", "MI_Rock_B"] {
            let instance = load_material_instance(
                instances.join(format!("{name}.mmi"))
            ).unwrap();

            assert_eq!(instance.parent_graph, "M_Stone");
        }

        assert_eq!(
            registry.instances_for_graph("M_Stone"),
            vec!["MI_Rock_A", "MI_Rock_B"]
        );

        assert!(registry.instances_for_graph("M_Rock").is_empty());

        fs::remove_dir_all(root).ok();
    }
}
