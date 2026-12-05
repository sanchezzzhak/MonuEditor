use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use super::graph::{MaterialGraphAsset, MaterialLibrary, MaterialInstanceAsset};
use super::instance_validation::validate_material_instance;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

/// Текущая версия формата Material Instance.
pub const MATERIAL_INSTANCE_FORMAT_VERSION: u32 = 1;
/// Текущая версия формата Material Graph.
pub const MATERIAL_GRAPH_FORMAT_VERSION: u32 = 1;

/// Содержимое файла Material Graph.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MaterialGraphDocument {
    pub format_version: u32,
    pub asset: MaterialGraphAsset,
}

/// Содержимое файла Material Instance.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MaterialInstanceDocument {
    pub format_version: u32,
    pub asset: MaterialInstanceAsset,
}

/// Рекурсивно собирает файлы с указанным расширением.
///
/// Символические ссылки не обходятся, чтобы избежать циклического
/// обхода директорий.
pub(crate) fn collect_asset_paths(
    directory: &Path,
    extension: &str,
) -> Result<Vec<PathBuf>> {
    if !directory.exists() {
        return Ok(Vec::new());
    }

    if !directory.is_dir() {
        bail!(
            "Путь не является директорией: {}",
            directory.display()
        );
    }

    let mut pending = vec![directory.to_path_buf()];
    let mut paths = Vec::new();

    while let Some(current) = pending.pop() {
        for entry in fs::read_dir(&current)
            .with_context(|| {
                format!(
                    "Не удалось прочитать директорию: {}",
                    current.display()
                )
            })?
            {
                let entry = entry.context(
                    "Не удалось прочитать запись директории"
                )?;

                let path = entry.path();
                let file_type = entry.file_type()
                    .context("Не удалось определить тип файла")?;

                if file_type.is_dir() {
                    pending.push(path);
                    continue;
                }

                if !file_type.is_file() {
                    continue;
                }

                let matches_extension = path
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| {
                        ext.eq_ignore_ascii_case(extension)
                    });

                if matches_extension {
                    paths.push(path);
                }
            }
    }

    paths.sort();

    Ok(paths)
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

/// Сохраняет Material Instance в формате RON.
pub fn save_material_instance(
    path: impl AsRef<Path>,
    instance: &MaterialInstanceAsset,
) -> Result<()> {
    let path = path.as_ref();

    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .context("Не удалось создать папку Material Instances")?;
        }
    }

    let document = MaterialInstanceDocument {
        format_version: MATERIAL_INSTANCE_FORMAT_VERSION,
        asset: instance.clone(),
    };

    let config = ron::ser::PrettyConfig::default();

    let serialized = ron::ser::to_string_pretty(&document, config)
        .context("Не удалось сериализовать Material Instance")?;

    fs::write(path, serialized)
        .with_context(|| {
            format!(
                "Не удалось записать Material Instance: {}",
                path.display()
            )
        })?;

    Ok(())
}

/// Загружает Material Instance из файла RON.
pub fn load_material_instance(
    path: impl AsRef<Path>,
) -> Result<MaterialInstanceAsset> {
    let path = path.as_ref();

    let content = fs::read_to_string(path)
        .with_context(|| {
            format!(
                "Не удалось прочитать Material Instance: {}",
                path.display()
            )
        })?;

    let document: MaterialInstanceDocument = ron::from_str(&content)
        .context("Некорректный файл Material Instance")?;

    if document.format_version != MATERIAL_INSTANCE_FORMAT_VERSION {
        bail!(
            "Неподдерживаемая версия Material Instance: {}. Поддерживается: {}",
            document.format_version,
            MATERIAL_INSTANCE_FORMAT_VERSION
        );
    }

    Ok(document.asset)
}

/// Загружает все Material Instance из директории.
pub fn load_material_instance_directory(
    directory: impl AsRef<Path>,
) -> Result<Vec<MaterialInstanceAsset>> {
    let directory = directory.as_ref();

    if !directory.exists() {
        return Ok(Vec::new());
    }

    let paths = collect_asset_paths(directory, "mmi")?;

    let mut instances = Vec::with_capacity(paths.len());

    for path in paths {
        let instance = load_material_instance(&path)
            .with_context(|| {
                format!(
                    "Ошибка загрузки Material Instance: {}",
                    path.display()
                )
            })?;

        instances.push(instance);
    }

    Ok(instances)
}

/// Загружает все Material Graph из указанной директории.
///
/// Читает только файлы с расширением `.mmat`.
/// Результат сортируется по имени файла для стабильного порядка.
pub fn load_material_graph_directory(
    directory: impl AsRef<Path>,
) -> Result<Vec<MaterialGraphAsset>> {
    let directory = directory.as_ref();

    if !directory.exists() {
        return Ok(Vec::new());
    }

    let paths = collect_asset_paths(directory, "mmat")?;

    let mut materials = Vec::with_capacity(paths.len());

    for path in paths {
        let material = load_material_graph(&path)
            .with_context(|| {
                format!(
                    "Ошибка загрузки материала: {}",
                    path.display()
                )
            })?;

        materials.push(material);
    }

    Ok(materials)
}

/// Загружает материалы из папки и регистрирует их в MaterialLibrary.
///
/// Если в папке есть два графа с одинаковым именем,
/// загрузка завершится ошибкой, чтобы не потерять один из материалов.
pub fn load_materials_into_library(
    directory: impl AsRef<Path>,
    library: &mut MaterialLibrary,
) -> Result<usize> {
    let materials = load_material_graph_directory(directory)?;

    let mut names = HashSet::new();

    for material in &materials {
        if !names.insert(material.name.clone()) {
            bail!(
                "Обнаружены материалы с одинаковым именем: {}",
                material.name
            );
        }

        if library.graphs.contains_key(&material.name) {
            bail!(
                "Material Graph '{}' уже зарегистрирован в библиотеке",
                material.name
            );
        }
    }

    let count = materials.len();

    for material in materials {
        library.graphs.insert(material.name.clone(), material);
    }

    Ok(count)
}

/// Загружает Material Instances и регистрирует их в MaterialLibrary.
///
/// Перед регистрацией проверяет наличие родительского Material Graph.
pub fn load_instances_into_library(
    directory: impl AsRef<Path>,
    library: &mut MaterialLibrary,
) -> Result<usize> {
    let instances = load_material_instance_directory(directory)?;

    let mut names = std::collections::HashSet::new();

    for instance in &instances {
        if !names.insert(instance.name.clone()) {
            bail!(
                "Обнаружены Material Instances с одинаковым именем: {}",
                instance.name
            );
        }

        if library.instances.contains_key(&instance.name) {
            bail!(
                "Material Instance '{}' уже зарегистрирован в библиотеке",
                instance.name
            );
        }

        let Some(parent_graph) = library.graphs.get(&instance.parent_graph) else {
            bail!(
                "Material Instance '{}' ссылается на отсутствующий граф '{}'",
                instance.name,
                instance.parent_graph
            );
        };

        let diagnostics = validate_material_instance(instance, parent_graph);

        if !diagnostics.is_empty() {
            let messages = diagnostics
                .iter()
                .map(|diagnostic| diagnostic.message.as_str())
                .collect::<Vec<_>>()
                .join("; ");

            bail!(
                "Material Instance '{}' не прошёл проверку: {}",
                instance.name,
                messages
            );
        }
    }

    let count = instances.len();

    for instance in instances {
        library
            .instances
            .insert(instance.name.clone(), instance);
    }

    Ok(count)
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

    #[test]
    fn material_instance_save_load_roundtrip() {
        use std::collections::HashMap;

        let path = test_path("instance_roundtrip")
            .with_extension("mmi");

        let instance = MaterialInstanceAsset {
            name: "MI_Test".into(),
            parent_graph: "M_Test".into(),
            scalar_overrides: HashMap::from([
                ("Roughness".into(), 0.65),
            ]),
            vector_overrides: HashMap::from([
                ("Tint".into(), [0.2, 0.4, 0.8]),
            ]),
            textures: Vec::new(),
        };

        save_material_instance(&path, &instance)
            .expect("Instance should save");

        let loaded = load_material_instance(&path)
            .expect("Instance should load");

        assert_eq!(loaded.name, instance.name);
        assert_eq!(loaded.parent_graph, instance.parent_graph);
        assert_eq!(loaded.scalar_overrides, instance.scalar_overrides);
        assert_eq!(loaded.vector_overrides, instance.vector_overrides);

        fs::remove_file(path).ok();
    }

    #[test]
    fn material_instance_rejects_unsupported_version() {
        let path = test_path("instance_version")
            .with_extension("mmi");

        let instance = MaterialInstanceAsset {
            name: "MI_VersionTest".into(),
            parent_graph: "M_Test".into(),
            scalar_overrides: Default::default(),
            vector_overrides: Default::default(),
            textures: Vec::new(),
        };

        let document = MaterialInstanceDocument {
            format_version: MATERIAL_INSTANCE_FORMAT_VERSION + 1,
            asset: instance,
        };

        let serialized = ron::to_string(&document).unwrap();
        fs::write(&path, serialized).unwrap();

        let result = load_material_instance(&path);

        assert!(result.is_err());

        fs::remove_file(path).ok();
    }

    #[test]
    fn material_instance_registration_rejects_invalid_override() {
        let directory = std::env::temp_dir().join(format!(
            "monu_instance_validation_{}",
            SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
        ));

        fs::create_dir_all(&directory).unwrap();

        let mut graph = MaterialGraphAsset::empty("M_Test");

        graph.add_node(
            [100.0, 100.0],
            super::super::graph::MaterialNodeKind::ScalarParam {
                name: "Roughness".into(),
                default: 0.5,
                min: 0.0,
                max: 1.0,
            },
        );

        let instance = MaterialInstanceAsset {
            name: "MI_Invalid".into(),
            parent_graph: "M_Test".into(),
            scalar_overrides: std::collections::HashMap::from([
                ("Roughness".into(), 2.0),
            ]),
            vector_overrides: Default::default(),
            textures: Vec::new(),
        };

        save_material_instance(
            directory.join("MI_Invalid.mmi"),
            &instance,
        )
            .unwrap();

        let mut library = MaterialLibrary::default();
        library.graphs.insert("M_Test".into(), graph);

        let result = load_instances_into_library(&directory, &mut library);

        assert!(result.is_err());
        assert!(!library.instances.contains_key("MI_Invalid"));

        fs::remove_dir_all(directory).ok();
    }

    #[test]
    fn material_graph_directory_finds_nested_assets() {
        let directory = std::env::temp_dir().join(format!(
            "monu_nested_materials_{}",
            SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
        ));

        let nested = directory.join("Terrain").join("Rock");

        fs::create_dir_all(&nested).unwrap();

        let graph = MaterialGraphAsset::empty("M_Rock");

        save_material_graph(
            nested.join("M_Rock.mmat"),
            &graph,
        )
            .unwrap();

        let loaded = load_material_graph_directory(&directory)
            .expect("Nested Material Graph should load");

        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].name, "M_Rock");

        fs::remove_dir_all(directory).ok();
    }

    #[test]
    fn material_instance_directory_finds_nested_assets() {
        use std::collections::HashMap;

        let directory = std::env::temp_dir().join(format!(
            "monu_nested_instances_{}",
            SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
        ));

        let nested = directory.join("Terrain").join("Rock");

        fs::create_dir_all(&nested).unwrap();

        let instance = MaterialInstanceAsset {
            name: "MI_Rock".into(),
            parent_graph: "M_Rock".into(),
            scalar_overrides: HashMap::new(),
            vector_overrides: HashMap::new(),
            textures: Vec::new(),
        };

        save_material_instance(
            nested.join("MI_Rock.mmi"),
            &instance,
        )
            .unwrap();

        let loaded = load_material_instance_directory(&directory)
            .expect("Nested Material Instance should load");

        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].name, "MI_Rock");

        fs::remove_dir_all(directory).ok();
    }

    #[test]
    fn material_graph_registration_rejects_existing_name() {
        let directory = std::env::temp_dir().join(format!(
            "monu_graph_conflict_{}",
            SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
        ));

        fs::create_dir_all(&directory).unwrap();

        let original = MaterialGraphAsset::empty("M_Test");
        let replacement = MaterialGraphAsset::empty("M_Test");

        save_material_graph(
            directory.join("M_Test.mmat"),
            &replacement,
        )
            .unwrap();

        let mut library = MaterialLibrary::default();
        library.graphs.insert("M_Test".into(), original.clone());

        let result = load_materials_into_library(&directory, &mut library);

        assert!(result.is_err());

        // Исходный граф не должен быть заменён.
        assert_eq!(
            library.graphs["M_Test"].name,
            original.name
        );

        fs::remove_dir_all(directory).ok();
    }

    #[test]
    fn material_instance_registration_rejects_existing_name() {
        let directory = std::env::temp_dir().join(format!(
            "monu_instance_conflict_{}",
            SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
        ));

        fs::create_dir_all(&directory).unwrap();

        let graph = MaterialGraphAsset::empty("M_Test");

        let original = MaterialInstanceAsset {
            name: "MI_Test".into(),
            parent_graph: "M_Test".into(),
            scalar_overrides: Default::default(),
            vector_overrides: Default::default(),
            textures: Vec::new(),
        };

        let replacement = MaterialInstanceAsset {
            name: "MI_Test".into(),
            parent_graph: "M_Test".into(),
            scalar_overrides: Default::default(),
            vector_overrides: Default::default(),
            textures: Vec::new(),
        };

        save_material_instance(
            directory.join("MI_Test.mmi"),
            &replacement,
        )
            .unwrap();

        let mut library = MaterialLibrary::default();
        library.graphs.insert("M_Test".into(), graph);
        library.instances.insert("MI_Test".into(), original.clone());

        let result = load_instances_into_library(&directory, &mut library);

        assert!(result.is_err());

        assert_eq!(
            library.instances["MI_Test"].parent_graph,
            original.parent_graph
        );

        fs::remove_dir_all(directory).ok();
    }

}
