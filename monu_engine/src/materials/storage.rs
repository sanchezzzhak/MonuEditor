use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

use super::graph::MaterialGraphAsset;

/// Текущая версия формата Material Graph.
pub const MATERIAL_GRAPH_FORMAT_VERSION: u32 = 1;

/// Содержимое файла Material Graph.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MaterialGraphDocument {
    pub format_version: u32,
    pub asset: MaterialGraphAsset,
}

/// Сохраняет граф в формате RON.
pub fn save_material_graph(
    path: impl AsRef<Path>,
    graph: &MaterialGraphAsset,
) -> Result<()> {
    let path = path.as_ref();

    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .context("Не удалось создать папку Material Assets")?;
        }
    }

    let document = MaterialGraphDocument {
        format_version: MATERIAL_GRAPH_FORMAT_VERSION,
        asset: graph.clone(),
    };

    let config = ron::ser::PrettyConfig::default();
    let serialized = ron::ser::to_string_pretty(&document, config)
        .context("Не удалось сериализовать Material Graph")?;

    fs::write(path, serialized)
        .with_context(|| format!("Не удалось записать файл: {}", path.display()))?;

    Ok(())
}

/// Загружает граф из файла RON.
pub fn load_material_graph(
    path: impl AsRef<Path>,
) -> Result<MaterialGraphAsset> {
    let path = path.as_ref();

    let content = fs::read_to_string(path)
        .with_context(|| format!("Не удалось прочитать файл: {}", path.display()))?;

    let document: MaterialGraphDocument = ron::from_str(&content)
        .context("Некорректный файл Material Graph")?;

    if document.format_version != MATERIAL_GRAPH_FORMAT_VERSION {
        bail!(
            "Неподдерживаемая версия Material Graph: {}. Поддерживается: {}",
            document.format_version,
            MATERIAL_GRAPH_FORMAT_VERSION
        );
    }

    Ok(document.asset)
}


#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn test_path(name: &str) -> std::path::PathBuf {
        let id = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();

        std::env::temp_dir().join(format!(
            "monu_material_{}_{}.mmat",
            name, id
        ))
    }

    #[test]
    fn material_graph_save_load_roundtrip() {
        let path = test_path("roundtrip");

        let graph = MaterialGraphAsset::empty("StorageTest");

        save_material_graph(&path, &graph)
            .expect("Material Graph should save");

        let loaded = load_material_graph(&path)
            .expect("Material Graph should load");

        assert_eq!(graph.name, loaded.name);
        assert_eq!(graph.nodes.len(), loaded.nodes.len());
        assert_eq!(graph.links.len(), loaded.links.len());

        fs::remove_file(path).ok();
    }

    #[test]
    fn material_graph_rejects_unsupported_version() {
        let path = test_path("version");

        let document = MaterialGraphDocument {
            format_version: MATERIAL_GRAPH_FORMAT_VERSION + 1,
            asset: MaterialGraphAsset::empty("VersionTest"),
        };

        let serialized = ron::to_string(&document).unwrap();
        fs::write(&path, serialized).unwrap();

        let result = load_material_graph(&path);

        assert!(result.is_err());

        fs::remove_file(path).ok();
    }
}
