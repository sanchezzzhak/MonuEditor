use super::heightmap::{NeighborHeights, TerrainHeightmap};
use super::{TerrainId, TerrainChunk};
use bevy::prelude::*;
use std::collections::{HashMap, HashSet};

use bevy::mesh::VertexAttributeValues;

/// Режим обновления геометрии чанков при редактировании.
#[derive(Resource, Debug, Clone)]
pub struct TerrainRenderMode {
    /// false = полная перестройка меша каждый кадр, true = быстрая мутация вершин на месте + авто-запекание.
    pub gpu_sculpt_enabled: bool,
    pub bake_delay_secs: f32,
}

impl Default for TerrainRenderMode {
    fn default() -> Self {
        Self {
            gpu_sculpt_enabled: true,
            bake_delay_secs: 0.35,
        }
    }
}

/// Маркер чанка, ожидающего полного запекания меша (AABB, вырезы) после завершения штриха.
#[derive(Component)]
pub struct GpuActiveChunk {
    pub bake_timer: f32,
}

#[derive(bevy::ecs::system::SystemParam)]
pub struct GpuTerrainParams<'w> {
    pub mode: Res<'w, TerrainRenderMode>,
}

fn fast_update_mesh_in_place(
    mesh: &mut Mesh,
    hm: &TerrainHeightmap,
    neighbors: &NeighborHeights,
) -> bool {
    let res = hm.resolution;
    let vert_count = res * res;
    let step = hm.size_meters / (res - 1) as f32;

    let Some(VertexAttributeValues::Float32x3(positions)) =
        mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION)
        else {
            return false;
        };
    if positions.len() < vert_count {
        return false;
    }

    for z in 0..res {
        for x in 0..res {
            positions[z * res + x][1] = hm.get(x, z);
        }
    }

    let Some(VertexAttributeValues::Float32x3(normals)) =
        mesh.attribute_mut(Mesh::ATTRIBUTE_NORMAL)
        else {
            return false;
        };
    if normals.len() < vert_count {
        return false;
    }

    for z in 0..res {
        for x in 0..res {
            let idx = z * res + x;
            let py = hm.get(x, z);

            let hl = if x > 0 {
                hm.get(x - 1, z)
            } else {
                neighbors.left.and_then(|c| c.get(z).copied()).unwrap_or(py)
            };
            let hr = if x + 1 < res {
                hm.get(x + 1, z)
            } else {
                neighbors.right.and_then(|c| c.get(z).copied()).unwrap_or(py)
            };
            let hd = if z > 0 {
                hm.get(x, z - 1)
            } else {
                neighbors.top.and_then(|r| r.get(x).copied()).unwrap_or(py)
            };
            let hu = if z + 1 < res {
                hm.get(x, z + 1)
            } else {
                neighbors.bottom.and_then(|r| r.get(x).copied()).unwrap_or(py)
            };

            let n = Vec3::new(hl - hr, 2.0 * step, hd - hu).normalize_or_zero();
            normals[idx] = n.to_array();
        }
    }

    true
}

pub fn tick_and_bake_gpu_chunks(
    mut commands: Commands,
    time: Res<Time>,
    mouse: Res<ButtonInput<MouseButton>>,
    mode: Res<TerrainRenderMode>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut chunks_q: Query<(
        Entity,
        &TerrainChunk,
        &TerrainHeightmap,
        &mut Mesh3d,
        Option<&mut GpuActiveChunk>,
    )>,
) {
    let holding_mouse = mouse.pressed(MouseButton::Left);
    let dt = time.delta_secs();

    let mut to_bake_by_terrain: HashMap<TerrainId, HashSet<IVec2>> = HashMap::new();
    let mut finished_entities = Vec::new();

    for (entity, chunk, _, _, active_opt) in &mut chunks_q {
        let Some(mut active) = active_opt else {
            continue;
        };

        if !mode.gpu_sculpt_enabled {
            to_bake_by_terrain
                .entry(chunk.terrain_id)
                .or_default()
                .insert(chunk.coord);
            finished_entities.push(entity);
            continue;
        }

        if holding_mouse {
            active.bake_timer = mode.bake_delay_secs;
            continue;
        }

        active.bake_timer -= dt;
        if active.bake_timer.is_sign_negative() {
            to_bake_by_terrain
                .entry(chunk.terrain_id)
                .or_default()
                .insert(chunk.coord);
            finished_entities.push(entity);
        }
    }

    if finished_entities.is_empty() {
        return;
    }

    for entity in finished_entities {
        commands.entity(entity).remove::<GpuActiveChunk>();
    }

    for (terrain_id, coords) in to_bake_by_terrain {
        let snapshot: Vec<_> = chunks_q
            .iter()
            .filter(|(_, c, _, _, _)| c.terrain_id == terrain_id)
            .map(|(_, c, hm, m, _)| (c.coord, hm, m.0.clone()))
            .collect();

        rebuild_meshes_seamless(&coords, &snapshot, &mut meshes);
    }
}

pub fn update_chunks_visual(
    commands: &mut Commands,
    gpu: &mut GpuTerrainParams,
    meshes: &mut Assets<Mesh>,
    terrain_id: TerrainId,
    dirty_coords: &HashSet<IVec2>,
    terrain_q: &mut Query<(
        Entity,
        &TerrainChunk,
        &GlobalTransform,
        &mut TerrainHeightmap,
        &mut Mesh3d,
        Option<&mut MeshMaterial3d<crate::engine::materials::GraphMaterial>>,
        Option<&mut GpuActiveChunk>,
    )>,
) {
    if dirty_coords.is_empty() {
        return;
    }

    if !gpu.mode.gpu_sculpt_enabled {
        let snapshot: Vec<_> = terrain_q
            .iter()
            .filter(|(_, c, _, _, _, _, _)| c.terrain_id == terrain_id)
            .map(|(_, c, _, hm, m, _, _)| (c.coord, &*hm, m.0.clone()))
            .collect();
        rebuild_meshes_seamless(dirty_coords, &snapshot, meshes);
        return;
    }

    let hm_map: HashMap<IVec2, TerrainHeightmap> = terrain_q
        .iter()
        .filter(|(_, c, _, _, _, _, _)| c.terrain_id == terrain_id)
        .map(|(_, c, _, hm, _, _, _)| (c.coord, (*hm).clone()))
        .collect();

    let mut fallback_coords = HashSet::new();

    for (entity, chunk, _, hm, mesh3d, _, mut active_opt) in terrain_q.iter_mut() {
        if chunk.terrain_id != terrain_id || !dirty_coords.contains(&chunk.coord) {
            continue;
        }

        let res = hm.resolution;
        let get_n = |off: IVec2| hm_map.get(&(chunk.coord + off)).filter(|n| n.resolution == res);
        let left = get_n(IVec2::new(-1, 0))
            .map(|n| (0..res).map(|z| n.get(res - 2, z)).collect::<Vec<_>>());
        let right = get_n(IVec2::new(1, 0))
            .map(|n| (0..res).map(|z| n.get(1, z)).collect::<Vec<_>>());
        let top = get_n(IVec2::new(0, -1))
            .map(|n| (0..res).map(|x| n.get(x, res - 2)).collect::<Vec<_>>());
        let bottom = get_n(IVec2::new(0, 1))
            .map(|n| (0..res).map(|x| n.get(x, 1)).collect::<Vec<_>>());

        let neighbors = NeighborHeights {
            left: left.as_deref(),
            right: right.as_deref(),
            top: top.as_deref(),
            bottom: bottom.as_deref(),
        };

        let updated = meshes
            .get_mut(&mesh3d.0)
            .is_some_and(|mut mesh| fast_update_mesh_in_place(&mut mesh, &hm, &neighbors));

        if updated {
            if let Some(ref mut active) = active_opt {
                active.bake_timer = gpu.mode.bake_delay_secs;
            } else {
                commands.entity(entity).insert(GpuActiveChunk {
                    bake_timer: gpu.mode.bake_delay_secs,
                });
            }
        } else {
            fallback_coords.insert(chunk.coord);
        }
    }

    if !fallback_coords.is_empty() {
        let snapshot: Vec<_> = terrain_q
            .iter()
            .filter(|(_, c, _, _, _, _, _)| c.terrain_id == terrain_id)
            .map(|(_, c, _, hm, m, _, _)| (c.coord, &*hm, m.0.clone()))
            .collect();
        rebuild_meshes_seamless(&fallback_coords, &snapshot, meshes);
    }
}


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

/// Выравнивает краевые высоты чанков из `target_coords` по их загруженным соседям.
pub fn sync_seams_for_coords<'a>(
    target_coords: &HashSet<IVec2>,
    chunks: impl IntoIterator<Item = (IVec2, Mut<'a, TerrainHeightmap>)>,
) {
    let mut all_chunks: Vec<(IVec2, Mut<'a, TerrainHeightmap>)> = chunks.into_iter().collect();
    let edges: HashMap<IVec2, (usize, Vec<f32>)> = all_chunks
        .iter()
        .map(|(coord, hm)| (*coord, (hm.resolution, hm.heights.clone())))
        .collect();

    for (coord, hm) in &mut all_chunks {
        if !target_coords.contains(coord) {
            continue;
        }
        let res = hm.resolution;

        if let Some((_r_res, r_h)) = edges.get(&(*coord + IVec2::X)).filter(|(r, _)| *r == res) {
            for z in 0..res {
                let v = (hm.get(res - 1, z) + r_h[z * res]) * 0.5;
                hm.set(res - 1, z, v);
            }
        }
        if let Some((_l_res, l_h)) = edges.get(&(*coord + IVec2::NEG_X)).filter(|(r, _)| *r == res) {
            for z in 0..res {
                let v = (hm.get(0, z) + l_h[z * res + (res - 1)]) * 0.5;
                hm.set(0, z, v);
            }
        }
        if let Some((_b_res, b_h)) = edges.get(&(*coord + IVec2::Y)).filter(|(r, _)| *r == res) {
            for x in 0..res {
                let v = (hm.get(x, res - 1) + b_h[x]) * 0.5;
                hm.set(x, res - 1, v);
            }
        }
        if let Some((_t_res, t_h)) = edges.get(&(*coord + IVec2::NEG_Y)).filter(|(r, _)| *r == res) {
            for x in 0..res {
                let v = (hm.get(x, 0) + t_h[(res - 1) * res + x]) * 0.5;
                hm.set(x, 0, v);
            }
        }
    }
}

/// Узкий мутабельный контекст для обновления мешей (быстрый in-place или полный rebuild).
#[derive(bevy::ecs::system::SystemParam)]
pub struct TerrainVisualUpdater<'w, 's> {
    pub mode: Res<'w, TerrainRenderMode>,
    pub meshes: ResMut<'w, Assets<Mesh>>,
    pub commands: Commands<'w, 's>,
}

impl<'w, 's> TerrainVisualUpdater<'w, 's> {
    pub fn apply(
        &mut self,
        terrain_id: TerrainId,
        coords: &HashSet<IVec2>,
        terrain_q: &mut Query<(
            Entity,
            &TerrainChunk,
            &GlobalTransform,
            &mut TerrainHeightmap,
            &mut Mesh3d,
            Option<&mut GpuActiveChunk>,
        )>,
    ) {
        if coords.is_empty() {
            return;
        }

        if !self.mode.gpu_sculpt_enabled {
            let snapshot: Vec<_> = terrain_q
                .iter()
                .filter(|(_, c, _, _, _, _)| c.terrain_id == terrain_id)
                .map(|(_, c, _, hm, m, _)| (c.coord, &*hm, m.0.clone()))
                .collect();
            rebuild_meshes_seamless(coords, &snapshot, &mut self.meshes);
            return;
        }

        let hm_map: HashMap<IVec2, TerrainHeightmap> = terrain_q
            .iter()
            .filter(|(_, c, _, _, _, _)| c.terrain_id == terrain_id)
            .map(|(_, c, _, hm, _, _)| (c.coord, (*hm).clone()))
            .collect();

        let mut fallback = HashSet::new();
        for (entity, chunk, _, hm, mesh3d, mut active_opt) in terrain_q.iter_mut() {
            if chunk.terrain_id != terrain_id || !coords.contains(&chunk.coord) {
                continue;
            }
            let res = hm.resolution;
            let get_n = |off: IVec2| hm_map.get(&(chunk.coord + off)).filter(|n| n.resolution == res);
            let left = get_n(IVec2::NEG_X).map(|n| (0..res).map(|z| n.get(res - 2, z)).collect::<Vec<_>>());
            let right = get_n(IVec2::X).map(|n| (0..res).map(|z| n.get(1, z)).collect::<Vec<_>>());
            let top = get_n(IVec2::NEG_Y).map(|n| (0..res).map(|x| n.get(x, res - 2)).collect::<Vec<_>>());
            let bottom = get_n(IVec2::Y).map(|n| (0..res).map(|x| n.get(x, 1)).collect::<Vec<_>>());

            let neighbors = NeighborHeights {
                left: left.as_deref(),
                right: right.as_deref(),
                top: top.as_deref(),
                bottom: bottom.as_deref(),
            };

            let updated = self
                .meshes
                .get_mut(&mesh3d.0)
                .is_some_and(|mut mesh| fast_update_mesh_in_place(&mut mesh, &hm, &neighbors));

            if updated {
                if let Some(ref mut active) = active_opt {
                    active.bake_timer = self.mode.bake_delay_secs;
                } else {
                    self.commands.entity(entity).insert(GpuActiveChunk {
                        bake_timer: self.mode.bake_delay_secs,
                    });
                }
            } else {
                fallback.insert(chunk.coord);
            }
        }

        if !fallback.is_empty() {
            let snapshot: Vec<_> = terrain_q
                .iter()
                .filter(|(_, c, _, _, _, _)| c.terrain_id == terrain_id)
                .map(|(_, c, _, hm, m, _)| (c.coord, &*hm, m.0.clone()))
                .collect();
            rebuild_meshes_seamless(&fallback, &snapshot, &mut self.meshes);
        }
    }
}


