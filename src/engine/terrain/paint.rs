use super::{generator, ActiveTerrain, DirtyChunk, TerrainChunk, TerrainCommand, TerrainHeightmap};
use crate::engine::camera::FlyCamera;
use crate::engine::interaction::{ActiveViewportTool, ViewportInteraction};
use crate::engine::settings::LevelSettings;
use crate::engine::world::ManuallyHidden;
use crate::engine::history::EditorHistory;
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
    interaction: Res<ViewportInteraction>,
    brush: Res<TerrainPaintBrush>,
    active_terrain: Res<ActiveTerrain>,
    settings: Res<LevelSettings>,
    windows: Query<&Window>,
    cam_q: Query<(&Camera, &GlobalTransform), With<FlyCamera>>,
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
        history.commit_layer_weights(
            terrain_id,
            chunks_q.iter().filter_map(|(_, c, hm, _, _)| {
                (c.terrain_id == terrain_id).then_some((c.coord, hm))
            }),
        );
    }


    if interaction.active_tool != ActiveViewportTool::TerrainPaint || interaction.pointer_over_ui {
        return;
    }
    let Ok(window) = windows.single() else { return };
    let Some(cursor) = window.cursor_position() else { return };
    let Ok((camera, cam_gtf)) = cam_q.single() else { return };
    let Ok(ray) = camera.viewport_to_world(cam_gtf, cursor) else { return };

    // Ищем пересечение только с активным Terrain.
    let mut best_hit: Option<(f32, Vec3)> = None;

    for (_, chunk, hm, _, gtf) in &chunks_q {
        if chunk.terrain_id != terrain_id {
            continue;
        }

        let origin_local = gtf.translation();

        if let Some(local_hit) = hm.raycast_local(
            ray.origin - origin_local,
            *ray.direction,
        ) {
            let world_hit = origin_local + local_hit;
            let dist = ray.origin.distance(world_hit);

            if best_hit.is_none_or(|(best_d, _)| dist < best_d) {
                best_hit = Some((dist, world_hit));
            }
        }
    }

    let Some((_, hit_render)) = best_hit else { return };

    gizmos.circle(
        Isometry3d::new(hit_render + Vec3::Y * 0.25, Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
        brush.radius,
        Color::srgb(0.95, 0.55, 0.2),
    );


    history.begin_layer_weights(
        terrain_id,
        "Paint Terrain",
        chunks_q.iter().filter_map(|(_, c, hm, _, gtf)| {
            if c.terrain_id != terrain_id {
                return None;
            }

            let local_center = hit_render - gtf.translation();

            if local_center.x.abs() <= half + brush.radius
                && local_center.z.abs() <= half + brush.radius
            {
                Some((c.coord, hm))
            } else {
                None
            }
        }),
    );

    if !mouse.pressed(MouseButton::Left) || mouse.pressed(MouseButton::Right) {
        return;
    }

    let chunk_size = settings.space.cell_edge_length;
    let half = chunk_size * 0.5;
    let target_ch = brush.active_layer.min(3);
    let dt_strength = (brush.strength * time.delta_secs() * 5.0).clamp(0.02, 1.0);
    let mut modified = HashSet::new();

    // цикл поиска пересечения луча
    for (ent, chunk, mut hm, _, gtf) in &mut chunks_q {
        if chunk.terrain_id != terrain_id {
            continue;
        }
        let origin = gtf.translation();
        let local_center = hit_render - origin;
        if local_center.x.abs() > half + brush.radius || local_center.z.abs() > half + brush.radius {
            continue;
        }

        let res = hm.resolution;
        if hm.layer_weights.len() != res * res {
            hm.layer_weights = vec![[255, 0, 0, 0]; res * res];
        }
        let step = chunk_size / (res - 1) as f32;
        let mut chunk_dirty = false;

        for z in 0..res {
            let pz = -half + z as f32 * step;
            let dz = pz - local_center.z;
            if dz.abs() > brush.radius {
                continue;
            }
            for x in 0..res {
                let px = -half + x as f32 * step;
                let dx = px - local_center.x;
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
                for c in 0..4 {
                    let goal = if c == target_ch { 1.0 } else { 0.0 };
                    f[c] += (goal - f[c]) * alpha;
                }
                let sum: f32 = f.iter().sum();
                if sum > 0.0001 {
                    for c in 0..4 {
                        hm.layer_weights[idx][c] = ((f[c] / sum) * 255.0).round() as u8;
                    }
                    chunk_dirty = true;
                }
            }
        }

        if chunk_dirty {
            modified.insert(chunk.coord);
            commands.entity(ent).insert(DirtyChunk);
        }
    }

    if !modified.is_empty() {
        let snap: Vec<_> = chunks_q
            .iter()
            .filter(|(_, c, _, _, _)| c.terrain_id == terrain_id)
            .map(|(_, c, hm, m, _)| (c.coord, &*hm, m.0.clone()))
            .collect();
        generator::rebuild_meshes_seamless(&modified, &snap, &mut meshes);
    }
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
