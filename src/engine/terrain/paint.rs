use super::{generator, ActiveTerrain, DirtyChunk, TerrainChunk, TerrainCommand, TerrainCursor, TerrainHeightmap};
use crate::engine::history::EditorHistory;
use crate::engine::interaction::{ActiveViewportTool, ViewportInteraction};
use crate::engine::settings::LevelSettings;
use crate::engine::terrain::TerrainId;
use crate::engine::world::ManuallyHidden;
use bevy::prelude::*;
use std::collections::HashSet;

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

pub fn handle_terrain_paint_commands(
    mut commands: Commands,
    mut reader: MessageReader<TerrainCommand>,
    mut meshes: ResMut<Assets<Mesh>>,
    active_terrain: Res<ActiveTerrain>,
    settings: Res<LevelSettings>,
    mut chunks_q: Query<(Entity, &TerrainChunk, &mut TerrainHeightmap, &Mesh3d)>,
    mut history: ResMut<EditorHistory>,
) {
    let Some(terrain_id) = active_terrain.id else {
        return;
    };

    for cmd in reader.read() {
        match cmd {
            TerrainCommand::AutoPaintLayers => {
                history.begin_layer_weights(
                    terrain_id,
                    "Auto Paint Layers",
                    chunks_q.iter().filter_map(|(_, c, hm, _)| {
                        (c.terrain_id == terrain_id).then_some((c.coord, hm))
                    }),
                );

                let mut changed = HashSet::new();
                for (ent, chunk, mut hm, _) in &mut chunks_q {
                    if chunk.terrain_id != terrain_id {
                        continue;
                    }
                    auto_fill_chunk_weights(&mut hm, settings.space.cell_edge_length);
                    changed.insert(chunk.coord);
                    commands.entity(ent).insert(DirtyChunk);
                }

                history.commit_layer_weights(
                    terrain_id,
                    chunks_q.iter().filter_map(|(_, c, hm, _)| {
                        (c.terrain_id == terrain_id).then_some((c.coord, hm))
                    }),
                );

                if !changed.is_empty() {
                    let snap: Vec<_> = chunks_q
                        .iter()
                        .filter(|(_, c, _, _)| c.terrain_id == terrain_id)
                        .map(|(_, c, hm, m)| (c.coord, &*hm, m.0.clone()))
                        .collect();
                    generator::rebuild_meshes_seamless(&changed, &snap, &mut meshes);
                }
            }
            TerrainCommand::ClearLayerWeights => {
                history.begin_layer_weights(
                    terrain_id,
                    "Clear Layer Weights",
                    chunks_q.iter().filter_map(|(_, c, hm, _)| {
                        (c.terrain_id == terrain_id).then_some((c.coord, hm))
                    }),
                );

                let mut changed = HashSet::new();
                for (ent, chunk, mut hm, _) in &mut chunks_q {
                    if chunk.terrain_id != terrain_id {
                        continue;
                    }
                    let count = hm.resolution * hm.resolution;
                    hm.layer_weights = vec![[255, 0, 0, 0]; count];
                    changed.insert(chunk.coord);
                    commands.entity(ent).insert(DirtyChunk);
                }

                history.commit_layer_weights(
                    terrain_id,
                    chunks_q.iter().filter_map(|(_, c, hm, _)| {
                        (c.terrain_id == terrain_id).then_some((c.coord, hm))
                    }),
                );

                if !changed.is_empty() {
                    let snap: Vec<_> = chunks_q
                        .iter()
                        .filter(|(_, c, _, _)| c.terrain_id == terrain_id)
                        .map(|(_, c, hm, m)| (c.coord, &*hm, m.0.clone()))
                        .collect();
                    generator::rebuild_meshes_seamless(&changed, &snap, &mut meshes);
                }
            }
            _ => {}
        }
    }
}

pub fn update_terrain_painting(
    mut commands: Commands,
    time: Res<Time>,
    mouse: Res<ButtonInput<MouseButton>>,
    cursor: TerrainCursor,
    interaction: Res<ViewportInteraction>,
    brush: Res<TerrainPaintBrush>,
    active_terrain: Res<ActiveTerrain>,
    mut chunks_q: Query<
    (Entity, &TerrainChunk, &mut TerrainHeightmap, &Mesh3d, &GlobalTransform),
    Without<ManuallyHidden>,
    >,
    mut meshes: ResMut<Assets<Mesh>>,
    mut gizmos: Gizmos,
    mut history: ResMut<EditorHistory>,
) {
    let Some(terrain_id) = active_terrain.id else {
        return;
    };

    if mouse.just_released(MouseButton::Left) {
        let affected = chunks_q.iter().filter_map(|(_, c, hm, _, _)| {
            (c.terrain_id == terrain_id).then_some((c.coord, hm))
        });
        history.commit_layer_weights(terrain_id, affected);
    }

    if interaction.active_tool != ActiveViewportTool::TerrainPaint
        || interaction.pointer_over_ui
        || !(brush.radius > f32::EPSILON)
    {
        return;
    }

    let Some(hit) = cursor.raycast_chunks(
        terrain_id,
        chunks_q.iter().map(|(_, c, hm, _, gtf)| (c, gtf, &*hm)),
    ) else {
        return;
    };
    let hit_render = hit.world_pos;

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

    let chunk_size = cursor.settings.space.cell_edge_length;
    let half = chunk_size * 0.5;

    let in_brush = |c: &TerrainChunk, gtf: &GlobalTransform| {
        let local = hit_render - gtf.translation();
        c.terrain_id == terrain_id
        && !(local.x.abs().max(local.z.abs()) > half + brush.radius)
    };

    if mouse.just_pressed(MouseButton::Left) {
        let initial = chunks_q
            .iter()
            .filter_map(|(_, c, hm, _, gtf)| in_brush(c, gtf).then_some((c.coord, hm)));

        history.begin_layer_weights(terrain_id, "Paint Terrain", initial);
    }

    let current = chunks_q
        .iter()
        .filter_map(|(_, c, hm, _, gtf)| in_brush(c, gtf).then_some((c.coord, hm)));

    history.capture_layer_weights(terrain_id, current);

    let dt_strength = (brush.strength * time.delta_secs() * 5.0).clamp(0.02, 1.0);
    let mut modified = HashSet::new();

    for (ent, chunk, mut hm, _, gtf) in &mut chunks_q {
        if chunk.terrain_id != terrain_id {
            continue;
        }
        let local_center = hit_render - gtf.translation();
        if apply_paint_brush(&mut hm, local_center, chunk_size, &brush, dt_strength) {
            modified.insert(chunk.coord);
            commands.entity(ent).insert(DirtyChunk);
        }
    }

    if !modified.is_empty() {
        rebuild_painted_chunks(terrain_id, &modified, &chunks_q, &mut meshes);
    }
}

fn apply_paint_brush(
    hm: &mut TerrainHeightmap,
    local_center: Vec3,
    chunk_size: f32,
    brush: &TerrainPaintBrush,
    dt_strength: f32,
) -> bool {
    let half = chunk_size * 0.5;
    if local_center.x.abs() > half + brush.radius || local_center.z.abs() > half + brush.radius {
        return false;
    }

    let res = hm.resolution;
    if hm.layer_weights.len() != res * res {
        hm.layer_weights = vec![[255, 0, 0, 0]; res * res];
    }

    let step = chunk_size / (res - 1) as f32;
    let target_ch = brush.active_layer.min(3);
    let power = 1.0 + (1.0 - brush.falloff) * 2.0;
    let mut dirty = false;

    let min_x = (((local_center.x - brush.radius + half) / step).floor() as isize)
        .clamp(0, res as isize - 1) as usize;
    let max_x = (((local_center.x + brush.radius + half) / step).ceil() as isize)
        .clamp(0, res as isize - 1) as usize;
    let min_z = (((local_center.z - brush.radius + half) / step).floor() as isize)
        .clamp(0, res as isize - 1) as usize;
    let max_z = (((local_center.z + brush.radius + half) / step).ceil() as isize)
        .clamp(0, res as isize - 1) as usize;

    for z in min_z..=max_z {
        let dz = (-half + z as f32 * step) - local_center.z;
        for x in min_x..=max_x {
            let dx = (-half + x as f32 * step) - local_center.x;
            let dist = (dx * dx + dz * dz).sqrt();
            if dist > brush.radius {
                continue;
            }

            let alpha = (dt_strength * (1.0 - dist / brush.radius).powf(power)).clamp(0.0, 1.0);
            let idx = z * res + x;
            let mut f = hm.layer_weights[idx].map(|w| w as f32 / 255.0);

            for (c, w) in f.iter_mut().enumerate() {
                let goal = if c == target_ch { 1.0 } else { 0.0 };
                *w += (goal - *w) * alpha;
            }

            let sum: f32 = f.iter().sum();
            if sum > 0.0001 {
                hm.layer_weights[idx] = f.map(|w| ((w / sum) * 255.0).round() as u8);
                dirty = true;
            }
        }
    }

    dirty
}

fn rebuild_painted_chunks(
    terrain_id: TerrainId,
    modified: &HashSet<IVec2>,
    chunks_q: &Query<
    (Entity, &TerrainChunk, &mut TerrainHeightmap, &Mesh3d, &GlobalTransform),
    Without<ManuallyHidden>,
    >,
    meshes: &mut Assets<Mesh>,
) {
    let snap: Vec<_> = chunks_q
        .iter()
        .filter(|(_, c, _, _, _)| c.terrain_id == terrain_id)
        .map(|(_, c, hm, m, _)| (c.coord, &*hm, m.0.clone()))
        .collect();
    generator::rebuild_meshes_seamless(modified, &snap, meshes);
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
                ((w_grass / sum) * 255.0).round() as u8,
                ((w_rock / sum) * 255.0).round() as u8,
                ((w_snow / sum) * 255.0).round() as u8,
                ((w_sand / sum) * 255.0).round() as u8,
            ];
        }
    }
}
