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
    assigned_material: Option<&str>,
) -> Result<(), String> {
    let file_path = terrain_dir.join(format!("chunk_{}_{}.bin", coord.x, coord.y));
    save_heightmap_to_path(&file_path, hm, assigned_material)
}


pub fn load_all_heightmaps(
    terrain_dir: &Path,
    size_meters: f32,
) -> Result<Vec<(IVec2, TerrainHeightmap, Option<String>)>, String> {
    load_heightmaps_from_dir(terrain_dir, size_meters)
}


pub fn load_heightmap_binary(
    path: &Path,
    size_meters: f32,
) -> Result<(TerrainHeightmap, Option<String>), String> {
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
            offset += saved_holes_len;
        }
    }

    let mut weight_layers: Vec<Vec<u8>> = Vec::new();
    let mut layer_weights = vec![[255, 0, 0, 0]; count];

    if bytes.len() >= offset + 4 {
        let layer_count =
            u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap()) as usize;
        offset += 4;

        for layer_idx in 0..layer_count.min(32) {
            if bytes.len() < offset + 4 {
                break;
            }
            let layer_len =
                u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap()) as usize;
            offset += 4;
            if bytes.len() < offset + layer_len {
                break;
            }
            let mut layer_buf = vec![0u8; count];
            let copy_len = layer_len.min(count);
            layer_buf[..copy_len].copy_from_slice(&bytes[offset..offset + copy_len]);
            offset += layer_len;

            if layer_idx < 4 {
                for (px, &val) in layer_buf.iter().enumerate() {
                    layer_weights[px][layer_idx] = val;
                }
            }
            weight_layers.push(layer_buf);
        }
    }

    if weight_layers.is_empty() {
        weight_layers.push(vec![255; count]);
    }

    let mut assigned_material = None;
    if bytes.len() >= offset + 1 {
        let has_mat = bytes[offset];
        offset += 1;
        if has_mat == 1 && bytes.len() >= offset + 4 {
            let name_len =
                u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap()) as usize;
            offset += 4;
            if bytes.len() >= offset + name_len {
                if let Ok(name) = std::str::from_utf8(&bytes[offset..offset + name_len]) {
                    if !name.trim().is_empty() {
                        assigned_material = Some(name.to_owned());
                    }
                }
            }
        }
    }

    Ok((
        TerrainHeightmap {
            resolution: res,
            size_meters,
            max_height,
            heights,
            holes,
            layer_weights,
            weight_layers,
        },
        assigned_material,
    ))
}

pub fn save_heightmap_to_path(
    file_path: &Path,
    hm: &TerrainHeightmap,
    assigned_material: Option<&str>,
) -> Result<(), String> {
    if let Some(parent) = file_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Ошибка создания папки: {e}"))?;
    }

    let weights_bytes: usize = hm.weight_layers.iter().map(|l| 4 + l.len()).sum();
    let mat_bytes = 1 + assigned_material.map(|s| 4 + s.len()).unwrap_or(0);
    let mut bytes = Vec::with_capacity(
        24 + hm.heights.len() * 4 + 4 + hm.holes.len() + 4 + weights_bytes + mat_bytes,
    );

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

    bytes.extend_from_slice(&(hm.weight_layers.len() as u32).to_le_bytes());
    for layer in &hm.weight_layers {
        bytes.extend_from_slice(&(layer.len() as u32).to_le_bytes());
        bytes.extend_from_slice(layer);
    }

    if let Some(mat_name) = assigned_material.filter(|s| !s.trim().is_empty()) {
        bytes.push(1);
        bytes.extend_from_slice(&(mat_name.len() as u32).to_le_bytes());
        bytes.extend_from_slice(mat_name.as_bytes());
    } else {
        bytes.push(0);
    }

    fs::write(file_path, bytes).map_err(|e| format!("Ошибка записи {file_path:?}: {e}"))
}


pub fn load_heightmaps_from_dir(
    dir: &Path,
    size_meters: f32,
) -> Result<Vec<(IVec2, TerrainHeightmap, Option<String>)>, String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("Папка не найдена: {e}"))?;
    let mut result = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else { continue };
        let Some(coords_part) = stem.strip_prefix("chunk_") else { continue };
        let parts: Vec<&str> = coords_part.split('_').collect();
        if parts.len() != 2 { continue; }
        let (Ok(cx), Ok(cz)) = (parts[0].parse::<i32>(), parts[1].parse::<i32>()) else { continue };
        if let Ok((hm, mat_override)) = load_heightmap_binary(&path, size_meters) {
            result.push((IVec2::new(cx, cz), hm, mat_override));
        }
    }
    Ok(result)
}
