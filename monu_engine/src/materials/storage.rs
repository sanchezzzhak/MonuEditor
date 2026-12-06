use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use super::graph::{MaterialGraphAsset, MaterialLibrary, MaterialInstanceAsset};
use super::instance_validation::validate_material_instance;
use super::paint::{PaintMask, PaintMaskLibrary};
use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Текущая версия формата Material Instance.
pub const MATERIAL_INSTANCE_FORMAT_VERSION: u32 = 1;
/// Текущая версия формата Material Graph.
pub const MATERIAL_GRAPH_FORMAT_VERSION: u32 = 1;

static TEMP_FILE_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Создаёт уникальный путь рядом с целевым файлом.
fn unique_sibling_path(path: &Path, suffix: &str) -> Result<PathBuf> {
    let parent = path.parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));

    let file_name = path.file_name()
        .context("У файла отсутствует имя")?
        .to_string_lossy();

    for _ in 0..100 {
        let id = TEMP_FILE_COUNTER.fetch_add(1, Ordering::Relaxed);

        let candidate = parent.join(format!(
            ".{file_name}.{}.{}.{suffix}",
            std::process::id(),
            id,
        ));

        if !candidate.exists() {
            return Ok(candidate);
        }
    }

    bail!("Не удалось подобрать временное имя файла");
}

/// Записывает данные через временный файл.
///
/// При ошибке замены пытается восстановить предыдущий файл.
fn write_file_safely(path: &Path, content: &[u8]) -> Result<()> {
    let parent = path.parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));

    fs::create_dir_all(parent)
        .with_context(|| {
            format!("Не удалось создать директорию: {}", parent.display())
        })?;

    let temp_path = unique_sibling_path(path, "tmp")?;
    let backup_path = unique_sibling_path(path, "bak")?;

    let write_result = (|| -> Result<()> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp_path)
            .with_context(|| {
                format!("Не удалось создать временный файл: {}", temp_path.display())
            })?;

        file.write_all(content)
            .context("Не удалось записать временный файл")?;

        file.sync_all()
            .context("Не удалось завершить запись временного файла")?;

        Ok(())
    })();

    if let Err(error) = write_result {
        let _ = fs::remove_file(&temp_path);
        return Err(error);
    }

    let had_original = path.exists();

    if had_original {
        if let Err(error) = fs::rename(path, &backup_path) {
            let _ = fs::remove_file(&temp_path);

            return Err(error).with_context(|| {
                format!("Не удалось создать резервную копию: {}", path.display())
            });
        }
    }

    if let Err(error) = fs::rename(&temp_path, path) {
        if had_original {
            if let Err(restore_error) = fs::rename(&backup_path, path) {
                return Err(restore_error).context(format!(
                    "Не удалось восстановить исходный файл после ошибки: {error}"
                ));
            }
        }

        let _ = fs::remove_file(&temp_path);

        return Err(error).with_context(|| {
            format!("Не удалось заменить файл: {}", path.display())
        });
    }

    if had_original {
        fs::remove_file(&backup_path)
            .with_context(|| {
                format!("Не удалось удалить резервную копию: {}", backup_path.display())
            })?;
    }

    Ok(())
}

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

    write_file_safely(path, serialized.as_bytes())?;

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

    write_file_safely(path, serialized.as_bytes())?;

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


/// Сохраняет Paint Mask в бинарном формате MNPM.
pub fn save_paint_mask(
    path: impl AsRef<Path>,
    mask: &PaintMask,
) -> Result<()> {
    let path = path.as_ref();
    let bytes = mask.encode();

    write_file_safely(path, &bytes)
        .with_context(|| {
            format!(
                "Не удалось сохранить Paint Mask: {}",
                path.display()
            )
        })?;

    Ok(())
}

/// Загружает Paint Mask из бинарного файла.
pub fn load_paint_mask(
    path: impl AsRef<Path>,
) -> Result<PaintMask> {
    let path = path.as_ref();

    let bytes = fs::read(path)
        .with_context(|| {
            format!(
                "Не удалось прочитать Paint Mask: {}",
                path.display()
            )
        })?;

    PaintMask::decode(&bytes)
    .map_err(anyhow::Error::from)
    .with_context(|| {
        format!(
            "Некорректный файл Paint Mask: {}",
            path.display()
        )
    })
}

/// Загружает Paint Mask из всех файлов .mpmask в директории.
/// Поддиректории также обходятся.
pub fn load_paint_mask_directory(
    directory: impl AsRef<Path>,
) -> Result<Vec<(PathBuf, PaintMask)>> {
    let directory = directory.as_ref();

    let paths = collect_asset_paths(directory, "mpmask")?;
    let mut masks = Vec::with_capacity(paths.len());

    for path in paths {
        let mask = load_paint_mask(&path)
            .with_context(|| {
                format!(
                    "Ошибка загрузки Paint Mask: {}",
                    path.display()
                )
            })?;

        masks.push((path, mask));
    }

    Ok(masks)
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


/// Преобразует ID маски в безопасный путь внутри директории.
/// Поддерживает вложенные ID: Terrain/Rock.
fn paint_mask_asset_path(
    directory: &Path,
    id: &str,
) -> Result<PathBuf> {
    use std::path::Component;

    if id.trim().is_empty() {
        bail!("ID Paint Mask не может быть пустым");
    }

    let relative = Path::new(id);

    for component in relative.components() {
        if !matches!(component, Component::Normal(_)) {
            bail!("Некорректный ID Paint Mask: {id}");
        }
    }

    let mut path = directory.join(relative);
    path.set_extension("mpmask");

    Ok(path)
}

/// Загружает Paint Masks из директории в библиотеку.
///
/// ID формируется из относительного пути без расширения.
/// Например: Terrain/Rock.mpmask -> Terrain/Rock.
pub fn load_paint_masks_into_library(
    directory: impl AsRef<Path>,
    library: &mut PaintMaskLibrary,
) -> Result<usize> {
    let directory = directory.as_ref();

    if !directory.exists() {
        return Ok(0);
    }

    let paths = collect_asset_paths(directory, "mpmask")?;
    let mut pending = Vec::with_capacity(paths.len());
    let mut names = HashSet::new();

    for path in paths {
        let relative = path
            .strip_prefix(directory)
            .context("Не удалось определить относительный путь Paint Mask")?;

        let mut id_path = relative.to_path_buf();
        id_path.set_extension("");

        let id = id_path
            .to_string_lossy()
            .replace('\\', "/");

        if id.is_empty() {
            bail!("Не удалось определить ID Paint Mask");
        }

        if !names.insert(id.clone()) {
            bail!("Обнаружена повторяющаяся Paint Mask: {id}");
        }

        if library.contains(&id) {
            bail!("Paint Mask '{id}' уже зарегистрирована");
        }

        let mask = load_paint_mask(&path)
            .with_context(|| {
                format!("Ошибка загрузки Paint Mask: {}", path.display())
            })?;

        pending.push((id, mask));
    }

    let count = pending.len();

    // Сначала проверяем все файлы, затем регистрируем их.
    for (id, mask) in pending {
        library
            .register_loaded(id, mask)
            .context("Не удалось зарегистрировать Paint Mask")?;
    }

    Ok(count)
}

/// Сохраняет изменения библиотеки Paint Mask.
///
/// Если маска отсутствует в библиотеке, соответствующий файл удаляется.
/// После успешной операции ID помечается как чистый.
pub fn sync_paint_mask_library(
    directory: impl AsRef<Path>,
    library: &mut PaintMaskLibrary,
) -> Result<usize> {
    let directory = directory.as_ref();
    let dirty_ids: Vec<String> = library
        .dirty_assets()
        .into_iter()
        .map(str::to_owned)
        .collect();

    let mut synced = 0;

    for id in dirty_ids {
        let path = paint_mask_asset_path(directory, &id)?;

        if let Some(mask) = library.get(&id) {
            save_paint_mask(&path, mask)
                .with_context(|| {
                    format!("Не удалось сохранить Paint Mask: {id}")
                })?;
        } else if path.exists() {
            fs::remove_file(&path)
                .with_context(|| {
                    format!("Не удалось удалить Paint Mask: {id}")
                })?;
        }

        library.mark_clean(&id);
        synced += 1;
    }

    Ok(synced)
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


    #[test]
    fn paint_mask_storage_roundtrip() {
        let path = test_path("paint_mask")
            .with_extension("mpmask");

        let mask = PaintMask::from_pixels(
            4,
            3,
            vec![
                0, 20, 40, 60,
                80, 100, 120, 140,
                160, 180, 200, 255,
            ],
        ).unwrap();

        save_paint_mask(&path, &mask)
            .expect("Paint Mask should save");

        let loaded = load_paint_mask(&path)
            .expect("Paint Mask should load");

        assert_eq!(loaded, mask);

        fs::remove_file(path).ok();
    }

    #[test]
    fn paint_mask_storage_rejects_invalid_file() {
        let path = test_path("invalid_paint_mask")
            .with_extension("mpmask");

        fs::write(&path, b"INVALID").unwrap();

        assert!(load_paint_mask(&path).is_err());

        fs::remove_file(path).ok();
    }

    #[test]
    fn paint_mask_directory_loads_nested_assets() {
        let directory = std::env::temp_dir().join(format!(
            "monu_paint_masks_{}",
            SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
        ));

        let nested = directory.join("terrain");
        fs::create_dir_all(&nested).unwrap();

        let mask = PaintMask::new(8, 8, 128).unwrap();

        save_paint_mask(
            nested.join("grass.mpmask"),
            &mask,
        ).unwrap();

        let loaded = load_paint_mask_directory(&directory)
            .expect("Paint Mask directory should load");

        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].1, mask);

        fs::remove_dir_all(directory).ok();
    }

    #[test]
    fn paint_mask_library_loads_nested_assets_with_relative_ids() {
        let directory = test_path("paint_library_load")
            .with_extension("");

        let nested = directory.join("Terrain").join("Rock");
        fs::create_dir_all(&nested).unwrap();

        let mask = PaintMask::new(8, 8, 128).unwrap();

        save_paint_mask(
            nested.join("Detail.mpmask"),
            &mask,
        )
            .unwrap();

        let mut library = PaintMaskLibrary::default();

        let loaded = load_paint_masks_into_library(
            &directory,
            &mut library,
        )
            .unwrap();

        assert_eq!(loaded, 1);
        assert!(library.contains("Terrain/Rock/Detail"));
        assert!(!library.is_dirty("Terrain/Rock/Detail"));

        fs::remove_dir_all(directory).ok();
    }

    #[test]
    fn paint_mask_library_sync_saves_modified_mask() {
        let directory = test_path("paint_library_sync")
            .with_extension("");

        let mut library = PaintMaskLibrary::default();

        library.create(
            "Terrain/Grass",
            8,
            8,
            0,
        ).unwrap();

        let synced = sync_paint_mask_library(
            &directory,
            &mut library,
        ).unwrap();

        assert_eq!(synced, 1);
        assert!(!library.is_dirty("Terrain/Grass"));

        let path = directory
            .join("Terrain")
            .join("Grass.mpmask");

        assert!(path.exists());

        let loaded = load_paint_mask(&path).unwrap();

        assert_eq!(loaded.width(), 8);
        assert_eq!(loaded.height(), 8);
        assert!(loaded.pixels().iter().all(|pixel| *pixel == 0));

        fs::remove_dir_all(directory).ok();
    }

    #[test]
    fn paint_mask_library_sync_deletes_removed_mask() {
        let directory = test_path("paint_library_delete")
            .with_extension("");

        let mut library = PaintMaskLibrary::default();

        library.create(
            "Terrain/Rock",
            8,
            8,
            128,
        ).unwrap();

        sync_paint_mask_library(
            &directory,
            &mut library,
        ).unwrap();

        let path = directory
            .join("Terrain")
            .join("Rock.mpmask");

        assert!(path.exists());

        library.remove("Terrain/Rock").unwrap();

        let synced = sync_paint_mask_library(
            &directory,
            &mut library,
        ).unwrap();

        assert_eq!(synced, 1);
        assert!(!path.exists());
        assert!(!library.contains("Terrain/Rock"));

        fs::remove_dir_all(directory).ok();
    }

}
