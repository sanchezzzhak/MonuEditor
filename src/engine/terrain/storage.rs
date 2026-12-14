use super::TerrainHeightmap;
use bevy::prelude::*;
use std::fs;
use super::TerrainId;
use std::path::{Path, PathBuf};


const HEADER_MAGIC: &[u8; 8] = b"MONUTER1";

pub fn terrain_directory(base_dir: &Path, terrain_id: TerrainId) -> PathBuf {
    base_dir.join(format!("Terrain_{:016x}", terrain_id.0))
}

pub fn save_heightmap_binary(
    terrain_dir: &Path,
    coord: IVec2,
    hm: &TerrainHeightmap,
) -> Result<(), String> {
    fs::create_dir_all(terrain_dir)
        .map_err(|e| format!("Ошибка создания папки Terrain: {e}"))?;

    let file_path = terrain_dir.join(format!("chunk_{}_{}.bin", coord.x, coord.y));

    let mut bytes = Vec::with_capacity(24 + hm.heights.len() * 4 + 4 + hm.holes.len());
    bytes.extend_from_slice(HEADER_MAGIC);
    bytes.extend_from_slice(&(hm.resolution as u32).to_le_bytes());
    bytes.extend_from_slice(&hm.max_height.to_le_bytes());
    bytes.extend_from_slice(&(hm.heights.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&0u32.to_le_bytes());

    for &h in &hm.heights {
        bytes.extend_from_slice(&h.to_le_bytes());
    }

    let holes_len = hm.holes.len() as u32;
    bytes.extend_from_slice(&holes_len.to_le_bytes());
    bytes.extend_from_slice(&hm.holes);

    fs::write(&file_path, bytes)
    .map_err(|e| format!("Ошибка записи {file_path:?}: {e}"))
}

pub fn load_all_heightmaps(
    terrain_dir: &Path,
    size_meters: f32,
) -> Result<Vec<(IVec2, TerrainHeightmap)>, String> {
    load_heightmaps_from_dir(terrain_dir, size_meters)
}

pub fn load_heightmap_binary(path: &Path, size_meters: f32) -> Result<TerrainHeightmap, String> {
    let bytes = fs::read(path).map_err(|e| format!("Ошибка чтения: {e}"))?;
    if bytes.len() < 24 || &bytes[0..8] != HEADER_MAGIC {
        return Err("Неверный формат файла чанка".into());
    }

    let res = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
    let max_height = f32::from_le_bytes(bytes[12..16].try_into().unwrap());
    let count = res * res;
    if bytes.len() < 24 + count * 4 {
        return Err("Повреждённый буфер высот".into());
    }

    let mut heights = Vec::with_capacity(count);
    for i in 0..count {
        let start = 24 + i * 4;
        let val = f32::from_le_bytes(bytes[start..start + 4].try_into().unwrap());
        heights.push(val);
    }

    let mut offset = 24 + count * 4;
    let cells_count = (res - 1) * (res - 1);
    let mut holes = vec![0u8; cells_count];

    if bytes.len() >= offset + 4 {
        let saved_holes_len =
            u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap()) as usize;
        offset += 4;
        let count_to_read = saved_holes_len.min(cells_count);
        if bytes.len() >= offset + count_to_read {
            holes[..count_to_read].copy_from_slice(&bytes[offset..offset + count_to_read]);
        }
    }

    Ok(TerrainHeightmap {
        resolution: res,
        size_meters,
        max_height,
        heights,
        holes,
        layer_weights: vec![[255, 0, 0, 0]; res * res],
    })
}

pub fn save_heightmap_to_path(file_path: &Path, hm: &TerrainHeightmap) -> Result<(), String> {
    if let Some(parent) = file_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Ошибка создания папки: {e}"))?;
    }
    let mut bytes = Vec::with_capacity(24 + hm.heights.len() * 4 + 4 + hm.holes.len());
    bytes.extend_from_slice(HEADER_MAGIC);
    bytes.extend_from_slice(&(hm.resolution as u32).to_le_bytes());
    bytes.extend_from_slice(&hm.max_height.to_le_bytes());
    bytes.extend_from_slice(&(hm.heights.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&0u32.to_le_bytes());

    for &h in &hm.heights {
        bytes.extend_from_slice(&h.to_le_bytes());
    }
    let holes_len = hm.holes.len() as u32;
    bytes.extend_from_slice(&holes_len.to_le_bytes());
    bytes.extend_from_slice(&hm.holes);

    fs::write(file_path, bytes).map_err(|e| format!("Ошибка записи {file_path:?}: {e}"))
}

pub fn load_heightmaps_from_dir(dir: &Path, size_meters: f32) -> Result<Vec<(IVec2, TerrainHeightmap)>, String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("Папка не найдена: {e}"))?;
    let mut result = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else { continue };
        let Some(coords_part) = stem.strip_prefix("chunk_") else { continue };
        let parts: Vec<&str> = coords_part.split('_').collect();
        if parts.len() != 2 { continue; }
        let (Ok(cx), Ok(cz)) = (parts[0].parse::<i32>(), parts[1].parse::<i32>()) else { continue };
        if let Ok(hm) = load_heightmap_binary(&path, size_meters) {
            result.push((IVec2::new(cx, cz), hm));
        }
    }
    Ok(result)
}

fn parse_chunk_coord(path: &Path) -> Option<IVec2> {
    if path.extension()?.to_str()? != "bin" {
        return None;
    }

    let stem = path.file_stem()?.to_str()?;
    let coords = stem.strip_prefix("chunk_")?;
    let (x, z) = coords.split_once('_')?;

    Some(IVec2::new(x.parse().ok()?, z.parse().ok()?))
}

pub fn delete_heightmaps_in_area(
    terrain_dir: &Path,
    area_coord: IVec2,
    area_size_chunks: i32,
) -> Result<usize, String> {
    delete_heightmaps_matching(terrain_dir, |coord| {
        IVec2::new(
            coord.x.div_euclid(area_size_chunks),
            coord.y.div_euclid(area_size_chunks),
        ) == area_coord
    })
}

pub fn delete_all_heightmaps(terrain_dir: &Path) -> Result<usize, String> {
    delete_heightmaps_matching(terrain_dir, |_| true)
}

fn delete_heightmaps_matching(
    terrain_dir: &Path,
    mut predicate: impl FnMut(IVec2) -> bool,
) -> Result<usize, String> {
    let entries = match fs::read_dir(terrain_dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(err) => {
            return Err(format!(
                "Не удалось прочитать папку Terrain {terrain_dir:?}: {err}"
            ));
        }
    };

    let mut deleted = 0;

    for entry in entries {
        let entry = entry.map_err(|err| {
            format!("Ошибка чтения записи папки Terrain: {err}")
        })?;

        let path = entry.path();

        let Some(coord) = parse_chunk_coord(&path) else {
            continue;
        };

        if predicate(coord) {
            fs::remove_file(&path).map_err(|err| {
                format!("Не удалось удалить файл {path:?}: {err}")
            })?;

            deleted += 1;
        }
    }

    Ok(deleted)
}
