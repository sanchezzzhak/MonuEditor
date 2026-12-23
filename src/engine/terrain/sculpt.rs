use super::generator::rebuild_meshes_seamless;
use super::heightmap::TerrainHeightmap;
use super::{
    ActiveTerrain, DirtyChunk, TerrainBrush, TerrainBrushMode,
    TerrainChunk, TerrainErosionMode, TerrainErosionState,
};
use crate::engine::camera::FlyCamera;
use crate::engine::gizmos::EditorGizmos;
use crate::engine::settings::LevelSettings;
use crate::engine::history::EditorHistory;
use crate::engine::interaction::{ActiveViewportTool, ViewportInteraction};

use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use big_space::prelude::CellCoord;
use std::collections::{HashMap, HashSet};


pub fn update_terrain_sculpting(
    mouse: Res<ButtonInput<MouseButton>>,
    keyboard: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    settings: Res<LevelSettings>,
    mut brush: ResMut<TerrainBrush>,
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
        &mut Mesh3d,
        Option<&mut MeshMaterial3d<crate::engine::materials::GraphMaterial>>,
        Option<&mut super::generator::GpuActiveChunk>,
    )>,
    mut gizmos: Gizmos<EditorGizmos>,
    mut commands: Commands,
    mut erosion: ResMut<TerrainErosionState>,
    mut gpu_render: super::generator::GpuTerrainParams,
) {
    let Some(terrain_id) = active_terrain.id else {
        return;
    };
    if !interaction.is_tool_active(ActiveViewportTool::TerrainSculpt, &mouse) {
        return;
    }

    let Ok(window) = window_q.single() else { return };
    let Some(cursor_pos) = window.cursor_position() else { return };
    let Ok((camera, cam_gtf, _cam_cell)) = cam_q.single() else { return };
    let Ok(ray) = camera.viewport_to_world(cam_gtf, cursor_pos) else { return };

    let chunk_size = settings.space.cell_edge_length;

    let mut best_hit: Option<(f32, Vec3, Vec2)> = None;

    for (_, chunk, terrain_gtf, heightmap, _, _, _) in &terrain_q {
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

    // Автоповорот штампа по направлению движения курсора
    if brush.active_stamp.is_some() && brush.follow_stroke_direction {
        if let Some(prev_pos) = brush.last_stroke_pos {
            let move_vec = hit_grid_xz - prev_pos;
            if move_vec.length_squared() > 0.25 {
                let target_angle = (-move_vec.x).atan2(move_vec.y);
                let diff = (target_angle - brush.stamp_rotation + std::f32::consts::PI)
                    .rem_euclid(std::f32::consts::TAU)
                    - std::f32::consts::PI;
                brush.stamp_rotation =
                    (brush.stamp_rotation + diff * 0.35).rem_euclid(std::f32::consts::TAU);
                brush.last_stroke_pos = Some(hit_grid_xz);
            }
        } else {
            brush.last_stroke_pos = Some(hit_grid_xz);
        }
    } else {
        brush.last_stroke_pos = None;
    }


    let shift_pressed =
        keyboard.pressed(KeyCode::ShiftLeft) || keyboard.pressed(KeyCode::ShiftRight);

    // Кольцо кисти
    let isometry = Isometry3d::new(
        hit_render + Vec3::Y * 0.15,
        Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
    );
    gizmos.circle(isometry, brush.radius, Color::srgb(0.2, 0.95, 0.5));

    // Стрелка ориентации штампа (показывает направление оси V маски при повороте)
    if brush.active_stamp.is_some() {
        let (sin_r, cos_r) = brush.stamp_rotation.sin_cos();
        let dir = Vec3::new(-sin_r, 0.0, cos_r);
        let start = hit_render + Vec3::Y * 0.25;
        let end = start + dir * brush.radius;
        let side = Vec3::new(cos_r, 0.0, sin_r) * (brush.radius * 0.12);
        let arrow_color = Color::srgb(1.0, 0.65, 0.15);

        gizmos.line(start, end, arrow_color);
        gizmos.line(end, end - dir * (brush.radius * 0.2) + side, arrow_color);
        gizmos.line(end, end - dir * (brush.radius * 0.2) - side, arrow_color);
    }

    // 3D-предпросмотр сетки и формы штампа на земле
    let half_chunk = chunk_size * 0.5;
    for (_, chunk, terrain_gtf, heightmap, _, _, _) in &terrain_q {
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
            draw_brush_wireframe(
                &mut gizmos,
                heightmap,
                terrain_gtf,
                local_center,
                &brush,
                shift_pressed,
            );
        }
    }

    if mouse.just_pressed(MouseButton::Left) {
        history.begin_heights(
            terrain_id,
            "Sculpt Terrain",
            terrain_q.iter().filter_map(|(_, c, _, hm, _, _, _)| {
                (c.terrain_id == terrain_id).then_some((c.coord, hm))
            }),
        );
    } else if !mouse.pressed(MouseButton::Left) {
        history.commit_heights(
            terrain_id,
            terrain_q.iter().filter_map(|(_, c, _, hm, _, _, _)| {
                (c.terrain_id == terrain_id).then_some((c.coord, hm))
            }),
        );
    }

    let is_single_stamp = brush.active_stamp.is_some() && brush.use_stamp_single_click;
    let should_apply = if is_single_stamp {
        mouse.just_pressed(MouseButton::Left) && !mouse.pressed(MouseButton::Right)
    } else {
        mouse.pressed(MouseButton::Left) && !mouse.pressed(MouseButton::Right)
    };

    if !should_apply {
        return;
    }

    let is_smooth = matches!(brush.mode, TerrainBrushMode::Smooth);
    let mut snapshots: HashMap<IVec2, (usize, Vec<f32>)> = HashMap::new();
    if is_smooth {
        for (_, chunk, _, hm, _, _, _) in &terrain_q {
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

    for (ent, chunk, _, mut heightmap, _, _, _) in &mut terrain_q {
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

        let mut effective_brush = brush.clone();
        if shift_pressed {
            effective_brush.mode = match brush.mode {
                TerrainBrushMode::Raise => TerrainBrushMode::Lower,
                TerrainBrushMode::Lower => TerrainBrushMode::Raise,
                other => other,
            };
        }

        let changed = apply_brush_stroke(
            &mut heightmap,
            chunk.coord,
            local_center,
            &effective_brush,
            &snapshots,
            time.delta_secs(),
            is_single_stamp,
        );

        if changed {
            dirty_coords.insert(chunk.coord);
            commands.entity(ent).insert(DirtyChunk);
        }
    }

    if dirty_coords.is_empty() {
        return;
    }

    // Включаем смежных соседей, чтобы их края и нормали на стыке обновились синхронно
    let mut seam_coords = dirty_coords.clone();
    for coord in &dirty_coords {
        for offset in [IVec2::X, IVec2::NEG_X, IVec2::Y, IVec2::NEG_Y] {
            seam_coords.insert(*coord + offset);
        }
    }

    sync_dirty_seams(terrain_id, &seam_coords, &mut terrain_q);

    if erosion.mode == TerrainErosionMode::Realtime {
        let loaded_coords: HashSet<IVec2> = terrain_q
            .iter()
            .filter(|(_, chunk, _, _, _, _, _)| chunk.terrain_id == terrain_id)
            .map(|(_, chunk, _, _, _, _, _)| chunk.coord)
            .collect();

        let mut affected_coords = dirty_coords.clone();
        for coord in &dirty_coords {
            for offset in [IVec2::X, IVec2::NEG_X, IVec2::Y, IVec2::NEG_Y] {
                let neighbor = *coord + offset;
                if loaded_coords.contains(&neighbor) {
                    affected_coords.insert(neighbor);
                }
            }
        }

        let mut source_coords = affected_coords.clone();
        for coord in &affected_coords {
            for offset in [IVec2::X, IVec2::NEG_X, IVec2::Y, IVec2::NEG_Y] {
                let neighbor = *coord + offset;
                if loaded_coords.contains(&neighbor) {
                    source_coords.insert(neighbor);
                }
            }
        }

        let source_owned: HashMap<IVec2, TerrainHeightmap> = terrain_q
            .iter()
            .filter(|(_, chunk, _, _, _, _, _)| {
                chunk.terrain_id == terrain_id && source_coords.contains(&chunk.coord)
            })
            .map(|(_, chunk, _, hm, _, _, _)| (chunk.coord, (*hm).clone()))
            .collect();

        let source_refs: HashMap<IVec2, &TerrainHeightmap> = source_owned
            .iter()
            .map(|(coord, hm)| (*coord, hm))
            .collect();

        let results = super::erosion::erode_heightmaps_for_coords(
            &source_refs,
            &affected_coords,
            &erosion.params,
        );

        erosion
            .height_overrides
            .retain(|(id, coord), _| *id != terrain_id || !affected_coords.contains(coord));

        for (coord, heights) in results {
            erosion.height_overrides.insert((terrain_id, coord), heights);
        }

        let snapshot: Vec<_> = terrain_q
            .iter()
            .filter(|(_, chunk, _, _, _, _, _)| chunk.terrain_id == terrain_id)
            .map(|(_, chunk, _, hm, mesh,  _, _)| (chunk.coord, &*hm, mesh.0.clone()))
            .collect();

        let overrides: HashMap<IVec2, Vec<f32>> = erosion
            .height_overrides
            .iter()
            .filter_map(|((id, coord), heights)| {
                (*id == terrain_id).then_some((*coord, heights.clone()))
            })
            .collect();

        super::generator::rebuild_meshes_seamless_with_heights(
            &affected_coords,
            &snapshot,
            &overrides,
            &mut meshes,
        );
        return;
    }

    let snapshot: Vec<_> = terrain_q
        .iter()
        .filter(|(_, c, _, _, _, _, _)| c.terrain_id == terrain_id)
        .map(|(_, c, _, hm, m, _, _)| (c.coord, &*hm, m.0.clone()))
        .collect();

    super::generator::update_chunks_visual(
        &mut commands,
        &mut gpu_render,
        &mut meshes,
        terrain_id,
        &seam_coords, // в erosion.rs: &dirty_coords
        &mut terrain_q,
    );

}

#[inline]
fn evaluate_brush_weight(brush: &TerrainBrush, offset: Vec2, dist: f32) -> f32 {
    let norm_dist = (dist / brush.radius).clamp(0.0, 1.0);
    if let Some(stamp) = brush.active_stamp.and_then(|i| brush.stamps.get(i)) {
        let (sin_r, cos_r) = brush.stamp_rotation.sin_cos();
        let rx = offset.x * cos_r - offset.y * sin_r;
        let rz = offset.x * sin_r + offset.y * cos_r;
        let u = (rx / brush.radius) * 0.5 + 0.5;
        let v = (rz / brush.radius) * 0.5 + 0.5;
        let stamp_weight = stamp.mask.sample_bilinear(u, v);

        if brush.use_falloff_with_stamp {
            brush.evaluate_falloff(norm_dist) * stamp_weight
        } else {
            stamp_weight
        }
    } else {
        brush.evaluate_falloff(norm_dist)
    }
}


fn apply_brush_stroke(
    hm: &mut TerrainHeightmap,
    coord: IVec2,
    center: Vec2,
    brush: &TerrainBrush,
    snapshots: &HashMap<IVec2, (usize, Vec<f32>)>,
    dt: f32,
    is_single_stamp: bool,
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
            let offset = pos - center;
            let dist_sq = offset.length_squared();
            if dist_sq > r2 {
                continue;
            }

            let dist = dist_sq.sqrt();
            let falloff = evaluate_brush_weight(brush, offset, dist);
            let cur = hm.get(x, z);

            let next = if is_single_stamp {
                let delta = brush.strength * falloff;
                match brush.mode {
                    TerrainBrushMode::Raise => cur + delta,
                    TerrainBrushMode::Lower => cur - delta,
                    TerrainBrushMode::Flatten => cur + (brush.target_height - cur) * falloff,
                    TerrainBrushMode::Smooth => {
                        let avg = sample_smooth_across_chunks(coord, x as isize, z as isize, res, cur, snapshots);
                        cur + (avg - cur) * falloff
                    }
                }
            } else {
                let delta = brush.strength * falloff * dt;
                match brush.mode {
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
                }
            };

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
    terrain_id: super::TerrainId,
    dirty_coords: &HashSet<IVec2>,
    terrain_q: &mut Query<(
        Entity,
        &TerrainChunk,
        &GlobalTransform,
        &mut TerrainHeightmap,
        &mut Mesh3d,
        Option<&mut MeshMaterial3d<crate::engine::materials::GraphMaterial>>,
        Option<&mut super::generator::GpuActiveChunk>,
    )>,
)
{
    let mut edges: HashMap<IVec2, (usize, Vec<f32>)> = HashMap::new();
    for (_, chunk, _, hm, _, _, _) in terrain_q.iter() {
        if chunk.terrain_id != terrain_id {
            continue;
        }
        edges.insert(chunk.coord, (hm.resolution, hm.heights.clone()));
    }

    for (_, chunk, _, mut hm, _, _, _) in terrain_q.iter_mut() {
        if chunk.terrain_id != terrain_id {
            continue;
        }
        if !dirty_coords.contains(&chunk.coord) {
            continue;
        }
        let res = hm.resolution;

        if let Some((r_res, r_h)) = edges.get(&(chunk.coord + IVec2::new(1, 0))) {
            if *r_res == res {
                for z in 0..res {
                    let v = (hm.get(res - 1, z) + r_h[z * res]) * 0.5;
                    hm.set(res - 1, z, v);
                }
            }
        }
        if let Some((l_res, l_h)) = edges.get(&(chunk.coord + IVec2::new(-1, 0))) {
            if *l_res == res {
                for z in 0..res {
                    let v = (hm.get(0, z) + l_h[z * res + (res - 1)]) * 0.5;
                    hm.set(0, z, v);
                }
            }
        }

        if let Some((b_res, b_h)) = edges.get(&(chunk.coord + IVec2::new(0, 1))) {
            if *b_res == res {
                for x in 0..res {
                    let v = (hm.get(x, res - 1) + b_h[x]) * 0.5;
                    hm.set(x, res - 1, v);
                }
            }
        }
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
        brush: &TerrainBrush,
        shift_pressed: bool,
    ) {
        let res = hm.resolution;
        let step = hm.size_meters / (res - 1) as f32;
        let half = hm.size_meters * 0.5;
        let r = brush.radius;
        let r_vis = r * 1.15;
        let r2 = r_vis * r_vis;

        let min_x = (((center.x - r_vis + half) / step).floor() as isize).clamp(0, (res - 2) as isize) as usize;
        let max_x = (((center.x + r_vis + half) / step).ceil() as isize).clamp(0, (res - 2) as isize) as usize;
        let min_z = (((center.y - r_vis + half) / step).floor() as isize).clamp(0, (res - 2) as isize) as usize;
        let max_z = (((center.y + r_vis + half) / step).ceil() as isize).clamp(0, (res - 2) as isize) as usize;

        let target_cells = if brush.active_stamp.is_some() { 36 } else { 24 };
        let stride = (((max_x - min_x).max(max_z - min_z)) / target_cells).max(1);

        let has_stamp = brush.active_stamp.is_some();
        let base_color = Color::srgba(0.85, 0.95, 1.0, 0.35);
        let stamp_color = Color::srgba(1.0, 0.72, 0.25, 0.75);
        let lift = Vec3::Y * 0.08;

        let effective_mode = if shift_pressed {
            match brush.mode {
                TerrainBrushMode::Raise => TerrainBrushMode::Lower,
                TerrainBrushMode::Lower => TerrainBrushMode::Raise,
                other => other,
            }
        } else {
            brush.mode
        };
        let preview_sign = match effective_mode {
            TerrainBrushMode::Raise => 1.0,
            TerrainBrushMode::Lower => -1.0,
            _ => 0.0,
        };

        let eval_point = |gx: usize, gz: usize| -> (Vec3, f32) {
            let p2d = hm.grid_to_local(gx, gz);
            let offset = p2d - center;
            let d = offset.length();
            let mut h = hm.get(gx, gz);
            let mut w = 0.0;
            if has_stamp && d <= r {
                w = evaluate_brush_weight(brush, offset, d);
                h += preview_sign * brush.strength * w;
            }
            (
                terrain_gtf.transform_point(Vec3::new(p2d.x, h, p2d.y)) + lift,
                w,
            )
        };

        let mut z = min_z;
        while z <= max_z {
            let mut x = min_x;
            while x <= max_x {
                let p0_2d = hm.grid_to_local(x, z);
                if p0_2d.distance_squared(center) <= r2 {
                    let nx = (x + stride).min(res - 1);
                    let nz = (z + stride).min(res - 1);

                    let (p0, w0) = eval_point(x, z);
                    let (px, wx) = eval_point(nx, z);
                    let (pz, wz) = eval_point(x, nz);

                    let col_x = if has_stamp && (w0 > 0.02 || wx > 0.02) {
                        stamp_color
                    } else {
                        base_color
                    };
                    let col_z = if has_stamp && (w0 > 0.02 || wz > 0.02) {
                        stamp_color
                    } else {
                        base_color
                    };

                    gizmos.line(p0, px, col_x);
                    gizmos.line(p0, pz, col_z);
                }
                x += stride;
            }
            z += stride;
        }
    }
