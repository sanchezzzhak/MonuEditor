// src/editor/sculpting/paint.rs

use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use std::collections::HashSet;

use crate::editor::{
    camera::FlyCamera,
    gizmos::EditorGizmos,
    sculpting::ActiveTerrain,
    terrain_manager::TerrainManagerCommand,
    viewport::{ActiveViewportTool, ViewportInteraction},
};
use crate::engine::{
    core::world::ManuallyHidden,
    scene::SceneDirtyState,
    settings::LevelSettings,
    terrain::{generator, DirtyChunk, TerrainChunk, TerrainHeightmap, TerrainId},
};

#[derive(Resource, Debug, Clone)]
pub struct TerrainPaintBrush {
    pub active_layer: usize,
    pub radius: f32,
    pub strength: f32,
    pub falloff: f32,
}

impl Default for TerrainPaintBrush {
    fn default() -> Self {
        Self {
            active_layer: 1,
            radius: 14.0,
            strength: 0.75,
            falloff: 0.6,
        }
    }
}

type PaintChunkQuery<'w, 's> = Query<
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

pub fn handle_terrain_paint_commands(
    mut commands: Commands,
    mut reader: MessageReader<TerrainManagerCommand>,
    mut meshes: ResMut<Assets<Mesh>>,
    settings: Res<LevelSettings>,
    mut dirty_state: ResMut<SceneDirtyState>,
    mut chunks_q: Query<(Entity, &TerrainChunk, &mut TerrainHeightmap, &Mesh3d)>,
) {
    for cmd in reader.read() {
        match cmd {
            TerrainManagerCommand::AutoPaintLayers { id } => {
                apply_bulk_paint(
                    &mut commands,
                    *id,
                    &mut chunks_q,
                    &mut meshes,
                    &mut dirty_state,

                    |hm| auto_fill_chunk_weights(hm, settings.space.cell_edge_length),
                );
            }
            TerrainManagerCommand::ClearLayerWeights { id } => {
                apply_bulk_paint(
                    &mut commands,
                    *id,
                    &mut chunks_q,
                    &mut meshes,
                    &mut dirty_state,

                    |hm| {
                        let count = hm.resolution * hm.resolution;
                        hm.layer_weights = vec![[255, 0, 0, 0]; count];
                    },
                );
            }
            _ => {}
        }
    }
}

fn apply_bulk_paint(
    commands: &mut Commands,
    terrain_id: TerrainId,
    chunks_q: &mut Query<(Entity, &TerrainChunk, &mut TerrainHeightmap, &Mesh3d)>,
    meshes: &mut Assets<Mesh>,
    dirty_state: &mut SceneDirtyState,
    mut op: impl FnMut(&mut TerrainHeightmap),
) {
    let mut changed = HashSet::new();
    for (ent, chunk, mut hm, _) in chunks_q.iter_mut() {
        if chunk.terrain_id != terrain_id {
            continue;
        }
        op(&mut hm);
        changed.insert(chunk.coord);
        commands.entity(ent).insert(DirtyChunk);
    }

    if changed.is_empty() {
        return;
    }

    let snap: Vec<_> = chunks_q
        .iter()
        .filter(|(_, c, _, _)| c.terrain_id == terrain_id)
        .map(|(_, c, hm, m)| (c.coord, &*hm, m.0.clone()))
        .collect();

    generator::rebuild_meshes_seamless(&changed, &snap, meshes);
    dirty_state.mark_dirty();
}

pub fn update_terrain_painting(
    mut commands: Commands,
    time: Res<Time>,
    mouse: Res<ButtonInput<MouseButton>>,
    interaction: Res<ViewportInteraction>,
    brush: Res<TerrainPaintBrush>,
    active_terrain: Res<ActiveTerrain>,
    settings: Res<LevelSettings>,
    mut dirty_state: ResMut<SceneDirtyState>,
    windows: Query<&Window, With<PrimaryWindow>>,
    cam_q: Query<(&Camera, &GlobalTransform), With<FlyCamera>>,
    mut chunks_q: PaintChunkQuery,
    mut meshes: ResMut<Assets<Mesh>>,
    mut gizmos: Gizmos<EditorGizmos>,
) {
    let Some(terrain_id) = active_terrain.id else { return };
    if interaction.active_tool != ActiveViewportTool::TerrainPaint || interaction.pointer_over_ui {
        return;
    }

    let Ok(window) = windows.single() else { return };
    let Some(cursor) = window.cursor_position() else { return };
    let Ok((camera, cam_gtf)) = cam_q.single() else { return };
    let Ok(ray) = camera.viewport_to_world(cam_gtf, cursor) else { return };

    let Some(hit_render) = raycast_active_terrain(ray, terrain_id, &chunks_q) else {
        return;
    };

    gizmos.circle(
        Isometry3d::new(
            hit_render + Vec3::Y * 0.25,
            Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
        ),
        brush.radius,
        Color::srgb(0.95, 0.55, 0.2),
    );

    if !mouse.pressed(MouseButton::Left) || mouse.pressed(MouseButton::Right) {
        return;
    }

    let modified = apply_paint_stroke(
        &mut commands,
        terrain_id,
        hit_render,
        &brush,
        settings.space.cell_edge_length,
        time.delta_secs(),
        &mut chunks_q,
    );

    if !modified.is_empty() {
        let snap: Vec<_> = chunks_q
            .iter()
            .filter(|(_, c, _, _, _)| c.terrain_id == terrain_id)
            .map(|(_, c, hm, m, _)| (c.coord, &*hm, m.0.clone()))
            .collect();
        generator::rebuild_meshes_seamless(&modified, &snap, &mut meshes);
        dirty_state.mark_dirty();
    }
}

fn raycast_active_terrain(
    ray: Ray3d,
    terrain_id: TerrainId,
    chunks_q: &PaintChunkQuery,
) -> Option<Vec3> {
    let mut best_hit: Option<(f32, Vec3)> = None;

    for (_, chunk, hm, _, gtf) in chunks_q {
        if chunk.terrain_id != terrain_id {
            continue;
        }
        let origin_local = gtf.translation();
        if let Some(local_hit) = hm.raycast_local(ray.origin - origin_local, *ray.direction) {
            let world_hit = origin_local + local_hit;
            let dist = ray.origin.distance(world_hit);
            if best_hit.is_none_or(|(best_d, _)| dist < best_d) {
                best_hit = Some((dist, world_hit));
            }
        }
    }

    best_hit.map(|(_, pos)| pos)
}

fn apply_paint_stroke(
    commands: &mut Commands,
    terrain_id: TerrainId,
    hit_render: Vec3,
    brush: &TerrainPaintBrush,
    chunk_size: f32,
    dt: f32,
    chunks_q: &mut PaintChunkQuery,
) -> HashSet<IVec2> {
    let half = chunk_size * 0.5;
    let target_ch = brush.active_layer.min(3);
    let dt_strength = (brush.strength * dt * 5.0).clamp(0.02, 1.0);
    let mut modified = HashSet::new();

    for (ent, chunk, mut hm, _, gtf) in chunks_q.iter_mut() {
        if chunk.terrain_id != terrain_id {
            continue;
        }
        let local_center = hit_render - gtf.translation();
        if local_center.x.abs() > half + brush.radius || local_center.z.abs() > half + brush.radius {
            continue;
        }

        if paint_single_chunk(&mut hm, local_center, brush, chunk_size, target_ch, dt_strength) {
            modified.insert(chunk.coord);
            commands.entity(ent).insert(DirtyChunk);
        }
    }

    modified
}

fn paint_single_chunk(
    hm: &mut TerrainHeightmap,
    local_center: Vec3,
    brush: &TerrainPaintBrush,
    chunk_size: f32,
    target_ch: usize,
    dt_strength: f32,
) -> bool {
    let res = hm.resolution;
    if hm.layer_weights.len() != res * res {
        hm.layer_weights = vec![[255, 0, 0, 0]; res * res];
    }

    let half = chunk_size * 0.5;
    let step = chunk_size / (res - 1) as f32;
    let mut dirty = false;

    for z in 0..res {
        let dz = (-half + z as f32 * step) - local_center.z;
        if dz.abs() > brush.radius {
            continue;
        }
        for x in 0..res {
            let dx = (-half + x as f32 * step) - local_center.x;
            let dist = (dx * dx + dz * dz).sqrt();
            if dist > brush.radius {
                continue;
            }

            let t = 1.0 - (dist / brush.radius);
            let fall = t.powf(1.0 + (1.0 - brush.falloff) * 2.0);
            let alpha = (dt_strength * fall).clamp(0.0, 1.0);

            let idx = z * res + x;
            let cur = hm.layer_weights[idx];
            let mut f = [
                cur[0] as f32 / 255.0,
                cur[1] as f32 / 255.0,
                cur[2] as f32 / 255.0,
                cur[3] as f32 / 255.0,
            ];

            for (c, weight) in f.iter_mut().enumerate() {
                let goal = if c == target_ch { 1.0 } else { 0.0 };
                *weight += (goal - *weight) * alpha;
            }

            let sum: f32 = f.iter().sum();
            if sum > 0.0001 {
                for c in 0..4 {
                    hm.layer_weights[idx][c] = ((f[c] / sum) * 255.0).round() as u8;
                }
                dirty = true;
            }
        }
    }

    dirty
}

fn auto_fill_chunk_weights(hm: &mut TerrainHeightmap, chunk_size: f32) {
    let res = hm.resolution;
    let step = chunk_size / (res - 1) as f32;
    if hm.layer_weights.len() != res * res {
        hm.layer_weights = vec![[255, 0, 0, 0]; res * res];
    }

    for z in 0..res {
        for x in 0..res {
            let py = hm.get(x, z);
            let hl = hm.get(x.saturating_sub(1), z);
            let hr = hm.get((x + 1).min(res - 1), z);
            let hd = hm.get(x, z.saturating_sub(1));
            let hu = hm.get(x, (z + 1).min(res - 1));
            let n = Vec3::new(hl - hr, 2.0 * step, hd - hu).normalize_or_zero();
            let slope = 1.0 - n.y;

            let w_rock = ((slope - 0.24) / 0.24).clamp(0.0, 1.0);
            let w_snow = ((py - hm.max_height * 0.45) / 25.0).clamp(0.0, 1.0) * (1.0 - w_rock);
            let w_sand = (1.0 - ((py + 2.0) / 6.0).clamp(0.0, 1.0)) * (1.0 - w_rock);
            let w_grass = (1.0 - (w_rock + w_snow + w_sand)).max(0.0);
            let sum = (w_grass + w_rock + w_snow + w_sand).max(0.0001);

            let idx = z * res + x;
            hm.layer_weights[idx] = [
                ((w_grass / sum) * 255.0) as u8,
                ((w_rock / sum) * 255.0) as u8,
                ((w_snow / sum) * 255.0) as u8,
                ((w_sand / sum) * 255.0) as u8,
            ];
        }
    }
}
