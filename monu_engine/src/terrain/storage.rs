use super::heightmap::TerrainHeightmap;
use bevy::prelude::*;
use std::fs;
use std::path::Path;

pub const TERRAIN_DIR: &str = "world_terrain";

pub fn save_heightmap_binary(coord: IVec2, hm: &TerrainHeightmap) -> Result<(), String> {
    fs::create_dir_all(TERRAIN_DIR).map_err(|e| e.to_string())?;
    let path = format!("{TERRAIN_DIR}/chunk_{}_{}.bin", coord.x, coord.y);

    let mut bytes = Vec::with_capacity(8 + hm.heights.len() * 4);
    bytes.extend_from_slice(&(hm.resolution as u32).to_le_bytes());
    bytes.extend_from_slice(&hm.max_height.to_le_bytes());
    for &h in &hm.heights {
        bytes.extend_from_slice(&h.to_le_bytes());
    }
    fs::write(&path, bytes).map_err(|e| e.to_string())
}

pub fn load_all_heightmaps(size_meters: f32) -> Result<Vec<(IVec2, TerrainHeightmap)>, String> {
    let entries = fs::read_dir(TERRAIN_DIR).map_err(|e| e.to_string())?;
    let mut loaded = Vec::new();

    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) != Some("bin") {
            continue;
        }
        if let Some(coord) = parse_chunk_coord_from_filename(&path) {
            if let Ok(hm) = load_heightmap_binary(&path, size_meters) {
                loaded.push((coord, hm));
            }
        }
    }
    Ok(loaded)
}

fn load_heightmap_binary(path: &Path, size_meters: f32) -> Result<TerrainHeightmap, String> {
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    if bytes.len() < 8 {
        return Err("Файл повреждён".into());
    }
    let res = u32::from_le_bytes(bytes[0..4].try_into().unwrap()) as usize;
    let max_height = f32::from_le_bytes(bytes[4..8].try_into().unwrap());
    let expected_len = 8 + res * res * 4;
    if bytes.len() != expected_len {
        return Err("Несовпадение размера сетки".into());
    }
    let mut heights = Vec::with_capacity(res * res);
    for chunk in bytes[8..].chunks_exact(4) {
        heights.push(f32::from_le_bytes(chunk.try_into().unwrap()));
    }
    Ok(TerrainHeightmap {
        resolution: res,
        size_meters,
        max_height,
        heights,
    })
}

fn parse_chunk_coord_from_filename(path: &Path) -> Option<IVec2> {
    let stem = path.file_stem()?.to_str()?;
    let parts: Vec<&str> = stem.split('_').collect();

    match parts.as_slice() {
        ["chunk", x_str, z_str] => {
            let x = x_str.parse::<i32>().ok()?;
            let z = z_str.parse::<i32>().ok()?;
            Some(IVec2::new(x, z))
        }
        _ => None,
    }
}
