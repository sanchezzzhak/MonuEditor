use super::heightmap::{NeighborHeights, TerrainHeightmap};
use super::{TerrainId, TerrainChunk};
use bevy::prelude::*;
use std::collections::{HashMap, HashSet};

/// Процедурная генерация холмов для всех чанков
pub fn generate_hills(hm: &mut TerrainHeightmap, coord: IVec2, chunk_size: f32, seed: u32, amplitude: f32) {
    let res = hm.resolution;
    let world_offset = Vec2::new(coord.x as f32 * chunk_size, coord.y as f32 * chunk_size);
    let s = seed as f32 * 0.13;

    for z in 0..res {
        for x in 0..res {
            let p = (hm.grid_to_local(x, z) + world_offset) * 0.004;
            let h1 = ((p.x + s).sin() * (p.y - s).cos()) * 0.6;
            let h2 = ((p.x * 2.3 - s).cos() * (p.y * 2.1 + s).sin()) * 0.25;
            let h3 = ((p.x * 5.7 + s).sin() + (p.y * 5.3 - s).cos()) * 0.08;
            hm.set(x, z, (h1 + h2 + h3) * amplitude);
        }
    }
}

/// Пристыковка нового чанка к уже загруженным соседям
pub fn stitch_new_chunk_with_neighbors(
    terrain_id: super::TerrainId,
    coord: IVec2,
    new_hm: &mut TerrainHeightmap,
    chunks_q: &Query<(Entity, &TerrainChunk, &mut TerrainHeightmap, &Mesh3d)>,
) {
    let res = new_hm.resolution;
    for (_, other_chunk, other_hm, _) in chunks_q {
        if other_chunk.terrain_id != terrain_id {
            continue;
        }

        if other_hm.resolution != res {
            continue;
        }
        let diff = other_chunk.coord - coord;
        if diff == IVec2::new(1, 0) {
            for z in 0..res {
                new_hm.set(res - 1, z, other_hm.get(0, z));
            }
        }
        if diff == IVec2::new(-1, 0) {
            for z in 0..res {
                new_hm.set(0, z, other_hm.get(res - 1, z));
            }
        }
        if diff == IVec2::new(0, 1) {
            for x in 0..res {
                new_hm.set(x, res - 1, other_hm.get(x, 0));
            }
        }
        if diff == IVec2::new(0, -1) {
            for x in 0..res {
                new_hm.set(x, 0, other_hm.get(x, res - 1));
            }
        }
    }
}

/// Усреднение граничных высот всех загруженных чанков
pub fn stitch_all_heights(
    terrain_id: TerrainId,
    chunks_q: &mut Query<(Entity, &TerrainChunk, &mut TerrainHeightmap, &Mesh3d)>,
) -> HashSet<IVec2> {
    let mut map: HashMap<IVec2, (usize, Vec<f32>)> = HashMap::new();
    for (_, chunk, hm, _) in chunks_q.iter() {
        if chunk.terrain_id != terrain_id {
            continue;
        }
        map.insert(chunk.coord, (hm.resolution, hm.heights.clone()));
    }

    let mut changed_coords = HashSet::new();

    for (_, chunk, mut hm, _) in chunks_q.iter_mut() {
        if chunk.terrain_id != terrain_id {
            continue;
        }
        let res = hm.resolution;
        let mut changed = false;

        if let Some((r_res, right_h)) = map.get(&(chunk.coord + IVec2::new(1, 0))) {
            if *r_res == res {
                for z in 0..res {
                    let avg = (hm.get(res - 1, z) + right_h[z * res]) * 0.5;
                    hm.set(res - 1, z, avg);
                }
                changed = true;
            }
        }

        if let Some((l_res, left_h)) = map.get(&(chunk.coord + IVec2::new(-1, 0))) {
            if *l_res == res {
                for z in 0..res {
                    let avg = (hm.get(0, z) + left_h[z * res + (res - 1)]) * 0.5;
                    hm.set(0, z, avg);
                }
                changed = true;
            }
        }

        if let Some((b_res, bot_h)) = map.get(&(chunk.coord + IVec2::new(0, 1))) {
            if *b_res == res {
                for x in 0..res {
                    let avg = (hm.get(x, res - 1) + bot_h[x]) * 0.5;
                    hm.set(x, res - 1, avg);
                }
                changed = true;
            }
        }

        if let Some((t_res, top_h)) = map.get(&(chunk.coord + IVec2::new(0, -1))) {
            if *t_res == res {
                for x in 0..res {
                    let avg = (hm.get(x, 0) + top_h[(res - 1) * res + x]) * 0.5;
                    hm.set(x, 0, avg);
                }
                changed = true;
            }
        }

        if changed {
            changed_coords.insert(chunk.coord);
        }
    }

    changed_coords
}


/// Прежняя пересборка мешей.
/// Работает с исходными высотами, как и раньше.
pub fn rebuild_meshes_seamless(
    target_coords: &HashSet<IVec2>,
    chunks: &[(IVec2, &TerrainHeightmap, Handle<Mesh>)],
    meshes: &mut Assets<Mesh>,
) {
    let no_overrides = HashMap::new();

    rebuild_meshes_seamless_with_heights(
        target_coords,
        chunks,
        &no_overrides,
        meshes,
    );
}

/// Пересборка мешей с возможностью использовать отдельные карты высот.
///
/// height_overrides:
/// coord чанка -> массив высот для отображения.
/// Исходная TerrainHeightmap при этом не изменяется.
pub fn rebuild_meshes_seamless_with_heights(
    target_coords: &HashSet<IVec2>,
    chunks: &[(IVec2, &TerrainHeightmap, Handle<Mesh>)],
    height_overrides: &HashMap<IVec2, Vec<f32>>,
    meshes: &mut Assets<Mesh>,
) {
    if target_coords.is_empty() {
        return;
    }

    let mut to_rebuild = HashSet::new();

    for &coord in target_coords {
        to_rebuild.insert(coord);
        to_rebuild.insert(coord + IVec2::new(1, 0));
        to_rebuild.insert(coord + IVec2::new(-1, 0));
        to_rebuild.insert(coord + IVec2::new(0, 1));
        to_rebuild.insert(coord + IVec2::new(0, -1));
    }

    let lookup: HashMap<IVec2, &TerrainHeightmap> =
        chunks.iter().map(|(coord, hm, _)| (*coord, *hm)).collect();

    // Возвращает отображаемую высоту:
    // сначала из эрозионной карты, затем из исходной.
    let height_at = |coord: IVec2, hm: &TerrainHeightmap, x: usize, z: usize| {
        height_overrides
        .get(&coord)
        .and_then(|heights| heights.get(z * hm.resolution + x))
        .copied()
        .unwrap_or_else(|| hm.get(x, z))
    };

    for (coord, hm, mesh_handle) in chunks {
        if !to_rebuild.contains(coord) {
            continue;
        }

        let res = hm.resolution;

        let left_col: Option<Vec<f32>> =
            lookup.get(&(*coord + IVec2::new(-1, 0))).and_then(|n| {
                (n.resolution == res && res >= 2).then(|| {
                    (0..res)
                    .map(|z| height_at(
                        *coord + IVec2::new(-1, 0),
                        n,
                        res - 2,
                        z,
                    ))
                    .collect()
                })
            });

        let right_col: Option<Vec<f32>> =
            lookup.get(&(*coord + IVec2::new(1, 0))).and_then(|n| {
                (n.resolution == res && res >= 2).then(|| {
                    (0..res)
                    .map(|z| height_at(
                        *coord + IVec2::new(1, 0),
                        n,
                        1,
                        z,
                    ))
                    .collect()
                })
            });

        let top_row: Option<Vec<f32>> =
            lookup.get(&(*coord + IVec2::new(0, -1))).and_then(|n| {
                (n.resolution == res && res >= 2).then(|| {
                    (0..res)
                    .map(|x| height_at(
                        *coord + IVec2::new(0, -1),
                        n,
                        x,
                        res - 2,
                    ))
                    .collect()
                })
            });

        let bottom_row: Option<Vec<f32>> =
            lookup.get(&(*coord + IVec2::new(0, 1))).and_then(|n| {
                (n.resolution == res && res >= 2).then(|| {
                    (0..res)
                    .map(|x| height_at(
                        *coord + IVec2::new(0, 1),
                        n,
                        x,
                        1,
                    ))
                    .collect()
                })
            });

        let neighbors = NeighborHeights {
            left: left_col.as_deref(),
            right: right_col.as_deref(),
            top: top_row.as_deref(),
            bottom: bottom_row.as_deref(),
        };

        let heights = height_overrides
            .get(coord)
            .map(Vec::as_slice)
            .unwrap_or(&hm.heights);

        if let Some(mut mesh) = meshes.get_mut(mesh_handle) {
            *mesh = hm.build_mesh_with_heights(heights, &neighbors);
        }
    }
}

