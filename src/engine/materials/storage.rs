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

    let diagnostics = graph.validate();

    if !diagnostics.is_empty() {
        let messages = diagnostics
            .iter()
            .map(|diagnostic| diagnostic.message.as_str())
            .collect::<Vec<_>>()
            .join("; ");

        bail!(
            "Material Graph '{}' не прошёл проверку перед сохранением: {}",
            graph.name,
            messages
        );
    }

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
    let diagnostics = document.asset.validate();

    if !diagnostics.is_empty() {
        let messages = diagnostics
            .iter()
            .map(|diagnostic| diagnostic.message.as_str())
            .collect::<Vec<_>>()
            .join("; ");

        bail!(
            "Material Graph '{}' не прошёл проверку: {}",
            document.asset.name,
            messages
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

/// Сохраняет изменённые пользователем графы и инстансы в папку активного проекта.
/// При сохранении инстанса автоматически материализует в проект и его родительский граф.
pub fn save_dirty_library_to_project(
    graphs_dir: &Path,
    instances_dir: &Path,
    library: &mut MaterialLibrary,
) -> Result<usize> {
    let mut saved = 0;

    let mut dirty_graphs: Vec<String> = library.save_dirty_graphs.drain(..).collect();
    dirty_graphs.sort();
    dirty_graphs.dedup();

    let mut dirty_instances: Vec<String> = library.save_dirty_instances.drain(..).collect();
    dirty_instances.sort();
    dirty_instances.dedup();

    // Если изменён инстанс, но его родительский граф ещё не в проекте — добавляем граф в сохранение
    for inst_name in &dirty_instances {
        if let Some(inst) = library.instances.get(inst_name) {
            let parent_path = graphs_dir.join(format!("{}.mmat", inst.parent_graph));
            if !parent_path.exists() && !dirty_graphs.contains(&inst.parent_graph) {
                dirty_graphs.push(inst.parent_graph.clone());
            }
        }
    }

    let mut failed_graphs = Vec::new();
    for graph_name in dirty_graphs {
        let Some(graph) = library.graphs.get(&graph_name) else {
            continue;
        };
        let path = graphs_dir.join(format!("{graph_name}.mmat"));
        match save_material_graph(&path, graph) {
            Ok(()) => saved += 1,
            Err(err) => {
                log::warn!("Не удалось сохранить Material Graph '{graph_name}' в проект: {err:#}");
                failed_graphs.push(graph_name);
            }
        }
    }

    let mut failed_instances = Vec::new();
    for inst_name in dirty_instances {
        let Some(inst) = library.instances.get(&inst_name) else {
            continue;
        };
        let path = instances_dir.join(format!("{inst_name}.mmi"));
        match save_material_instance(&path, inst) {
            Ok(()) => saved += 1,
            Err(err) => {
                log::warn!("Не удалось сохранить Material Instance '{inst_name}' в проект: {err:#}");
                failed_instances.push(inst_name);
            }
        }
    }

    library.save_dirty_graphs.extend(failed_graphs);
    library.save_dirty_instances.extend(failed_instances);

    Ok(saved)
}
