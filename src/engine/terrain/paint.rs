use super::{
    generator, ActiveTerrain, DirtyChunk, DirtyWeightmap, TerrainChunk,
    TerrainCommand, TerrainCursor, TerrainHeightmap, TerrainId, TerrainRoot, TerrainSettings,
};
use crate::engine::history::EditorHistory;
use crate::engine::interaction::{ActiveViewportTool, ViewportInteraction};
use crate::engine::materials::{AssignedMaterial, MaterialLibrary};
use crate::engine::settings::LevelSettings;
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
    material_lib: Option<Res<MaterialLibrary>>,
    terrain_roots: Query<(&TerrainRoot, &TerrainSettings)>,
    mut chunks_q: Query<(Entity, &TerrainChunk, &mut TerrainHeightmap, &Mesh3d, Option<&AssignedMaterial>)>,
    mut history: ResMut<EditorHistory>,
) {
    let Some(terrain_id) = active_terrain.id else {
        return;
    };

    let default_mat_name = terrain_roots
        .iter()
        .find(|(root, _)| root.id == terrain_id)
        .map(|(_, s)| s.preview_material.as_str())
        .unwrap_or("MI_OpenWorldLandscape");

    for cmd in reader.read() {
        match cmd {
            TerrainCommand::AutoPaintLayers => {
                history.begin_layer_weights(
                    terrain_id,
                    "Auto Paint Layers",
                    chunks_q.iter().filter_map(|(_, c, hm, _, _)| {
                        (c.terrain_id == terrain_id).then_some((c.coord, hm))
                    }),
                );

                let mut changed = HashSet::new();
                for (ent, chunk, mut hm, _, assigned) in &mut chunks_q {
                    if chunk.terrain_id != terrain_id {
                        continue;
                    }
                    let mat_name = assigned
                        .map(|a| a.instance_name.as_str())
                        .unwrap_or(default_mat_name);
                    let layer_count = resolve_material_layer_count(material_lib.as_deref(), mat_name);

                    auto_fill_chunk_weights(&mut hm, settings.space.cell_edge_length, layer_count);
                    changed.insert(chunk.coord);
                    commands.entity(ent).insert((DirtyChunk, DirtyWeightmap));
                }

                history.commit_layer_weights(
                    terrain_id,
                    chunks_q.iter().filter_map(|(_, c, hm, _, _)| {
                        (c.terrain_id == terrain_id).then_some((c.coord, hm))
                    }),
                );

                if !changed.is_empty() {
                    let snap: Vec<_> = chunks_q
                        .iter()
                        .filter(|(_, c, _, _, _)| c.terrain_id == terrain_id)
                        .map(|(_, c, hm, m, _)| (c.coord, &*hm, m.0.clone()))
                        .collect();
                    generator::rebuild_meshes_seamless(&changed, &snap, &mut meshes);
                }
            }
            TerrainCommand::ClearLayerWeights => {
                history.begin_layer_weights(
                    terrain_id,
                    "Clear Layer Weights",
                    chunks_q.iter().filter_map(|(_, c, hm, _, _)| {
                        (c.terrain_id == terrain_id).then_some((c.coord, hm))
                    }),
                );

                let mut changed = HashSet::new();
                for (ent, chunk, mut hm, _, _) in &mut chunks_q {
                    if chunk.terrain_id != terrain_id {
                        continue;
                    }
                    let count = hm.resolution * hm.resolution;
                    hm.layer_weights = vec![[255, 0, 0, 0]; count];
                    for (idx, layer) in hm.weight_layers.iter_mut().enumerate() {
                        layer.fill(if idx == 0 { 255 } else { 0 });
                    }
                    changed.insert(chunk.coord);
                    commands.entity(ent).insert((DirtyChunk, DirtyWeightmap));
                }

                history.commit_layer_weights(
                    terrain_id,
                    chunks_q.iter().filter_map(|(_, c, hm, _, _)| {
                        (c.terrain_id == terrain_id).then_some((c.coord, hm))
                    }),
                );

                if !changed.is_empty() {
                    let snap: Vec<_> = chunks_q
                        .iter()
                        .filter(|(_, c, _, _, _)| c.terrain_id == terrain_id)
                        .map(|(_, c, hm, m, _)| (c.coord, &*hm, m.0.clone()))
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
    material_lib: Option<Res<MaterialLibrary>>,
    terrain_roots: Query<(&TerrainRoot, &TerrainSettings)>,
    mut chunks_q: Query<
    (Entity, &TerrainChunk, &mut TerrainHeightmap, &Mesh3d, &GlobalTransform, Option<&AssignedMaterial>),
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
        let affected = chunks_q.iter().filter_map(|(_, c, hm, _, _, _)| {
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
        chunks_q.iter().map(|(_, c, hm, _, gtf, _)| (c, gtf, &*hm)),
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
    let default_mat_name = terrain_roots
        .iter()
        .find(|(root, _)| root.id == terrain_id)
        .map(|(_, s)| s.preview_material.as_str())
        .unwrap_or("MI_OpenWorldLandscape");

    let in_brush = |c: &TerrainChunk, gtf: &GlobalTransform| {
        let local = hit_render - gtf.translation();
        c.terrain_id == terrain_id && !(local.x.abs().max(local.z.abs()) > half + brush.radius)
    };

    if mouse.just_pressed(MouseButton::Left) {
        let initial = chunks_q
            .iter()
            .filter_map(|(_, c, hm, _, gtf, _)| in_brush(c, gtf).then_some((c.coord, hm)));
        history.begin_layer_weights(terrain_id, "Paint Terrain", initial);
    }

    let current = chunks_q
        .iter()
        .filter_map(|(_, c, hm, _, gtf, _)| in_brush(c, gtf).then_some((c.coord, hm)));
    history.capture_layer_weights(terrain_id, current);

    let dt_strength = (brush.strength * time.delta_secs() * 5.0).clamp(0.02, 1.0);
    let mut modified = HashSet::new();

    for (ent, chunk, mut hm, _, gtf, assigned) in &mut chunks_q {
        if chunk.terrain_id != terrain_id {
            continue;
        }
        let mat_name = assigned
            .map(|a| a.instance_name.as_str())
            .unwrap_or(default_mat_name);
        let layer_count = resolve_material_layer_count(material_lib.as_deref(), mat_name);

        let local_center = hit_render - gtf.translation();
        if apply_paint_brush(&mut hm, local_center, chunk_size, &brush, dt_strength, layer_count) {
            modified.insert(chunk.coord);
            commands.entity(ent).insert((DirtyChunk, DirtyWeightmap));
        }
    }

    if !modified.is_empty() {
        rebuild_painted_chunks(terrain_id, &modified, &chunks_q, &mut meshes);
    }
}

fn resolve_material_layer_count(lib: Option<&MaterialLibrary>, instance_name: &str) -> usize {
    lib.and_then(|l| l.instances.get(instance_name))
    .and_then(|inst| lib?.graphs.get(&inst.parent_graph))
    .map(|g| g.layer_stack.layers.len().clamp(1, 32))
    .unwrap_or(4)
}

fn apply_paint_brush(
    hm: &mut TerrainHeightmap,
    local_center: Vec3,
    chunk_size: f32,
    brush: &TerrainPaintBrush,
    dt_strength: f32,
    layer_count: usize,
) -> bool {
    let half = chunk_size * 0.5;
    if local_center.x.abs() > half + brush.radius || local_center.z.abs() > half + brush.radius {
        return false;
    }

    let res = hm.resolution;
    let count = res * res;
    if hm.layer_weights.len() != count {
        hm.layer_weights = vec![[255, 0, 0, 0]; count];
    }
    hm.ensure_weight_layers(layer_count);

    let step = chunk_size / (res - 1) as f32;
    let target_layer = brush.active_layer.min(layer_count.saturating_sub(1));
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

    let mut weights_buf = vec![0.0f32; layer_count];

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
            let mut sum = 0.0f32;

            for (c, w) in weights_buf.iter_mut().enumerate() {
                let cur = hm.weight_layers[c][idx] as f32 / 255.0;
                let goal = if c == target_layer { 1.0 } else { 0.0 };
                *w = cur + (goal - cur) * alpha;
                sum += *w;
            }

            if sum > 0.0001 {
                for (c, &w) in weights_buf.iter().enumerate() {
                    let byte = ((w / sum) * 255.0).round().clamp(0.0, 255.0) as u8;
                    hm.weight_layers[c][idx] = byte;
                    if c < 4 {
                        hm.layer_weights[idx][c] = byte;
                    }
                }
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
    (
        Entity,
        &TerrainChunk,
        &mut TerrainHeightmap,
        &Mesh3d,
        &GlobalTransform,
        Option<&AssignedMaterial>,
    ),
    Without<ManuallyHidden>,
    >,
    meshes: &mut Assets<Mesh>,
) {
    let snap: Vec<_> = chunks_q
        .iter()
        .filter(|(_, c, _, _, _, _)| c.terrain_id == terrain_id)
        .map(|(_, c, hm, m, _, _)| (c.coord, &*hm, m.0.clone()))
        .collect();
    generator::rebuild_meshes_seamless(modified, &snap, meshes);
}

fn auto_fill_chunk_weights(hm: &mut TerrainHeightmap, chunk_size: f32, layer_count: usize) {
    let res = hm.resolution;
    let step = chunk_size / (res - 1) as f32;
    let count = res * res;
    if hm.layer_weights.len() != count {
        hm.layer_weights = vec![[255, 0, 0, 0]; count];
    }
    hm.ensure_weight_layers(layer_count);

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
            let base4 = [
                ((w_grass / sum) * 255.0).round() as u8,
                ((w_rock / sum) * 255.0).round() as u8,
                ((w_snow / sum) * 255.0).round() as u8,
                ((w_sand / sum) * 255.0).round() as u8,
            ];
            hm.layer_weights[idx] = base4;
            for c in 0..layer_count {
                hm.weight_layers[c][idx] = if c < 4 { base4[c] } else { 0 };
            }
        }
    }
}
