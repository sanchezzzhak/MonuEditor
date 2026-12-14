use crate::engine::terrain::{
    generator::rebuild_meshes_seamless,
    DirtyChunk,
    TerrainChunk,
    TerrainHeightmap,
    TerrainId,
};
use crate::engine::settings::LevelSettings;
use crate::engine::scene::SceneDirtyState;
use crate::editor::{
    camera::FlyCamera,
    gizmos::EditorGizmos,
    history::EditorHistory,
    sculpting::{ActiveTerrain, TerrainBrush, TerrainBrushMode},
    viewport::{ActiveViewportTool, ViewportInteraction},
};

use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use big_space::prelude::CellCoord;
use std::collections::{HashMap, HashSet};

#[derive(Resource, Default)]
pub struct TerrainSculptStroke {
    terrain_id: Option<TerrainId>,
}


pub fn update_terrain_sculpting(
    mouse: Res<ButtonInput<MouseButton>>,
    time: Res<Time>,
    settings: Res<LevelSettings>,
    brush: Res<TerrainBrush>,
    interaction: Res<ViewportInteraction>,
    active_terrain: Res<ActiveTerrain>,
    mut history: ResMut<EditorHistory>,
    mut meshes: ResMut<Assets<Mesh>>,
    window_q: Query<&Window, With<PrimaryWindow>>,
    cam_q: Query<(&Camera, &GlobalTransform, &CellCoord), With<FlyCamera>>,
    mut terrain_q: Query<(
        Entity,
        &TerrainChunk,
        &GlobalTransform,
        &mut TerrainHeightmap,
        &Mesh3d,
    )>,
    mut gizmos: Gizmos<EditorGizmos>,
    mut commands: Commands,
    mut dirty_state: ResMut<SceneDirtyState>,
    mut stroke: ResMut<TerrainSculptStroke>,
) {
    let tool_active =
        interaction.is_tool_active(ActiveViewportTool::TerrainSculpt, &mouse);

    let active_id = active_terrain.id;

    // Завершаем мазок при отпускании кнопки,
    // переключении инструмента или смене активного Terrain.
    let should_finish = !tool_active
        || !brush.enabled
        || brush.pointer_over_ui
        || !mouse.pressed(MouseButton::Left)
        || stroke.terrain_id != active_id;

    if should_finish {
        if let Some(previous_id) = stroke.terrain_id.take() {
            let changed = history.commit_heights(
                previous_id,
                terrain_q.iter().filter_map(|(_, chunk, _, hm, _)| {
                    (chunk.terrain_id == previous_id)
                    .then_some((chunk.coord, hm))
                }),
            );

            if changed {
                dirty_state.mark_dirty();
            }
        }
    }

    if !tool_active || !brush.enabled || brush.pointer_over_ui {
        return;
    }

    let Some(terrain_id) = active_id else {
        return;
    };

    // Начинаем транзакцию один раз на новый мазок.
    if mouse.pressed(MouseButton::Left)
        && stroke.terrain_id.is_none()
        && !history.has_pending()
    {
        history.begin_heights(
            terrain_id,
            "Sculpt Terrain",
            terrain_q.iter().filter_map(|(_, chunk, _, hm, _)| {
                (chunk.terrain_id == terrain_id)
                .then_some((chunk.coord, hm))
            }),
        );

        stroke.terrain_id = Some(terrain_id);
    }

    let Ok(window) = window_q.single() else { return };
    let Some(cursor_pos) = window.cursor_position() else { return };
    let Ok((camera, cam_gtf, _cam_cell)) = cam_q.single() else { return };
    let Ok(ray) = camera.viewport_to_world(cam_gtf, cursor_pos) else { return };

    let chunk_size = settings.space.cell_edge_length;

    // Ищем ближайшее пересечение луча с поверхностью любого загруженного чанка
    let mut best_hit: Option<(f32, Vec3, Vec2)> = None;

    for (_, chunk, terrain_gtf, heightmap, _) in &terrain_q {
        if chunk.terrain_id != terrain_id {
            continue;
        }
        let inv_mat = terrain_gtf.to_matrix().inverse();
        let local_origin = inv_mat.transform_point3(ray.origin);
        let local_dir = inv_mat.transform_vector3(*ray.direction).normalize_or_zero();

        if let Some(hit_local) = heightmap.raycast_local(local_origin, local_dir) {
            let hit_render = terrain_gtf.transform_point(hit_local);
            let dist_sq = ray.origin.distance_squared(hit_render);

            if best_hit.map_or(true, |(best_d, _, _)| dist_sq < best_d) {
                let grid_xz = Vec2::new(
                    chunk.coord.x as f32 * chunk_size + hit_local.x,
                    chunk.coord.y as f32 * chunk_size + hit_local.z,
                );
                best_hit = Some((dist_sq, hit_render, grid_xz));
            }
        }
    }

    let Some((_, hit_render, hit_grid_xz)) = best_hit else {
        return;
    };

    //  Рисуем кольцо кисти и локальную топографическую сетку вокруг курсора
    let isometry = Isometry3d::new(
        hit_render + Vec3::Y * 0.15,
        Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
    );
    gizmos.circle(isometry, brush.radius, Color::srgb(0.2, 0.95, 0.5));

    let half_chunk = chunk_size * 0.5;
    for (_, chunk, terrain_gtf, heightmap, _) in &terrain_q {
        if chunk.terrain_id != terrain_id {
            continue;
        }
        let chunk_center = Vec2::new(
            chunk.coord.x as f32 * chunk_size,
            chunk.coord.y as f32 * chunk_size,
        );
        let local_center = hit_grid_xz - chunk_center;

        if local_center.x.abs() <= half_chunk + brush.radius * 1.15
            && local_center.y.abs() <= half_chunk + brush.radius * 1.15
        {
            draw_brush_wireframe(&mut gizmos, heightmap, terrain_gtf, local_center, brush.radius);
        }
    }

    // Применяем мазок кисти ко всем задетым чанкам
    if !mouse.pressed(MouseButton::Left) || mouse.pressed(MouseButton::Right) {
        return;
    }

    // применение кисти
    let is_smooth = matches!(brush.mode, TerrainBrushMode::Smooth);
    let mut snapshots: HashMap<IVec2, (usize, Vec<f32>)> = HashMap::new();
    if is_smooth {
        for (_, chunk, _, hm, _) in &terrain_q {
            if chunk.terrain_id != terrain_id {
                continue;
            }
            let chunk_center = Vec2::new(
                chunk.coord.x as f32 * chunk_size,
                chunk.coord.y as f32 * chunk_size,
            );
            let local_center = hit_grid_xz - chunk_center;
            if local_center.x.abs() <= half_chunk + brush.radius + 10.0
                && local_center.y.abs() <= half_chunk + brush.radius + 10.0
            {
                snapshots.insert(chunk.coord, (hm.resolution, hm.heights.clone()));
            }
        }
    }

    let mut dirty_coords: HashSet<IVec2> = HashSet::new();

    for (ent, chunk, _, mut heightmap, _) in &mut terrain_q {
        if chunk.terrain_id != terrain_id {
            continue;
        }
        let chunk_center = Vec2::new(
            chunk.coord.x as f32 * chunk_size,
            chunk.coord.y as f32 * chunk_size,
        );
        let local_center = hit_grid_xz - chunk_center;

        if local_center.x.abs() > half_chunk + brush.radius
            || local_center.y.abs() > half_chunk + brush.radius
        {
            continue;
        }

        let changed = apply_brush_stroke(
            &mut heightmap,
            chunk.coord,
            local_center,
            &brush,
            &snapshots,
            time.delta_secs(),
        );

        if changed {
            dirty_coords.insert(chunk.coord);
            commands.entity(ent).insert(DirtyChunk);
        }
    }

    if dirty_coords.is_empty() {
        return;
    }

    let seam_coords = sync_dirty_seams(
        terrain_id,
        &dirty_coords,
        &mut terrain_q,
    );

    dirty_coords.extend(seam_coords);

    // Все затронутые чанки помечаем для обновления.
    for (ent, chunk, _, _, _) in &terrain_q {
        if chunk.terrain_id == terrain_id
            && dirty_coords.contains(&chunk.coord)
        {
            commands.entity(ent).insert(DirtyChunk);
        }
    }

    // Снимок для перестроения мешей.
    let snapshot: Vec<_> = terrain_q
        .iter()
        .filter(|(_, c, _, _, _)| c.terrain_id == terrain_id)
        .map(|(_, c, _, hm, m)| (c.coord, &*hm, m.0.clone()))
        .collect();

    rebuild_meshes_seamless(&dirty_coords, &snapshot, &mut meshes);
}


fn apply_brush_stroke(
    hm: &mut TerrainHeightmap,
    coord: IVec2,
    center: Vec2,
    brush: &TerrainBrush,
    snapshots: &HashMap<IVec2, (usize, Vec<f32>)>,
    dt: f32,
) -> bool {
    let res = hm.resolution;

    if res < 2
        || !brush.radius.is_finite()
        || brush.radius <= f32::EPSILON
        || !dt.is_finite()
        || dt <= 0.0
    {
        return false;
    }

    let step = hm.size_meters / (res - 1) as f32;

    if !step.is_finite() || step <= f32::EPSILON {
        return false;
    }

    let half = hm.size_meters * 0.5;
    let r2 = brush.radius * brush.radius;

    let min_x = (((center.x - brush.radius + half) / step).floor() as isize)
        .clamp(0, (res - 1) as isize) as usize;
    let max_x = (((center.x + brush.radius + half) / step).ceil() as isize)
        .clamp(0, (res - 1) as isize) as usize;
    let min_z = (((center.y - brush.radius + half) / step).floor() as isize)
        .clamp(0, (res - 1) as isize) as usize;
    let max_z = (((center.y + brush.radius + half) / step).ceil() as isize)
        .clamp(0, (res - 1) as isize) as usize;

    let mut modified = false;

    let active_stamp = brush.active_stamp.and_then(|i| brush.stamps.get(i));
    let (sin_r, cos_r) = brush.stamp_rotation.sin_cos();

    for z in min_z..=max_z {
        for x in min_x..=max_x {
            let pos = hm.grid_to_local(x, z);
            let offset = pos - center;
            let dist_sq = offset.length_squared();

            if dist_sq > r2 {
                continue;
            }

            let norm_dist = (dist_sq.sqrt() / brush.radius).clamp(0.0, 1.0);
            let radial_falloff = brush.evaluate_falloff(norm_dist);

            let stamp_weight = if let Some(stamp) = active_stamp {
                let rx = offset.x * cos_r - offset.y * sin_r;
                let rz = offset.x * sin_r + offset.y * cos_r;

                let u = (rx / brush.radius) * 0.5 + 0.5;
                let v = (rz / brush.radius) * 0.5 + 0.5;

                stamp.mask.sample_bilinear(u, v)
            } else {
                1.0
            };

            let falloff = radial_falloff * stamp_weight;
            let delta = brush.strength * falloff * dt;

            let cur = hm.get(x, z);

            let next = match brush.mode {
                TerrainBrushMode::Raise => cur + delta,
                TerrainBrushMode::Lower => cur - delta,
                TerrainBrushMode::Flatten => {
                    let diff = brush.target_height - cur;
                    cur + diff * (falloff * 5.0 * dt).clamp(0.0, 1.0)
                }
                TerrainBrushMode::Smooth => {
                    let avg = sample_smooth_across_chunks(
                        coord,
                        x as isize,
                        z as isize,
                        res,
                        cur,
                        snapshots,
                    );

                    cur + (avg - cur) * (falloff * 8.0 * dt).clamp(0.0, 1.0)
                }
            };

            // Не записываем невалидные и неизменившиеся значения.
            if !next.is_finite() || next == cur {
                continue;
            }

            hm.set(x, z, next);
            modified = true;
        }
    }

    modified
}


fn sample_smooth_across_chunks(
    coord: IVec2,
    x: isize,
    z: isize,
    res: usize,
    fallback: f32,
    snapshots: &HashMap<IVec2, (usize, Vec<f32>)>,
) -> f32 {
    let max_idx = (res - 1) as isize;
    let mut sum = 0.0;
    let mut count = 0.0;

    for oz in (z - 1)..=(z + 1) {
        for ox in (x - 1)..=(x + 1) {
            let mut target_coord = coord;
            let mut sx = ox;
            let mut sz = oz;

            if sx < 0 {
                target_coord.x -= 1;
                sx = max_idx - 1;
            } else if sx > max_idx {
                target_coord.x += 1;
                sx = 1;
            }

            if sz < 0 {
                target_coord.y -= 1;
                sz = max_idx - 1;
            } else if sz > max_idx {
                target_coord.y += 1;
                sz = 1;
            }

            if let Some((s_res, heights)) = snapshots.get(&target_coord) {
                if *s_res == res {
                    sum += heights[sz as usize * res + sx as usize];
                    count += 1.0;
                    continue;
                }
            }

            if let Some((s_res, heights)) = snapshots.get(&coord) {
                if *s_res == res {
                    let cx = ox.clamp(0, max_idx) as usize;
                    let cz = oz.clamp(0, max_idx) as usize;
                    sum += heights[cz * res + cx];
                    count += 1.0;
                }
            }
        }
    }

    if count > 0.0 { sum / count } else { fallback }
}

fn sync_dirty_seams(
    terrain_id: TerrainId,
    dirty_coords: &HashSet<IVec2>,
    terrain_q: &mut Query<(
        Entity,
        &TerrainChunk,
        &GlobalTransform,
        &mut TerrainHeightmap,
        &Mesh3d,
    )>,
) -> HashSet<IVec2> {
    let mut heights: HashMap<IVec2, (usize, Vec<f32>)> = HashMap::new();

    for (_, chunk, _, hm, _) in terrain_q.iter() {
        if chunk.terrain_id == terrain_id {
            heights.insert(
                chunk.coord,
                (hm.resolution, hm.heights.clone()),
            );
        }
    }

    // Сохраняем изменения для обеих сторон каждого стыка.
    let mut updates: HashMap<IVec2, HashMap<usize, f32>> =
        HashMap::new();

    let mut affected = HashSet::new();

    for (&coord, (res, data)) in &heights {
        if *res < 2 {
            continue;
        }

        let neighbors = [
            (IVec2::new(1, 0), true),
            (IVec2::new(0, 1), false),
        ];

        for (offset, horizontal) in neighbors {
            let neighbor_coord = coord + offset;

            if !dirty_coords.contains(&coord)
                && !dirty_coords.contains(&neighbor_coord)
            {
                continue;
            }

            let Some((neighbor_res, neighbor_data)) =
                heights.get(&neighbor_coord)
                else {
                    continue;
                };

            if neighbor_res != res {
                continue;
            }

            for i in 0..*res {
                let (index_a, index_b) = if horizontal {
                    (
                        i * res + (res - 1),
                        i * res,
                    )
                } else {
                    (
                        (res - 1) * res + i,
                        i,
                    )
                };

                let value = (
                    data[index_a] + neighbor_data[index_b]
                ) * 0.5;

                updates
                    .entry(coord)
                    .or_default()
                    .insert(index_a, value);

                updates
                    .entry(neighbor_coord)
                    .or_default()
                    .insert(index_b, value);
            }

            affected.insert(coord);
            affected.insert(neighbor_coord);
        }
    }

    // Отдельно синхронизируем углы, где сходятся до четырёх чанков.
    let mut corner_groups: HashMap<
        (i64, i64, usize),
        Vec<(IVec2, usize, f32)>,
        > = HashMap::new();

    for (&coord, (res, data)) in &heights {
        if *res < 2 {
            continue;
        }

        let last = res - 1;

        let corners = [
            (0usize, 0usize),
            (last, 0),
            (0, last),
            (last, last),
        ];

        for (x, z) in corners {
            let world_x = coord.x as i64 * last as i64 + x as i64;
            let world_z = coord.y as i64 * last as i64 + z as i64;
            let index = z * res + x;

            corner_groups
                .entry((world_x, world_z, *res))
                .or_default()
                .push((coord, index, data[index]));
        }
    }

    for group in corner_groups.values() {
        // Не трогаем углы, не связанные с текущей лепкой.
        if !group.iter().any(|(coord, _, _)| dirty_coords.contains(coord)) {
            continue;
        }

        if group.len() < 2 {
            continue;
        }

        let average = group.iter()
            .map(|(_, _, value)| *value)
            .sum::<f32>() / group.len() as f32;

        for (coord, index, _) in group {
            updates
                .entry(*coord)
                .or_default()
                .insert(*index, average);

            affected.insert(*coord);
        }
    }     

    // Применяем одинаковые значения к обеим сторонам стыков.
    for (_, chunk, _, mut hm, _) in terrain_q.iter_mut() {
        if chunk.terrain_id != terrain_id {
            continue;
        }

        let Some(chunk_updates) = updates.get(&chunk.coord) else {
            continue;
        };

        let res = hm.resolution;

        for (&index, &value) in chunk_updates {
            let x = index % res;
            let z = index / res;

            hm.set(x, z, value);
        }
    }

    affected
}

fn draw_brush_wireframe(
    gizmos: &mut Gizmos<EditorGizmos>,
    hm: &TerrainHeightmap,
    terrain_gtf: &GlobalTransform,
    center: Vec2,
    radius: f32,
) {
    let res = hm.resolution;
    let step = hm.size_meters / (res - 1) as f32;
    let half = hm.size_meters * 0.5;
    let r_vis = radius * 1.15;
    let r2 = r_vis * r_vis;
    let min_x = (((center.x - r_vis + half) / step).floor() as isize).clamp(0, (res - 2) as isize) as usize;
    let max_x = (((center.x + r_vis + half) / step).ceil() as isize).clamp(0, (res - 2) as isize) as usize;
    let min_z = (((center.y - r_vis + half) / step).floor() as isize).clamp(0, (res - 2) as isize) as usize;
    let max_z = (((center.y + r_vis + half) / step).ceil() as isize).clamp(0, (res - 2) as isize) as usize;
    let stride = (((max_x - min_x).max(max_z - min_z)) / 24).max(1);
    let wire_color = Color::srgba(0.85, 0.95, 1.0, 0.35);
    let lift = Vec3::Y * 0.06;
    let mut z = min_z;
    while z <= max_z {
        let mut x = min_x;
        while x <= max_x {
            let p0_2d = hm.grid_to_local(x, z);
            if p0_2d.distance_squared(center) <= r2 {
                let nx = (x + stride).min(res - 1);
                let nz = (z + stride).min(res - 1);
                let p0 = terrain_gtf.transform_point(Vec3::new(p0_2d.x, hm.get(x, z), p0_2d.y)) + lift;
                let px_2d = hm.grid_to_local(nx, z);
                let px = terrain_gtf.transform_point(Vec3::new(px_2d.x, hm.get(nx, z), px_2d.y)) + lift;
                let pz_2d = hm.grid_to_local(x, nz);
                let pz = terrain_gtf.transform_point(Vec3::new(pz_2d.x, hm.get(x, nz), pz_2d.y)) + lift;
                gizmos.line(p0, px, wire_color);
                gizmos.line(p0, pz, wire_color);
            }
            x += stride;
        }
        z += stride;
    }
}
