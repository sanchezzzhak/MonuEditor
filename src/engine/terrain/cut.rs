use super::{generator, ActiveTerrain, TerrainChunk, TerrainHeightmap};
use crate::engine::interaction::{ActiveViewportTool, ViewportInteraction};
use crate::engine::camera::FlyCamera;
use crate::engine::gizmos::EditorGizmos;
use crate::engine::settings::LevelSettings;
use crate::engine::world::ManuallyHidden;
use crate::engine::history::EditorHistory;
use bevy::math::DVec3;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use big_space::prelude::CellCoord;
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TerrainCutShape {
    #[default]
    Circle,
    Rect,
    Polygon,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TerrainCutAction {
    #[default]
    Cut,
    Restore,
}

#[derive(Resource, Debug, Clone)]
pub struct TerrainCutTool {
    pub shape: TerrainCutShape,
    pub action: TerrainCutAction,
    pub smooth_edges: bool,
    pub size_meters: f32,
    pub polygon_points: Vec<DVec3>,
    pub apply_polygon_now: bool,
    pub clear_polygon_now: bool,
}

impl Default for TerrainCutTool {
    fn default() -> Self {
        Self {
            shape: TerrainCutShape::Circle,
            action: TerrainCutAction::Cut,
            smooth_edges: true,
            size_meters: 15.0,
            polygon_points: Vec::new(),
            apply_polygon_now: false,
            clear_polygon_now: false,
        }
    }
}

impl TerrainCutTool {
    #[inline]
    pub fn target_hole_kind(&self) -> u8 {
        match self.action {
            TerrainCutAction::Restore => 0,
            TerrainCutAction::Cut => {
                if self.smooth_edges {
                    2
                } else {
                    1
                }
            }
        }
    }
}

pub fn update_terrain_cut_tool(
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    settings: Res<LevelSettings>,
    interaction: Res<ViewportInteraction>,
    active_terrain: Res<ActiveTerrain>,
    mut history: ResMut<EditorHistory>,
    mut cut_tool: ResMut<TerrainCutTool>,
    mut meshes: ResMut<Assets<Mesh>>,
    window_q: Query<&Window, With<PrimaryWindow>>,
    cam_q: Query<(&Camera, &GlobalTransform, &CellCoord), With<FlyCamera>>,
    mut chunks_q: Query<
    (Entity, &TerrainChunk, &mut TerrainHeightmap, &Mesh3d, &GlobalTransform),
    Without<ManuallyHidden>,
    >,
    mut gizmos: Gizmos<EditorGizmos>,
) {
    if interaction.active_tool != ActiveViewportTool::TerrainHoles {
        return;
    }

    let Some(terrain_id) = active_terrain.id else {
        return;
    };

    if cut_tool.clear_polygon_now {
        cut_tool.polygon_points.clear();
        cut_tool.clear_polygon_now = false;
    }

    let Ok(window) = window_q.single() else { return };
    let Ok((camera, cam_gtf, cam_cell)) = cam_q.single() else { return };

    let chunk_size = settings.space.cell_edge_length;
    let cam_origin = DVec3::new(
        cam_cell.x as f64 * chunk_size as f64,
        cam_cell.y as f64 * chunk_size as f64,
        cam_cell.z as f64 * chunk_size as f64,
    );

    if cut_tool.shape == TerrainCutShape::Polygon && !cut_tool.polygon_points.is_empty() {
        let poly_color = match cut_tool.action {
            TerrainCutAction::Cut => Color::srgb(1.0, 0.35, 0.2),
            TerrainCutAction::Restore => Color::srgb(0.25, 0.9, 0.45),
        };

        let render_pts: Vec<Vec3> = cut_tool
            .polygon_points
            .iter()
            .map(|&wp| (wp - cam_origin).as_vec3() + Vec3::Y * 0.6)
            .collect();

        for &pt in &render_pts {
            gizmos.linestrip([pt, pt + Vec3::Y * 6.0], poly_color);
        }
        if render_pts.len() >= 2 {
            gizmos.linestrip(render_pts.iter().copied(), poly_color);
        }
        if render_pts.len() >= 3 {
            gizmos.linestrip(
                [render_pts[render_pts.len() - 1], render_pts[0]],
                Color::srgba(1.0, 0.85, 0.2, 0.85),
            );
        }
    }

    let target_kind = cut_tool.target_hole_kind();

    if cut_tool.apply_polygon_now || keys.just_pressed(KeyCode::Enter) {
        cut_tool.apply_polygon_now = false;
        if cut_tool.shape == TerrainCutShape::Polygon && cut_tool.polygon_points.len() >= 3 {
            apply_polygon_cut(
                &cut_tool.polygon_points,
                target_kind,
                terrain_id,
                chunk_size,
                &mut chunks_q,
                &mut meshes,
                &mut history
            );
            cut_tool.polygon_points.clear();
        }
        return;
    }

    if keys.just_pressed(KeyCode::Backspace) && cut_tool.shape == TerrainCutShape::Polygon {
        cut_tool.polygon_points.pop();
    }

    if mouse.just_pressed(MouseButton::Left) {
        history.begin_holes(
            terrain_id,
            "Terrain Holes",
            chunks_q.iter().filter_map(|(_, c, hm, _, _)| {
                (c.terrain_id == terrain_id).then_some((c.coord, hm))
            }),
        );
    } else if !mouse.pressed(MouseButton::Left) {
        history.commit_holes(
            terrain_id,
            chunks_q.iter().filter_map(|(_, c, hm, _, _)| {
                (c.terrain_id == terrain_id).then_some((c.coord, hm))
            }),
        );
    }

    if !interaction.is_tool_active(ActiveViewportTool::TerrainHoles, &mouse) {
        return;
    }

    let Some(cursor_pos) = window.cursor_position() else { return };
    let Ok(ray) = camera.viewport_to_world(cam_gtf, cursor_pos) else { return };

    let mut hit_render = None;
    let mut best_dist = f32::MAX;

    // цикл поиска пересечения
    for (_, chunk, hm, _, chunk_gtf) in &chunks_q {
        if chunk.terrain_id != terrain_id {
            continue;
        }

        let chunk_pos = chunk_gtf.translation();

        if let Some(local_hit) = hm.raycast_local(ray.origin - chunk_pos, *ray.direction) {
            let world_hit = local_hit + chunk_pos;
            let d = ray.origin.distance(world_hit);

            if d < best_dist {
                best_dist = d;
                hit_render = Some(world_hit);
            }
        }
    }

    if hit_render.is_none() {
        let sea_y = -(cam_cell.y as f32) * chunk_size;
        if let Some(t) = ray.intersect_plane(Vec3::Y * sea_y, InfinitePlane3d::new(Vec3::Y)) {
            if t >= 0.0 && t < 50_000.0 {
                hit_render = Some(ray.get_point(t));
            }
        }
    }

    let Some(hit_pos) = hit_render else { return };
    let hit_world = cam_origin + hit_pos.as_dvec3();

    let gizmo_color = match cut_tool.action {
        TerrainCutAction::Cut => Color::srgb(1.0, 0.3, 0.15),
        TerrainCutAction::Restore => Color::srgb(0.2, 0.95, 0.45),
    };

    gizmos.linestrip(
        [hit_pos, hit_pos + Vec3::Y * 4.0],
        Color::srgb(1.0, 0.9, 0.2),
    );
    match cut_tool.shape {
        TerrainCutShape::Circle => {
            let segments = 32;
            let mut pts = Vec::with_capacity(segments + 1);
            for i in 0..=segments {
                let angle = (i as f32 / segments as f32) * std::f32::consts::TAU;
                let px = hit_pos.x + angle.cos() * cut_tool.size_meters;
                let pz = hit_pos.z + angle.sin() * cut_tool.size_meters;
                let py = sample_render_height(px, pz, cam_cell, chunk_size, terrain_id, &chunks_q) + 0.5;
                pts.push(Vec3::new(px, py, pz));
            }
            gizmos.linestrip(pts, gizmo_color);

            if mouse.pressed(MouseButton::Left) {
                apply_brush_cut(
                    hit_world,
                    cut_tool.size_meters,
                    false,
                    target_kind,
                    terrain_id,
                    chunk_size,
                    &mut chunks_q,
                    &mut meshes,
                );
            }
        }
        TerrainCutShape::Rect => {
            let r = cut_tool.size_meters;
            let corners = [
                (hit_pos.x - r, hit_pos.z - r),
                (hit_pos.x + r, hit_pos.z - r),
                (hit_pos.x + r, hit_pos.z + r),
                (hit_pos.x - r, hit_pos.z + r),
                (hit_pos.x - r, hit_pos.z - r),
            ];
            let pts: Vec<Vec3> = corners
                .iter()
                .map(|&(px, pz)| {
                    let py = sample_render_height(
                        px,
                        pz,
                        cam_cell,
                        chunk_size,
                        terrain_id,
                        &chunks_q
                    ) + 0.5;
                    Vec3::new(px, py, pz)
                })
                .collect();
            gizmos.linestrip(pts, gizmo_color);

            if mouse.pressed(MouseButton::Left) {
                apply_brush_cut(
                    hit_world,
                    cut_tool.size_meters,
                    true,
                    target_kind,
                    terrain_id,
                    chunk_size,
                    &mut chunks_q,
                    &mut meshes,
                );
            }
        }
        TerrainCutShape::Polygon => {
            if let Some(&last_wp) = cut_tool.polygon_points.last() {
                let last_r = (last_wp - cam_origin).as_vec3() + Vec3::Y * 0.5;
                gizmos.linestrip([last_r, hit_pos + Vec3::Y * 0.5], Color::srgb(1.0, 0.85, 0.2));
            }
            if mouse.just_pressed(MouseButton::Left) {
                cut_tool.polygon_points.push(hit_world);
            }
        }
    }
}

fn sample_render_height(
    rx: f32,
    rz: f32,
    cam_cell: &CellCoord,
    chunk_size: f32,
    terrain_id: super::TerrainId,
    chunks_q: &Query<
    (Entity, &TerrainChunk, &mut TerrainHeightmap, &Mesh3d, &GlobalTransform),
    Without<ManuallyHidden>,
    >,
) -> f32 {
    let half = chunk_size * 0.5;

    for (_, chunk, hm, _, _) in chunks_q {
        if chunk.terrain_id != terrain_id {
            continue;
        }

        let cx = (chunk.coord.x as i64 - cam_cell.x) as f32 * chunk_size;
        let cz = (chunk.coord.y as i64 - cam_cell.z) as f32 * chunk_size;
        let lx = rx - cx;
        let lz = rz - cz;

        if lx.abs() <= half && lz.abs() <= half {
            let step = chunk_size / (hm.resolution - 1) as f32;
            return -(cam_cell.y as f32) * chunk_size
                + hm.sample_height_local(lx, lz, half, step);
        }
    }

    -(cam_cell.y as f32) * chunk_size
}

fn apply_brush_cut(
    center_world: DVec3,
    radius: f32,
    is_rect: bool,
    target_kind: u8,
    terrain_id: super::TerrainId,
    chunk_size: f32,
    chunks_q: &mut Query<(Entity, &TerrainChunk, &mut TerrainHeightmap, &Mesh3d, &GlobalTransform), Without<ManuallyHidden>>,
    meshes: &mut Assets<Mesh>
) {
    let half_chunk = chunk_size as f64 * 0.5;
    let r = radius as f64;
    let r2 = r * r;
    let mut modified_coords = HashSet::new();

    for (_, chunk, mut hm, _, _) in chunks_q.iter_mut() {
        if chunk.terrain_id != terrain_id {
            continue;
        }
        let chunk_origin_x = chunk.coord.x as f64 * chunk_size as f64 - half_chunk;
        let chunk_origin_z = chunk.coord.y as f64 * chunk_size as f64 - half_chunk;

        if center_world.x + r < chunk_origin_x
            || center_world.x - r > chunk_origin_x + chunk_size as f64
            || center_world.z + r < chunk_origin_z
            || center_world.z - r > chunk_origin_z + chunk_size as f64
        {
            continue;
        }

        let dim = hm.resolution - 1;
        let step = chunk_size as f64 / dim as f64;
        let mut chunk_changed = false;

        for cz in 0..dim {
            let cell_z = chunk_origin_z + (cz as f64 + 0.5) * step;
            let dz = cell_z - center_world.z;
            if dz.abs() > r {
                continue;
            }

            for cx in 0..dim {
                let cell_x = chunk_origin_x + (cx as f64 + 0.5) * step;
                let dx = cell_x - center_world.x;

                let inside = if is_rect {
                    dx.abs() <= r && dz.abs() <= r
                } else {
                    dx * dx + dz * dz <= r2
                };

                if inside && hm.hole_kind(cx, cz) != target_kind {
                    hm.set_hole(cx, cz, target_kind);
                    chunk_changed = true;
                }
            }
        }

        if chunk_changed {
            modified_coords.insert(chunk.coord);
        }
    }

    if !modified_coords.is_empty() {
        let snapshot: Vec<_> = chunks_q
            .iter()
            .filter(|(_, c, _, _, _)| c.terrain_id == terrain_id)
            .map(|(_, c, hm, m, _)| (c.coord, &*hm, m.0.clone()))
            .collect();
        generator::rebuild_meshes_seamless(&modified_coords, &snapshot, meshes);
    }
}

fn apply_polygon_cut(
    poly: &[DVec3],
    target_kind: u8,
    terrain_id: super::TerrainId,
    chunk_size: f32,
    chunks_q: &mut Query<(Entity, &TerrainChunk, &mut TerrainHeightmap, &Mesh3d, &GlobalTransform), Without<ManuallyHidden>>,
    meshes: &mut Assets<Mesh>,
    history: &mut EditorHistory,
) {
    let mut min_x = f64::MAX;
    let mut max_x = f64::MIN;
    let mut min_z = f64::MAX;
    let mut max_z = f64::MIN;
    for p in poly {
        min_x = min_x.min(p.x);
        max_x = max_x.max(p.x);
        min_z = min_z.min(p.z);
        max_z = max_z.max(p.z);
    }

    // Фиксируем состояние всех вырезов ДО применения полигона
    history.begin_holes(
        terrain_id,
        "Polygon Cut",
        chunks_q.iter().filter_map(|(_, c, hm, _, _)| {
            (c.terrain_id == terrain_id).then_some((c.coord, hm))
        }),
    );

    let half_chunk = chunk_size as f64 * 0.5;
    let mut modified_coords = HashSet::new();

    for (_, chunk, mut hm, _, _) in chunks_q.iter_mut() {
        if chunk.terrain_id != terrain_id {
            continue;
        }
        let chunk_origin_x = chunk.coord.x as f64 * chunk_size as f64 - half_chunk;
        let chunk_origin_z = chunk.coord.y as f64 * chunk_size as f64 - half_chunk;

        if max_x < chunk_origin_x
            || min_x > chunk_origin_x + chunk_size as f64
            || max_z < chunk_origin_z
            || min_z > chunk_origin_z + chunk_size as f64
        {
            continue;
        }

        let dim = hm.resolution - 1;
        let step = chunk_size as f64 / dim as f64;
        let mut chunk_changed = false;

        for cz in 0..dim {
            let cell_z = chunk_origin_z + (cz as f64 + 0.5) * step;
            if cell_z < min_z || cell_z > max_z {
                continue;
            }
            for cx in 0..dim {
                let cell_x = chunk_origin_x + (cx as f64 + 0.5) * step;
                if cell_x < min_x || cell_x > max_x {
                    continue;
                }
                if point_in_polygon_xz(cell_x, cell_z, poly) && hm.hole_kind(cx, cz) != target_kind {
                    hm.set_hole(cx, cz, target_kind);
                    chunk_changed = true;
                }
            }
        }

        if chunk_changed {
            modified_coords.insert(chunk.coord);
        }
    }

    if !modified_coords.is_empty() {
        let snapshot: Vec<_> = chunks_q
            .iter()
            .filter(|(_, c, _, _, _)| c.terrain_id == terrain_id)
            .map(|(_, c, hm, m, _)| (c.coord, &*hm, m.0.clone()))
            .collect();
        generator::rebuild_meshes_seamless(&modified_coords, &snapshot, meshes);
    }

    // Сравниваем с состоянием ПОСЛЕ и сохраняем шаг в стек Undo (если что-то изменилось)
    history.commit_holes(
        terrain_id,
        chunks_q.iter().filter_map(|(_, c, hm, _, _)| {
            (c.terrain_id == terrain_id).then_some((c.coord, hm))
        }),
    );
}


fn point_in_polygon_xz(x: f64, z: f64, poly: &[DVec3]) -> bool {
    let mut inside = false;
    let n = poly.len();
    let mut j = n - 1;
    for i in 0..n {
        let xi = poly[i].x;
        let zi = poly[i].z;
        let xj = poly[j].x;
        let zj = poly[j].z;

        let intersect = ((zi > z) != (zj > z))
            && (x < (xj - xi) * (z - zi) / ((zj - zi).abs().max(1e-12) * (zj - zi).signum()) + xi);
        if intersect {
            inside = !inside;
        }
        j = i;
    }
    inside
}
