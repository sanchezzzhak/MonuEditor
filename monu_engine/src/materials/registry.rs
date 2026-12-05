
use anyhow::{bail, Context, Result};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::storage::{
    collect_asset_paths,
    load_material_graph,
    load_material_instance,
};

/// Индекс файлов Material Graph и Material Instance.
///
/// Registry хранит пути к файлам, а не копии самих ассетов.
/// Содержимое материалов остаётся в MaterialLibrary.
#[derive(Debug, Clone, Default)]
pub struct MaterialAssetRegistry {
    graphs: HashMap<String, PathBuf>,
    instances: HashMap<String, PathBuf>,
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

            let name = instance.name;

            if next.instances.insert(name.clone(), path.clone()).is_some() {
                bail!(
                    "Material Instance с именем '{}' встречается несколько раз",
                    name
                );
            }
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
        let mut result: Vec<&str> = self.instances
            .iter()
            .filter_map(|(name, path)| {
                let instance = load_material_instance(path).ok()?;

                if instance.parent_graph == graph_name {
                    Some(name.as_str())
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

        for (name, path) in &self.instances {
            let instance = match load_material_instance(path) {
                Ok(instance) => instance,
                Err(_) => continue,
            };

            if !self.graphs.contains_key(&instance.parent_graph) {
                result.push(MissingParentGraph {
                    instance_name: name.clone(),
                    parent_graph: instance.parent_graph,
                    instance_path: path.clone(),
                });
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
}
