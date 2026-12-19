// src/editor/sculpting/cut.rs

use bevy::math::DVec3;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use big_space::prelude::CellCoord;
use std::collections::HashSet;

use crate::editor::{
    camera::FlyCamera,
    gizmos::EditorGizmos,
    history::EditorHistory,
    sculpting::ActiveTerrain,
    viewport::{ActiveViewportTool, ViewportInteraction},
};
use crate::engine::{
    core::world::ManuallyHidden,
    scene::SceneDirtyState,
    settings::LevelSettings,
    terrain::{generator, DirtyChunk, TerrainChunk, TerrainHeightmap, TerrainId},
};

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
            TerrainCutAction::Cut => u8::from(self.smooth_edges) + 1,
        }
    }
}

type CutChunkQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static TerrainChunk,
        &'static mut TerrainHeightmap,
        &'static Mesh3d,
        &'static GlobalTransform,
    ),
    Without<ManuallyHidden>,
    >;

pub fn update_terrain_cut_tool(
    mut commands: Commands,
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    settings: Res<LevelSettings>,
    interaction: Res<ViewportInteraction>,
    active_terrain: Res<ActiveTerrain>,
    mut history: ResMut<EditorHistory>,
    mut cut_tool: ResMut<TerrainCutTool>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut dirty_state: ResMut<SceneDirtyState>,
    window_q: Query<&Window, With<PrimaryWindow>>,
    cam_q: Query<(&Camera, &GlobalTransform, &CellCoord), With<FlyCamera>>,
    mut chunks_q: CutChunkQuery,
    mut gizmos: Gizmos<EditorGizmos>,
) {
    if interaction.active_tool != ActiveViewportTool::TerrainHoles {
        return;
    }
    let Some(terrain_id) = active_terrain.id else { return };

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

    draw_polygon_preview(&mut gizmos, &cut_tool, cam_origin);

    let target_kind = cut_tool.target_hole_kind();
    if handle_polygon_shortcuts(
        &mut commands,
        &keys,
        &mut cut_tool,
        target_kind,
        terrain_id,
        chunk_size,
        &mut chunks_q,
        &mut meshes,
        &mut history,
        &mut dirty_state,
    ) {
        return;
    }

    sync_cut_history(&mouse, terrain_id, &chunks_q, &mut history, &mut dirty_state);

    if !interaction.is_tool_active(ActiveViewportTool::TerrainHoles, &mouse) {
        return;
    }

    let Some(hit_pos) = raycast_terrain_or_plane(window, camera, cam_gtf, cam_cell, chunk_size, terrain_id, &chunks_q) else {
        return;
    };
    let hit_world = cam_origin + hit_pos.as_dvec3();

    draw_brush_cursor(&mut gizmos, &cut_tool, hit_pos, cam_cell, chunk_size, terrain_id, &chunks_q);

    match cut_tool.shape {
        TerrainCutShape::Circle | TerrainCutShape::Rect if mouse.pressed(MouseButton::Left) => {
            apply_brush_cut(
                &mut commands,
                hit_world,
                cut_tool.size_meters,
                cut_tool.shape == TerrainCutShape::Rect,
                target_kind,
                terrain_id,
                chunk_size,
                &mut chunks_q,
                &mut meshes,
            );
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
        _ => {}
    }
}

fn sync_cut_history(
    mouse: &ButtonInput<MouseButton>>,
    terrain_id: TerrainId,
    chunks_q: &CutChunkQuery,
    history: &mut EditorHistory,
    dirty_state: &mut SceneDirtyState,
) {
    let iter = chunks_q.iter().filter_map(|(_, c, hm, _, _)| {
        (c.terrain_id == terrain_id).then_some((c.coord, hm))
    });

    if mouse.just_pressed(MouseButton::Left) {
        history.begin_holes(terrain_id, "Terrain Holes", iter);
    } else if !mouse.pressed(MouseButton::Left) && history.commit_holes(terrain_id, iter) {
        dirty_state.mark_dirty();
    }
}

fn handle_polygon_shortcuts(
    commands: &mut Commands,
    keys: &ButtonInput<KeyCode>>,
    cut_tool: &mut TerrainCutTool,
    target_kind: u8,
    terrain_id: TerrainId,
    chunk_size: f32,
    chunks_q: &mut CutChunkQuery,
    meshes: &mut Assets<Mesh>,
    history: &mut EditorHistory,
    dirty_state: &mut SceneDirtyState,
) -> bool {
    if cut_tool.shape != TerrainCutShape::Polygon {
        return false;
    }
    if keys.just_pressed(KeyCode::Backspace) {
        cut_tool.polygon_points.pop();
    }
    if cut_tool.apply_polygon_now || keys.just_pressed(KeyCode::Enter) {
        cut_tool.apply_polygon_now = false;
        if cut_tool.polygon_points.len() >= 3 {
            apply_polygon_cut(
                commands,
                &cut_tool.polygon_points,
                target_kind,
                terrain_id,
                chunk_size,
                chunks_q,
                meshes,
                history,
                dirty_state,
            );
            cut_tool.polygon_points.clear();
        }
        return true;
    }
    false
}

fn raycast_terrain_or_plane(
    window: &Window,
    camera: &Camera,
    cam_gtf: &GlobalTransform,
    cam_cell: &CellCoord,
    chunk_size: f32,
    terrain_id: TerrainId,
    chunks_q: &CutChunkQuery,
) -> Option<Vec3> {
    let cursor_pos = window.cursor_position()?;
    let ray = camera.viewport_to_world(cam_gtf, cursor_pos).ok()?;

    let mut best_hit = None;
    let mut best_dist = f32::MAX;

    for (_, chunk, hm, _, chunk_gtf) in chunks_q {
        if chunk.terrain_id != terrain_id {
            continue;
        }
        let chunk_pos = chunk_gtf.translation();
        if let Some(local_hit) = hm.raycast_local(ray.origin - chunk_pos, *ray.direction) {
            let world_hit = local_hit + chunk_pos;
            let d = ray.origin.distance(world_hit);
            if d < best_dist {
                best_dist = d;
                best_hit = Some(world_hit);
            }
        }
    }

    best_hit.or_else(|| {
        let sea_y = -(cam_cell.y as f32) * chunk_size;
        let t = ray.intersect_plane(Vec3::Y * sea_y, InfinitePlane3d::new(Vec3::Y))?;
        (0.0..50_000.0).contains(&t).then(|| ray.get_point(t))
    })
}

fn draw_polygon_preview(gizmos: &mut Gizmos<EditorGizmos>, cut_tool: &TerrainCutTool, cam_origin: DVec3) {
    if cut_tool.shape != TerrainCutShape::Polygon || cut_tool.polygon_points.is_empty() {
        return;
    }
    let color = match cut_tool.action {
        TerrainCutAction::Cut => Color::srgb(1.0, 0.35, 0.2),
        TerrainCutAction::Restore => Color::srgb(0.25, 0.9, 0.45),
    };
    let pts: Vec<Vec3> = cut_tool
        .polygon_points
        .iter()
        .map(|&wp| (wp - cam_origin).as_vec3() + Vec3::Y * 0.6)
        .collect();

    for &pt in &pts {
        gizmos.line(pt, pt + Vec3::Y * 6.0, color);
    }
    if pts.len() >= 2 {
        gizmos.linestrip(pts.iter().copied(), color);
    }
    if pts.len() >= 3 {
        gizmos.line(pts[pts.len() - 1], pts[0], Color::srgba(1.0, 0.85, 0.2, 0.85));
    }
}

fn draw_brush_cursor(
    gizmos: &mut Gizmos<EditorGizmos>,
    cut_tool: &TerrainCutTool,
    hit_pos: Vec3,
    cam_cell: &CellCoord,
    chunk_size: f32,
    terrain_id: TerrainId,
    chunks_q: &CutChunkQuery,
) {
    let color = match cut_tool.action {
        TerrainCutAction::Cut => Color::srgb(1.0, 0.3, 0.15),
        TerrainCutAction::Restore => Color::srgb(0.2, 0.95, 0.45),
    };
    gizmos.line(hit_pos, hit_pos + Vec3::Y * 4.0, Color::srgb(1.0, 0.9, 0.2));

    let r = cut_tool.size_meters;
    let pts: Vec<Vec3> = match cut_tool.shape {
        TerrainCutShape::Circle => (0..=32)
            .map(|i| {
                let a = (i as f32 / 32.0) * std::f32::consts::TAU;
                let (px, pz) = (hit_pos.x + a.cos() * r, hit_pos.z + a.sin() * r);
                Vec3::new(px, sample_render_height(px, pz, cam_cell, chunk_size, terrain_id, chunks_q) + 0.5, pz)
            })
            .collect(),
        TerrainCutShape::Rect => [(-r, -r), (r, -r), (r, r), (-r, r), (-r, -r)]
            .iter()
            .map(|&(dx, dz)| {
                let (px, pz) = (hit_pos.x + dx, hit_pos.z + dz);
                Vec3::new(px, sample_render_height(px, pz, cam_cell, chunk_size, terrain_id, chunks_q) + 0.5, pz)
            })
            .collect(),
        TerrainCutShape::Polygon => return,
    };
    gizmos.linestrip(pts, color);
}

fn sample_render_height(
    rx: f32,
    rz: f32,
    cam_cell: &CellCoord,
    chunk_size: f32,
    terrain_id: TerrainId,
    chunks_q: &CutChunkQuery,
) -> f32 {
    let half = chunk_size * 0.5;
    for (_, chunk, hm, _, _) in chunks_q {
        if chunk.terrain_id != terrain_id {
            continue;
        }
        let lx = rx - (chunk.coord.x as i64 - cam_cell.x) as f32 * chunk_size;
        let lz = rz - (chunk.coord.y as i64 - cam_cell.z) as f32 * chunk_size;
        if lx.abs() <= half && lz.abs() <= half {
            let step = chunk_size / (hm.resolution - 1) as f32;
            return -(cam_cell.y as f32) * chunk_size + hm.sample_height_local(lx, lz, half, step);
        }
    }
    -(cam_cell.y as f32) * chunk_size
}

fn apply_brush_cut(
    commands: &mut Commands,
    center_world: DVec3,
    radius: f32,
    is_rect: bool,
    target_kind: u8,
    terrain_id: TerrainId,
    chunk_size: f32,
    chunks_q: &mut CutChunkQuery,
    meshes: &mut Assets<Mesh>,
) {
    let half_chunk = chunk_size as f64 * 0.5;
    let r = radius as f64;
    let r2 = r * r;
    let mut modified_coords = HashSet::new();

    for (ent, chunk, mut hm, _, _) in chunks_q.iter_mut() {
        if chunk.terrain_id != terrain_id {
            continue;
        }
        let ox = chunk.coord.x as f64 * chunk_size as f64 - half_chunk;
        let oz = chunk.coord.y as f64 * chunk_size as f64 - half_chunk;

        if center_world.x + r < ox
            || center_world.x - r > ox + chunk_size as f64
            || center_world.z + r < oz
            || center_world.z - r > oz + chunk_size as f64
        {
            continue;
        }

        let dim = hm.resolution - 1;
        let step = chunk_size as f64 / dim as f64;
        let mut changed = false;

        for cz in 0..dim {
            let dz = oz + (cz as f64 + 0.5) * step - center_world.z;
            if dz.abs() > r {
                continue;
            }
            for cx in 0..dim {
                let dx = ox + (cx as f64 + 0.5) * step - center_world.x;
                let inside = if is_rect {
                    dx.abs().le(&r) && dz.abs().le(&r)
                } else {
                    (dx * dx + dz * dz).le(&r2)
                };

                if inside && hm.hole_kind(cx, cz) != target_kind {
                    hm.set_hole(cx, cz, target_kind);
                    changed = true;
                }
            }
        }

        if changed {
            commands.entity(ent).insert(DirtyChunk);
            modified_coords.insert(chunk.coord);
        }
    }

    rebuild_cut_meshes(terrain_id, &modified_coords, chunks_q, meshes);
}

fn apply_polygon_cut(
    commands: &mut Commands,
    poly: &[DVec3],
    target_kind: u8,
    terrain_id: TerrainId,
    chunk_size: f32,
    chunks_q: &mut CutChunkQuery,
    meshes: &mut Assets<Mesh>,
    history: &mut EditorHistory,
    dirty_state: &mut SceneDirtyState,
) {
    let (mut min_x, mut max_x, mut min_z, mut max_z) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
    for p in poly {
        min_x = min_x.min(p.x);
        max_x = max_x.max(p.x);
        min_z = min_z.min(p.z);
        max_z = max_z.max(p.z);
    }

    history.begin_holes(
        terrain_id,
        "Polygon Cut",
        chunks_q
        .iter()
        .filter_map(|(_, c, hm, _, _)| (c.terrain_id == terrain_id).then_some((c.coord, hm))),
    );

    let half_chunk = chunk_size as f64 * 0.5;
    let mut modified_coords = HashSet::new();

    for (ent, chunk, mut hm, _, _) in chunks_q.iter_mut() {
        if chunk.terrain_id != terrain_id {
            continue;
        }
        let ox = chunk.coord.x as f64 * chunk_size as f64 - half_chunk;
        let oz = chunk.coord.y as f64 * chunk_size as f64 - half_chunk;

        if max_x < ox
            || min_x > ox + chunk_size as f64
            || max_z < oz
            || min_z > oz + chunk_size as f64
        {
            continue;
        }

        let dim = hm.resolution - 1;
        let step = chunk_size as f64 / dim as f64;
        let mut changed = false;

        for cz in 0..dim {
            let cell_z = oz + (cz as f64 + 0.5) * step;
            if cell_z < min_z || cell_z > max_z {
                continue;
            }
            for cx in 0..dim {
                let cell_x = ox + (cx as f64 + 0.5) * step;
                if cell_x >= min_x
                    && cell_x.le(&max_x)
                    && point_in_polygon_xz(cell_x, cell_z, poly)
                    && hm.hole_kind(cx, cz) != target_kind
                {
                    hm.set_hole(cx, cz, target_kind);
                    changed = true;
                }
            }
        }

        if changed {
            commands.entity(ent).insert(DirtyChunk);
            modified_coords.insert(chunk.coord);
        }
    }

    rebuild_cut_meshes(terrain_id, &modified_coords, chunks_q, meshes);

    let committed = history.commit_holes(
        terrain_id,
        chunks_q
        .iter()
        .filter_map(|(_, c, hm, _, _)| (c.terrain_id == terrain_id).then_some((c.coord, hm))),
    );
    if committed {
        dirty_state.mark_dirty();
    }
}

fn rebuild_cut_meshes(
    terrain_id: TerrainId,
    modified_coords: &HashSet<IVec2>,
    chunks_q: &CutChunkQuery,
    meshes: &mut Assets<Mesh>,
) {
    if modified_coords.is_empty() {
        return;
    }
    let snapshot: Vec<_> = chunks_q
        .iter()
        .filter(|(_, c, _, _, _)| c.terrain_id == terrain_id)
        .map(|(_, c, hm, m, _)| (c.coord, &*hm, m.0.clone()))
        .collect();
    generator::rebuild_meshes_seamless(modified_coords, &snapshot, meshes);
}

fn point_in_polygon_xz(x: f64, z: f64, poly: &[DVec3]) -> bool {
    let mut inside = false;
    let mut j = poly.len() - 1;
    for i in 0..poly.len() {
        let (xi, zi, xj, zj) = (poly[i].x, poly[i].z, poly[j].x, poly[j].z);
        let denom = (zj - zi).abs().max(1e-12) * (zj - zi).signum();
        if ((zi > z) != (zj > z)) && (x < (xj - xi) * (z - zi) / denom + xi) {
            inside = !inside;
        }
        j = i;
    }
    inside
}
