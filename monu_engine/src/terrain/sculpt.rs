use super::heightmap::TerrainHeightmap;
use super::{TerrainBrush, TerrainBrushMode, TerrainChunk};
use crate::camera::FlyCamera;
use crate::gizmos::EditorGizmos;
use crate::settings::LevelSettings;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use big_space::prelude::CellCoord;
use std::collections::{HashMap, HashSet};

pub fn update_terrain_sculpting(
    time: Res<Time>,
    mouse: Res<ButtonInput<MouseButton>>,
    brush: Res<TerrainBrush>,
    settings: Res<LevelSettings>,
    window_q: Query<&Window, With<PrimaryWindow>>,
    cam_q: Query<(&Camera, &GlobalTransform, &CellCoord), With<FlyCamera>>,
    mut terrain_q: Query<(Entity, &TerrainChunk, &GlobalTransform, &mut TerrainHeightmap, &Mesh3d)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut gizmos: Gizmos<EditorGizmos>,
) {
    if !brush.enabled || brush.pointer_over_ui {
        return;
    }

    let Ok(window) = window_q.single() else { return };
    let Some(cursor_pos) = window.cursor_position() else { return };
    let Ok((camera, cam_gtf, cam_cell)) = cam_q.single() else { return };
    let Ok(ray) = camera.viewport_to_world(cam_gtf, cursor_pos) else { return };

    let chunk_size = settings.space.cell_edge_length;

    // 1. Ищем ближайшее пересечение луча с поверхностью любого загруженного чанка
    let mut best_hit: Option<(f32, Vec3, Vec2)> = None; // (dist_sq, render_world_pos, grid_xz)

    for (_, chunk, terrain_gtf, heightmap, _) in &terrain_q {
        let inv_mat = terrain_gtf.to_matrix().inverse();
        let local_origin = inv_mat.transform_point3(ray.origin);
        let local_dir = inv_mat.transform_vector3(*ray.direction).normalize_or_zero();

        if let Some(hit_local) = heightmap.raycast_local(local_origin, local_dir) {
            let hit_render = terrain_gtf.transform_point(hit_local);
            let dist_sq = ray.origin.distance_squared(hit_render);

            if best_hit.map_or(true, |(best_d, _, _)| dist_sq < best_d) {
                // Позиция точки в единой плоской системе сетки чанков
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

    // 2. Рисуем кольцо кисти и сетку рельефа на всех чанках, попадающих в радиус кисти
    let isometry = Isometry3d::new(
        hit_render + Vec3::Y * 0.15,
        Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
    );
    gizmos.circle(isometry, brush.radius, Color::srgb(0.2, 0.95, 0.5));

    let half_chunk = chunk_size * 0.5;
    for (_, chunk, terrain_gtf, heightmap, _) in &terrain_q {
        let chunk_center = Vec2::new(
            chunk.coord.x as f32 * chunk_size,
            chunk.coord.y as f32 * chunk_size,
        );
        let local_center = hit_grid_xz - chunk_center;

        // Проверяем пересечение AABB чанка и круга кисти
        if local_center.x.abs() <= half_chunk + brush.radius * 1.15
            && local_center.y.abs() <= half_chunk + brush.radius * 1.15
        {
            draw_brush_wireframe(&mut gizmos, heightmap, terrain_gtf, local_center, brush.radius);
        }
    }

    // 3. Применяем мазок кисти ко всем задетым чанкам одновременно
    if !mouse.pressed(MouseButton::Left) || mouse.pressed(MouseButton::Right) {
        return;
    }

    // Для Smooth снимаем высоты всех задетых чанков, чтобы сглаживание работало через границы
    let is_smooth = matches!(brush.mode, TerrainBrushMode::Smooth);
    let mut snapshots: HashMap<IVec2, (usize, Vec<f32>)> = HashMap::new();
    if is_smooth {
        for (_, chunk, _, hm, _) in &terrain_q {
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

    for (_, chunk, _, mut heightmap, _) in &mut terrain_q {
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
        }
    }

    if dirty_coords.is_empty() {
        return;
    }

    // 4. Синхронизируем граничные вершины между изменёнными чанками и пересобираем меши
    sync_dirty_seams(&dirty_coords, &mut terrain_q);

    for (_, chunk, _, heightmap, mesh_handle) in &mut terrain_q {
        if dirty_coords.contains(&chunk.coord) {
            if let Some(mut mesh) = meshes.get_mut(&mesh_handle.0) {
                *mesh = heightmap.build_mesh();
            }
        }
    }

    let _ = cam_cell;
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
    let step = hm.size_meters / (res - 1) as f32;
    let half = hm.size_meters * 0.5;
    let r2 = brush.radius * brush.radius;

    let min_x = (((center.x - brush.radius + half) / step).floor() as isize).clamp(0, (res - 1) as isize) as usize;
    let max_x = (((center.x + brush.radius + half) / step).ceil() as isize).clamp(0, (res - 1) as isize) as usize;
    let min_z = (((center.y - brush.radius + half) / step).floor() as isize).clamp(0, (res - 1) as isize) as usize;
    let max_z = (((center.y + brush.radius + half) / step).ceil() as isize).clamp(0, (res - 1) as isize) as usize;

    let mut modified = false;

    for z in min_z..=max_z {
        for x in min_x..=max_x {
            let pos = hm.grid_to_local(x, z);
            let dist_sq = pos.distance_squared(center);
            if dist_sq > r2 {
                continue;
            }

            let dist = dist_sq.sqrt();
            let norm_dist = (dist / brush.radius).clamp(0.0, 1.0);
            let falloff = brush.evaluate_falloff(norm_dist);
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
                    let avg = sample_smooth_across_chunks(coord, x as isize, z as isize, res, cur, snapshots);
                    cur + (avg - cur) * (falloff * 8.0 * dt).clamp(0.0, 1.0)
                }
            };

            hm.set(x, z, next);
            modified = true;
        }
    }

    modified
}

/// Чтение 3x3 окрестности для Smooth с переходом через границы соседних чанков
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

            // Если соседний чанк не загружен — берём ближайшую граничную вершину текущего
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

/// Гарантированное выравнивание граничных вершин между задетыми чанками
fn sync_dirty_seams(
    dirty_coords: &HashSet<IVec2>,
    terrain_q: &mut Query<(Entity, &TerrainChunk, &GlobalTransform, &mut TerrainHeightmap, &Mesh3d)>,
) {
    let mut edges: HashMap<IVec2, (usize, Vec<f32>)> = HashMap::new();
    for (_, chunk, _, hm, _) in terrain_q.iter() {
        edges.insert(chunk.coord, (hm.resolution, hm.heights.clone()));
    }

    for (_, chunk, _, mut hm, _) in terrain_q.iter_mut() {
        if !dirty_coords.contains(&chunk.coord) {
            continue;
        }

        let res = hm.resolution;
        // Стык с правым (+X)
        if let Some((r_res, r_h)) = edges.get(&(chunk.coord + IVec2::new(1, 0))) {
            if *r_res == res {
                for z in 0..res {
                    let v = (hm.get(res - 1, z) + r_h[z * res]) * 0.5;
                    hm.set(res - 1, z, v);
                }
            }
        }
        // Стык с левым (-X)
        if let Some((l_res, l_h)) = edges.get(&(chunk.coord + IVec2::new(-1, 0))) {
            if *l_res == res {
                for z in 0..res {
                    let v = (hm.get(0, z) + l_h[z * res + (res - 1)]) * 0.5;
                    hm.set(0, z, v);
                }
            }
        }
        // Стык с нижним (+Z)
        if let Some((b_res, b_h)) = edges.get(&(chunk.coord + IVec2::new(0, 1))) {
            if *b_res == res {
                for x in 0..res {
                    let v = (hm.get(x, res - 1) + b_h[x]) * 0.5;
                    hm.set(x, res - 1, v);
                }
            }
        }
        // Стык с верхним (-Z)
        if let Some((t_res, t_h)) = edges.get(&(chunk.coord + IVec2::new(0, -1))) {
            if *t_res == res {
                for x in 0..res {
                    let v = (hm.get(x, 0) + t_h[(res - 1) * res + x]) * 0.5;
                    hm.set(x, 0, v);
                }
            }
        }
    }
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
