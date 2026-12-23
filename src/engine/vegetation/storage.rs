use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use super::PlantAsset;

pub const PLANT_FORMAT_VERSION: u32 = 1;
static TEMP_FILE_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlantAssetDocument {
    pub format_version: u32,
    pub asset: PlantAsset,
}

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

    bail!("Не удалось подобрать временное имя файла")
}

/// Записывает Plant Asset через временный файл с резервной копией.
fn write_file_safely(path: &Path, content: &[u8]) -> Result<()> {
    let parent = path.parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));

    fs::create_dir_all(parent)
        .with_context(|| format!("Не удалось создать директорию: {}", parent.display()))?;

    let temp_path = unique_sibling_path(path, "tmp")?;
    let backup_path = unique_sibling_path(path, "bak")?;

    let write_result = (|| -> Result<()> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp_path)
            .with_context(|| format!("Не удалось создать временный файл: {}", temp_path.display()))?;

        file.write_all(content).context("Не удалось записать временный Plant Asset")?;
        file.sync_all().context("Не удалось завершить запись Plant Asset")?;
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
                    "Не удалось восстановить исходный Plant Asset после ошибки: {error}"
                ));
            }
        }

        let _ = fs::remove_file(&temp_path);
        return Err(error).with_context(|| {
            format!("Не удалось заменить Plant Asset: {}", path.display())
        });
    }

    if had_original {
        fs::remove_file(&backup_path)
            .with_context(|| format!("Не удалось удалить резервную копию: {}", backup_path.display()))?;
    }

    Ok(())
}

/// Сохраняет исходник растения в формате RON с расширением .plant.
pub fn save_plant_asset(path: impl AsRef<Path>, asset: &PlantAsset) -> Result<()> {
    let document = PlantAssetDocument {
        format_version: PLANT_FORMAT_VERSION,
        asset: asset.clone(),
    };

    let serialized = ron::ser::to_string_pretty(
        &document,
        ron::ser::PrettyConfig::default(),
    ).context("Не удалось сериализовать Plant Asset")?;

    write_file_safely(path.as_ref(), serialized.as_bytes())
}

/// Загружает исходник растения и проверяет версию формата.
pub fn load_plant_asset(path: impl AsRef<Path>) -> Result<PlantAsset> {
    let path = path.as_ref();
    let content = fs::read_to_string(path)
        .with_context(|| format!("Не удалось прочитать Plant Asset: {}", path.display()))?;

    let document: PlantAssetDocument = ron::from_str(&content)
        .with_context(|| format!("Некорректный Plant Asset: {}", path.display()))?;

    if document.format_version != PLANT_FORMAT_VERSION {
        bail!(
            "Неподдерживаемая версия Plant Asset: {}. Поддерживается: {}",
            document.format_version,
            PLANT_FORMAT_VERSION
        );
    }

    Ok(document.asset)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::vegetation::{Branch, Stem};

    #[test]
    fn plant_asset_round_trip_preserves_element_ids() {
        let path = std::env::temp_dir().join(format!(
            "monu_plant_asset_test_{}.plant",
            std::process::id()
        ));

        let mut asset = PlantAsset::new("Oak");
        let stem = Stem::new();
        let root_id = stem.root_node_id;
        let mut branch = Branch::new(root_id);
        let branch_id = branch.id;
        branch.parent_branch_id = None;

        let mut stem = stem;
        stem.branches.push(branch);
        asset.stems.push(stem);

        save_plant_asset(&path, &asset).expect("save should succeed");
        let loaded = load_plant_asset(&path).expect("load should succeed");

        assert_eq!(loaded, asset);
        assert_eq!(loaded.stems[0].branches[0].id, branch_id);
        assert_eq!(loaded.stems[0].root_node_id, root_id);

        let _ = fs::remove_file(path);
    }

    #[test]
    fn element_ids_are_unique() {
        let first = super::super::PlantElementId::new();
        let second = super::super::PlantElementId::new();
        assert_ne!(first, second);
    }
}
