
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

    /// Возвращает путь к Material Graph.
    pub fn graph_path(&self, name: &str) -> Option<&Path> {
        self.graphs.get(name).map(PathBuf::as_path)
    }

    /// Возвращает путь к Material Instance.
    pub fn instance_path(&self, name: &str) -> Option<&Path> {
        self.instances.get(name).map(PathBuf::as_path)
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
}


