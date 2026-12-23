
// Copyright (c) 2025 Rune Skovbo Johansen
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0.
//
// Adapted from:
// https://www.shadertoy.com/view/sf23W1
//
// Phacelle Noise and Advanced Terrain Erosion Filter.
// Original author: Rune Skovbo Johansen.

use glam::{Vec2, Vec3, Vec3Swizzles, Vec4};
use bevy::prelude::{
    Assets, DetectChanges, Entity, Image, Mesh, Mesh3d, MeshMaterial3d, Query, Ref, Res, ResMut,
    ButtonInput, Camera, GlobalTransform, Gizmos, MouseButton, With,
    Window, Color, Isometry3d, Quat, Commands, IVec2, KeyCode, Time,
};


use std::collections::HashSet;
use bevy::window::PrimaryWindow;

use crate::engine::camera::FlyCamera;
use crate::engine::gizmos::EditorGizmos;
use crate::engine::interaction::{ActiveViewportTool, ViewportInteraction};
use crate::engine::settings::LevelSettings;
use super::heightmap::TerrainHeightmap;
use super::TerrainChunk;

const TAU: f32 = std::f32::consts::TAU;

#[derive(Clone, Debug)]
pub struct ErosionParams {
    pub scale: f32,
    pub strength: f32,
    pub gully_weight: f32,
    pub detail: f32,

    // x: ridge rounding
    // y: crease rounding
    // z: input rounding multiplier
    // w: octave rounding multiplier
    pub rounding: Vec4,

    // x/y: initial and octave onset
    // z/w: ridge map onset
    pub onset: Vec4,

    // x: assumed slope
    // y: blend with actual slope
    pub assumed_slope: Vec2,

    pub octaves: usize,
    pub lacunarity: f32,
    pub gain: f32,
    pub cell_scale: f32,
    pub normalization: f32,

    /// Диапазон радиуса кисти [min_r, max_r] в долях [0.0..1.0] для каждой октавы
    pub octave_rings: Vec<[f32; 2]>,
}

impl Default for ErosionParams {
    fn default() -> Self {
        let octaves = 4;
        Self {
            scale: 0.28,
            strength: 0.22,
            gully_weight: 0.5,
            detail: 1.5,
            rounding: Vec4::new(0.25, 0.12, 0.15, 2.0),
            onset: Vec4::new(0.7, 1.25, 2.8, 1.5),
            assumed_slope: Vec2::new(0.7, 1.0),
            octaves: octaves,
            lacunarity: 2.0,
            gain: 0.5,
            cell_scale: 0.7,
            normalization: 0.5,
            octave_rings: vec![[0.0, 1.0]; octaves],
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ErosionOutput {
    pub height_delta: f32,
    pub slope_delta: Vec2,
    pub magnitude: f32,
    pub ridge_map: f32,
    pub debug: f32,
}

/// Результат воздействия кисти из Mouse-Paint Eroded Mountains.
///
/// x — профиль высоты;
/// y — производная по X;
/// z — производная по Z.
///
/// Координаты map_pos и cursor_pos должны быть в одних единицах.
#[inline]
pub fn erosion_brush_delta(
    map_pos: Vec2,
    cursor_pos: Vec2,
    brush_size: f32,
) -> Vec3 {
    let brush_size = brush_size.max(1e-5);
    let to_cursor = cursor_pos - map_pos;
    let dist = to_cursor.length();

    let freq = 1.0 / brush_size;
    let x = (1.0 - freq * dist).clamp(0.0, 1.0);

    let direction = if dist > 1e-5 {
        to_cursor / dist
    } else {
        Vec2::ZERO
    };

    let height = x * x * (3.0 - 2.0 * x);
    let slope = direction * (6.0 * x * (1.0 - x) * freq);

    Vec3::new(height, slope.x, slope.y)
}

/// Создаёт промежуточные точки между двумя позициями кисти.
/// Расстояние между точками не превышает заданный шаг.
pub fn interpolate_stroke_points(
    from: Vec2,
    to: Vec2,
    max_spacing: f32,
) -> Vec<Vec2> {
    let delta = to - from;
    let distance = delta.length();

    if distance <= 1e-5 {
        return vec![to];
    }

    let spacing = max_spacing.max(0.01);
    let steps = (distance / spacing).ceil() as usize;

    (1..=steps)
    .map(|i| {
        from.lerp(to, i as f32 / steps as f32)
    })
    .collect()
}

#[derive(Clone, Copy)]
struct PhacelleOutput {
    cosine: f32,
    sine: f32,
    side_dir: Vec2,
}

#[inline]
fn fract(x: f32) -> f32 {
    x - x.floor()
}

#[inline]
fn saturate(x: f32) -> f32 {
    x.clamp(0.0, 1.0)
}

#[inline]
fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[inline]
fn sign(x: f32) -> f32 {
    if x > 0.0 {
        1.0
    } else if x < 0.0 {
        -1.0
    } else {
        0.0
    }
}

// Deterministic hash from the original shader.
#[inline]
fn hash(p: Vec2) -> Vec2 {
    let k = Vec2::new(0.3183099, 0.3678794);

    let mut x = p * k + Vec2::new(k.y, k.x);
    let v = fract(x.x * x.y * (x.x + x.y));

    x = Vec2::new(
        fract(16.0 * k.x * v),
        fract(16.0 * k.y * v),
    );

    Vec2::splat(-1.0) + x * 2.0
}

#[inline]
fn safe_normalize(v: Vec2) -> Vec2 {
    let len = v.length();

    if len > 1e-10 {
        v / len
    } else {
        v
    }
}

#[inline]
fn pow_inv(t: f32, power: f32) -> f32 {
    1.0 - (1.0 - saturate(t)).powf(power)
}

#[inline]
fn ease_out(t: f32) -> f32 {
    let v = 1.0 - saturate(t);
    1.0 - v * v
}

#[inline]
fn smooth_start(t: f32, smoothing: f32) -> f32 {
    if smoothing <= 1e-10 || t >= smoothing {
        t - 0.5 * smoothing
    } else {
        0.5 * t * t / smoothing
    }
}

// Phacelle Noise: interpolated cosine/sine waves
// from a deterministic 4x4 neighborhood of cells.
fn phacelle_noise(
    p: Vec2,
    norm_dir: Vec2,
    freq: f32,
    offset: f32,
    normalization: f32,
) -> PhacelleOutput {
    let side_dir = Vec2::new(-norm_dir.y, norm_dir.x) * (freq * TAU);
    let offset = offset * TAU;

    let p_int = p.floor();
    let p_frac = p - p_int;

    let mut phase_dir = Vec2::ZERO;
    let mut weight_sum = 0.0;

    for i in -1..=2 {
        for j in -1..=2 {
            let grid_offset = Vec2::new(i as f32, j as f32);
            let grid_point = p_int + grid_offset;

            let random_offset = hash(grid_point) * 0.5;
            let from_cell = p_frac - grid_offset - random_offset;

            let sqr_dist = from_cell.length_squared();
            let weight = ( (-sqr_dist * 2.0).exp() - 0.01111 ).max(0.0);

            weight_sum += weight;

            let wave_input = from_cell.dot(side_dir) + offset;

            phase_dir += Vec2::new(
                wave_input.cos(),
                wave_input.sin(),
            ) * weight;
        }
    }

    if weight_sum <= 1e-10 {
        return PhacelleOutput {
            cosine: 0.0,
            sine: 0.0,
            side_dir,
        };
    }

    let interpolated = phase_dir / weight_sum;
    let magnitude = interpolated.length().max(1.0 - normalization);

    let normalized = if magnitude > 1e-10 {
        interpolated / magnitude
    } else {
        Vec2::ZERO
    };

    PhacelleOutput {
        cosine: normalized.x,
        sine: normalized.y,
        side_dir,
    }
}

// Pure mathematical erosion filter.
// p: stable world-space terrain coordinates.
// height_and_slope: (height, dH/dX, dH/dZ).
// fade_target: value in [-1, 1].
pub fn erosion_filter(
    p: Vec2,
    input: Vec3,
    fade_target: f32,
    params: &ErosionParams,
) -> ErosionOutput {
    erosion_filter_weighted(p, input, fade_target, params, &[])
}

pub fn erosion_filter_weighted(
    p: Vec2,
    input: Vec3,
    fade_target: f32,
    params: &ErosionParams,
    octave_weights: &[f32],
) -> ErosionOutput {
    let mut strength = params.strength * params.scale;
    let mut fade_target = fade_target.clamp(-1.0, 1.0);

    let mut height_and_slope = input;

    let mut freq = 1.0 / (params.scale * params.cell_scale).max(1e-10);

    let slope_length = input.yz().length().max(1e-10);

    let mut magnitude = 0.0;
    let mut rounding_mult = 1.0;

    let rounding_for_input =
        mix(params.rounding.y, params.rounding.x, (fade_target + 0.5).clamp(0.0, 1.0))
        * params.rounding.z;

    let mut combi_mask = ease_out(
        smooth_start(
            slope_length * params.onset.x,
            rounding_for_input * params.onset.x,
        ),
    );

    let ridge_map_combi_mask =
        ease_out(slope_length * params.onset.z);

    let mut ridge_map_fade_target = fade_target;
    let mut ridge_map_mask = ridge_map_combi_mask;

    let mut gully_slope = input.yz().lerp(
        input.yz() / slope_length * params.assumed_slope.x,
        params.assumed_slope.y,
    );


    for oct_idx in 0..params.octaves {
        let oct_w = octave_weights.get(oct_idx).copied().unwrap_or(1.0);
        let eff_strength = strength * oct_w;

        let mut phacelle = phacelle_noise(
            p * freq,
            safe_normalize(gully_slope),
            params.cell_scale,
            0.25,
            params.normalization,
        );

        phacelle.side_dir *= -freq;

        let sloping = phacelle.sine.abs();

        gully_slope +=
            phacelle.side_dir * (phacelle.sine.signum() * eff_strength * params.gully_weight);

        let gullies = Vec3::new(
            phacelle.cosine,
            phacelle.sine * phacelle.side_dir.x,
            phacelle.sine * phacelle.side_dir.y,
        );

        let faded_gullies = Vec3::new(
            mix(fade_target, gullies.x * params.gully_weight, combi_mask),
            gullies.y * params.gully_weight * combi_mask,
            gullies.z * params.gully_weight * combi_mask,
        );

        // Накопление изменения высоты и производных с учётом веса октавы в кольце.
        height_and_slope += faded_gullies * eff_strength;

        magnitude += eff_strength;
        fade_target = faded_gullies.x;

        let rounding_for_octave =
            mix(params.rounding.y, params.rounding.x, (phacelle.cosine + 0.5).clamp(0.0, 1.0))
            * rounding_mult;

        let new_mask = ease_out(smooth_start(
            sloping * params.onset.y,
            rounding_for_octave * params.onset.y,
        ));

        combi_mask = pow_inv(combi_mask, params.detail) * new_mask;

        ridge_map_fade_target = mix(ridge_map_fade_target, gullies.x, ridge_map_combi_mask);

        let new_ridge_map_mask = ease_out(sloping * params.onset.w);

        ridge_map_mask *= new_ridge_map_mask;

        strength *= params.gain;
        freq *= params.lacunarity;
        rounding_mult *= params.rounding.w;
    }
    
    let ridge_map = ridge_map_fade_target * (1.0 - ridge_map_mask);

    let delta = height_and_slope - input;

    ErosionOutput {
        height_delta: delta.x,
        slope_delta: delta.yz(),
        magnitude,
        ridge_map,
        debug: fade_target,
    }
}

/// Вычисляет эродированные высоты одного чанка.
/// Исходная карта высот не изменяется.
pub fn erode_heightmap(
    heightmap: &super::heightmap::TerrainHeightmap,
    coord: bevy::prelude::IVec2,
    params: &ErosionParams,
) -> Vec<f32> {
    erode_heightmap_with_neighbors(
        heightmap,
        coord,
        params,
        &super::heightmap::NeighborHeights::default(),
    )
}

/// Вариант расчёта с учётом соседних чанков.
/// NeighborHeights содержит внутренние крайние столбцы и строки соседей.
pub fn erode_heightmap_with_neighbors(
    heightmap: &super::heightmap::TerrainHeightmap,
    coord: bevy::prelude::IVec2,
    params: &ErosionParams,
    neighbors: &super::heightmap::NeighborHeights,
) -> Vec<f32> {
    let res = heightmap.resolution;
    let count = res * res;

    if res < 2 || heightmap.heights.len() < count {
        return heightmap.heights.clone();
    }

    let max_height = heightmap.max_height.abs().max(0.001);
    let height_range = max_height * 2.0;
    let scale = (res - 1) as f32;

    let normalize = |height: f32| {
        (height / height_range + 0.5).clamp(0.0, 1.0)
    };

    let sample_x_before = |x: usize, z: usize| -> (f32, f32) {
        if x > 0 {
            (normalize(heightmap.get(x - 1, z)), 1.0)
        } else if let Some(left) = neighbors.left {
            (normalize(left[z]), 1.0)
        } else {
            (normalize(heightmap.get(x, z)), 0.0)
        }
    };

    let sample_x_after = |x: usize, z: usize| -> (f32, f32) {
        if x + 1 < res {
            (normalize(heightmap.get(x + 1, z)), 1.0)
        } else if let Some(right) = neighbors.right {
            (normalize(right[z]), 1.0)
        } else {
            (normalize(heightmap.get(x, z)), 0.0)
        }
    };

    let sample_z_before = |x: usize, z: usize| -> (f32, f32) {
        if z > 0 {
            (normalize(heightmap.get(x, z - 1)), 1.0)
        } else if let Some(top) = neighbors.top {
            (normalize(top[x]), 1.0)
        } else {
            (normalize(heightmap.get(x, z)), 0.0)
        }
    };

    let sample_z_after = |x: usize, z: usize| -> (f32, f32) {
        if z + 1 < res {
            (normalize(heightmap.get(x, z + 1)), 1.0)
        } else if let Some(bottom) = neighbors.bottom {
            (normalize(bottom[x]), 1.0)
        } else {
            (normalize(heightmap.get(x, z)), 0.0)
        }
    };

    let mut result = Vec::with_capacity(count);

    for z in 0..res {
        for x in 0..res {
            let height = normalize(heightmap.get(x, z));

            let (left, left_distance) = sample_x_before(x, z);
            let (right, right_distance) = sample_x_after(x, z);
            let dx_distance = left_distance + right_distance;

            let dx = if dx_distance > 0.0 {
                (right - left) * scale / dx_distance
            } else {
                0.0
            };

            let (top, top_distance) = sample_z_before(x, z);
            let (bottom, bottom_distance) = sample_z_after(x, z);
            let dz_distance = top_distance + bottom_distance;

            let dz = if dz_distance > 0.0 {
                (bottom - top) * scale / dz_distance
            } else {
                0.0
            };

            let p = Vec2::new(
                coord.x as f32 + x as f32 / scale,
                coord.y as f32 + z as f32 / scale,
            );

            let fade_target = ((height - 0.5) / 0.15).clamp(-1.0, 1.0);

            let erosion = erosion_filter(
                p,
                Vec3::new(height, dx, dz),
                fade_target,
                params,
            );

            let world_height =
                (height + erosion.height_delta - 0.5) * height_range;

            result.push(world_height.clamp(-max_height, max_height));
        }
    }

    result
}


/// Применяет фильтр только в области кисти.
/// source — исходная карта высот;
/// output — отдельный буфер результата, предварительно скопированный из source.
/// center_local — центр кисти в локальных XZ-координатах чанка.
pub fn erode_heightmap_region(
    source: &super::heightmap::TerrainHeightmap,
    mask: &[f32],
    output: &mut [f32],
    coord: bevy::prelude::IVec2,
    center_local: Vec2,
    radius: f32,
    params: &ErosionParams,
    neighbors: &super::heightmap::NeighborHeights,
) -> usize {
    let res = source.resolution;
    let count = res * res;

    if res < 2 || source.heights.len() < count || output.len() < count || mask.len() < count {
        return 0;
    }

    let radius = radius.max(0.001);
    let step = source.size_meters / (res - 1) as f32;
    let half = source.size_meters * 0.5;
    let _grid_scale = (res - 1) as f32;

    let to_grid = |v: f32| ((v + half) / step).round() as isize;

    let min_x = to_grid(center_local.x - radius).clamp(0, res as isize - 1) as usize;
    let max_x = to_grid(center_local.x + radius).clamp(0, res as isize - 1) as usize;
    let min_z = to_grid(center_local.y - radius).clamp(0, res as isize - 1) as usize;
    let max_z = to_grid(center_local.y + radius).clamp(0, res as isize - 1) as usize;

    let max_height = source.max_height.abs().max(0.001);
    let height_range = max_height * 2.0;
    let normalize = |h: f32| (h / height_range + 0.5).clamp(0.0, 1.0);

    let sample_x = |x: usize, z: usize, before: bool| -> f32 {
        if before && x > 0 {
            normalize(source.get(x - 1, z))
        } else if !before && x + 1 < res {
            normalize(source.get(x + 1, z))
        } else if before {
            neighbors
            .left
            .map(|v| normalize(v[z]))
            .unwrap_or_else(|| normalize(source.get(x, z)))
        } else {
            neighbors
            .right
            .map(|v| normalize(v[z]))
            .unwrap_or_else(|| normalize(source.get(x, z)))
        }
    };

    let sample_z = |x: usize, z: usize, before: bool| -> f32 {
        if before && z > 0 {
            normalize(source.get(x, z - 1))
        } else if !before && z + 1 < res {
            normalize(source.get(x, z + 1))
        } else if before {
            neighbors
            .top
            .map(|v| normalize(v[x]))
            .unwrap_or_else(|| normalize(source.get(x, z)))
        } else {
            neighbors
            .bottom
            .map(|v| normalize(v[x]))
            .unwrap_or_else(|| normalize(source.get(x, z)))
        }
    };

    let mut changed = 0;

    for z in min_z..=max_z {
        for x in min_x..=max_x {
            let index = z * res + x;
            let blend = mask[index].clamp(0.0, 1.0);
            if blend <= 1e-5 {
                continue;
            }

            let raw_h = source.get(x, z);
            let height = normalize(raw_h);

            // Физический уклон, приведённый к масштабу шейдера Buffer B
            let slope_x = (sample_x(x, z, false) - sample_x(x, z, true)) * height_range / (2.0 * step);
            let slope_z = (sample_z(x, z, false) - sample_z(x, z, true)) * height_range / (2.0 * step);
            let dx = (slope_x * 0.45).clamp(-1.5, 1.5);
            let dz = (slope_z * 0.45).clamp(-1.5, 1.5);

            // Мировые координаты в масштабе кисти (как uv / BRUSH_SIZE в Shadertoy)
            let world_x = coord.x as f32 * source.size_meters + source.grid_to_local(x, z).x;
            let world_z = coord.y as f32 * source.size_meters + source.grid_to_local(x, z).y;
            let p = Vec2::new(world_x, world_z) / (radius * 2.2).max(12.0);

            let local_pos = source.grid_to_local(x, z);
            let dist_norm = ((local_pos - center_local).length() / radius).clamp(0.0, 1.0);

            // Вес каждой октавы в зависимости от расстояния до центра кисти
            let mut oct_weights = vec![1.0f32; params.octaves];
            let feather = 0.12;
            for (i, w) in oct_weights.iter_mut().enumerate() {
                let [r_min, r_max] = params.octave_rings.get(i).copied().unwrap_or([0.0, 1.0]);
                let enter = ((dist_norm - (r_min - feather)) / feather).clamp(0.0, 1.0);
                let exit = (((r_max + feather) - dist_norm) / feather).clamp(0.0, 1.0);
                let s_in = enter * enter * (3.0 - 2.0 * enter);
                let s_out = exit * exit * (3.0 - 2.0 * exit);
                *w = if r_min <= 0.001 { s_out } else { s_in * s_out };
            }

            let hill_span = (radius * 0.55).max(8.0);
            let fade_target = ((raw_h / hill_span) * 2.0 - 1.0).clamp(-1.0, 1.0);
            let erosion = erosion_filter_weighted(
                p,
                Vec3::new(height, dx, dz),
                fade_target,
                params,
                &oct_weights,
            );

            // Плавное затухание только на внешних 25% радиуса кисти, чтобы не было ступеньки на границе
            let t = ((1.0 - dist_norm) / 0.25).clamp(0.0, 1.0);
            let edge_fade = t * t * (3.0 - 2.0 * t);

            let amplitude_meters = radius * 0.65;
            let next_h = raw_h + erosion.height_delta * amplitude_meters * edge_fade;
            if next_h.is_finite() {
                output[index] = next_h.clamp(-max_height, max_height);
                changed += 1;
            }

        }
    }

    changed
}


/// Вычисляет эрозию для всех переданных чанков.
///
/// Соседние чанки используются для расчёта уклонов на границах.
/// Возвращает отдельные массивы высот, не изменяя исходные карты.
pub fn erode_heightmaps(
    chunks: &std::collections::HashMap<
    bevy::prelude::IVec2,
    &super::heightmap::TerrainHeightmap,
    >,
    params: &ErosionParams,
) -> std::collections::HashMap<bevy::prelude::IVec2, Vec<f32>> {
    use bevy::prelude::IVec2;
    use super::heightmap::{NeighborHeights, TerrainHeightmap};

    let mut results = std::collections::HashMap::with_capacity(chunks.len());

    for (&coord, hm) in chunks {
        let res = hm.resolution;

        if res < 2 {
            results.insert(coord, hm.heights.clone());
            continue;
        }

        let get_neighbor = |offset: IVec2| -> Option<&&TerrainHeightmap> {
            chunks.get(&(coord + offset))
            .filter(|neighbor| neighbor.resolution == res)
        };

        let left = get_neighbor(IVec2::new(-1, 0)).map(|neighbor| {
            (0..res)
            .map(|z| neighbor.get(res - 2, z))
            .collect::<Vec<_>>()
        });

        let right = get_neighbor(IVec2::new(1, 0)).map(|neighbor| {
            (0..res)
            .map(|z| neighbor.get(1, z))
            .collect::<Vec<_>>()
        });

        let top = get_neighbor(IVec2::new(0, -1)).map(|neighbor| {
            (0..res)
            .map(|x| neighbor.get(x, res - 2))
            .collect::<Vec<_>>()
        });

        let bottom = get_neighbor(IVec2::new(0, 1)).map(|neighbor| {
            (0..res)
            .map(|x| neighbor.get(x, 1))
            .collect::<Vec<_>>()
        });

        let neighbors = NeighborHeights {
            left: left.as_deref(),
            right: right.as_deref(),
            top: top.as_deref(),
            bottom: bottom.as_deref(),
        };

        let eroded = erode_heightmap_with_neighbors(
            hm,
            coord,
            params,
            &neighbors,
        );

        results.insert(coord, eroded);
    }

    results
}

pub fn erode_heightmaps_for_coords(
    chunks: &std::collections::HashMap<
    bevy::prelude::IVec2,
    &super::heightmap::TerrainHeightmap,
    >,
    target_coords: &std::collections::HashSet<bevy::prelude::IVec2>,
    params: &ErosionParams,
) -> std::collections::HashMap<bevy::prelude::IVec2, Vec<f32>> {
    use bevy::prelude::IVec2;
    use super::heightmap::{NeighborHeights, TerrainHeightmap};

    let mut results = std::collections::HashMap::new();

    for &coord in target_coords {
        let Some(hm) = chunks.get(&coord) else {
            continue;
        };

        let res = hm.resolution;

        if res < 2 {
            continue;
        }

        let get_neighbor = |offset: IVec2| -> Option<&&TerrainHeightmap> {
            chunks.get(&(coord + offset))
            .filter(|neighbor| neighbor.resolution == res)
        };

        let left = get_neighbor(IVec2::new(-1, 0)).map(|n| {
            (0..res).map(|z| n.get(res - 2, z)).collect::<Vec<_>>()
        });

        let right = get_neighbor(IVec2::new(1, 0)).map(|n| {
            (0..res).map(|z| n.get(1, z)).collect::<Vec<_>>()
        });

        let top = get_neighbor(IVec2::new(0, -1)).map(|n| {
            (0..res).map(|x| n.get(x, res - 2)).collect::<Vec<_>>()
        });

        let bottom = get_neighbor(IVec2::new(0, 1)).map(|n| {
            (0..res).map(|x| n.get(x, 1)).collect::<Vec<_>>()
        });

        let neighbors = NeighborHeights {
            left: left.as_deref(),
            right: right.as_deref(),
            top: top.as_deref(),
            bottom: bottom.as_deref(),
        };

        results.insert(
            coord,
            erode_heightmap_with_neighbors(hm, coord, params, &neighbors),
        );
    }

    results
}

/// Убирает временные результаты эрозии при выключении режима.
pub fn clear_erosion_overrides(
    mut erosion: ResMut<super::TerrainErosionState>,
    mut meshes: ResMut<Assets<Mesh>>,
    chunks: Query<(
        &super::TerrainChunk,
        &super::heightmap::TerrainHeightmap,
        &Mesh3d,
    )>,
) {
    if erosion.mode != super::TerrainErosionMode::Off
        || erosion.height_overrides.is_empty()
    {
        return;
    }

    let terrain_ids: std::collections::HashSet<_> = erosion
        .height_overrides
        .keys()
        .map(|(terrain_id, _)| *terrain_id)
        .collect();

    for terrain_id in terrain_ids {
        let target_coords: std::collections::HashSet<_> = erosion
            .height_overrides
            .keys()
            .filter_map(|(id, coord)| {
                (*id == terrain_id).then_some(*coord)
            })
            .collect();

        let snapshot: Vec<_> = chunks
            .iter()
            .filter(|(chunk, _, _)| chunk.terrain_id == terrain_id)
            .map(|(chunk, hm, mesh)| {
                (chunk.coord, hm, mesh.0.clone())
            })
            .collect();

        if !target_coords.is_empty() && !snapshot.is_empty() {
            super::generator::rebuild_meshes_seamless(
                &target_coords,
                &snapshot,
                &mut meshes,
            );
        }
    }

    erosion.height_overrides.clear();
}

pub fn bake_terrain_erosion(
    mut erosion: ResMut<super::TerrainErosionState>,
    active_terrain: Res<super::ActiveTerrain>,
    mut history: ResMut<crate::engine::history::EditorHistory>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut chunks: Query<(
        Entity,
        &super::TerrainChunk,
        &mut super::heightmap::TerrainHeightmap,
        &Mesh3d,
    )>,
    mut commands: bevy::prelude::Commands,
) {
    if !erosion.bake_requested {
        return;
    }

    erosion.bake_requested = false;

    let Some(terrain_id) = active_terrain.id else {
        return;
    };

    let overrides: std::collections::HashMap<_, _> = erosion
        .height_overrides
        .iter()
        .filter_map(|((id, coord), heights)| {
            (*id == terrain_id).then_some((*coord, heights.clone()))
        })
        .collect();

    if overrides.is_empty() {
        return;
    }

    // Сохраняем исходные высоты для Undo.
    history.begin_heights(
        terrain_id,
        "Bake Terrain Erosion",
        chunks.iter().filter_map(|(_, chunk, hm, _)| {
            (chunk.terrain_id == terrain_id)
            .then_some((chunk.coord, hm))
        }),
    );

    let mut dirty_coords = std::collections::HashSet::new();

    for (entity, chunk, mut hm, _) in &mut chunks {
        if chunk.terrain_id != terrain_id {
            continue;
        }

        let Some(heights) = overrides.get(&chunk.coord) else {
            continue;
        };

        if heights.len() != hm.heights.len() {
            continue;
        }

        hm.heights.clone_from(heights);
        dirty_coords.insert(chunk.coord);
        commands.entity(entity).insert(super::DirtyChunk);
    }

    if dirty_coords.is_empty() {
        return;
    }

    // Записываем результат в историю.
    history.commit_heights(
        terrain_id,
        chunks.iter().filter_map(|(_, chunk, hm, _)| {
            (chunk.terrain_id == terrain_id)
            .then_some((chunk.coord, hm))
        }),
    );

    // После Bake исходная карта становится новой базой.
    erosion.height_overrides.retain(|(id, _), _| *id != terrain_id);
    erosion.mode = super::TerrainErosionMode::Off;

    let snapshot: Vec<_> = chunks
        .iter()
        .filter(|(_, chunk, _, _)| chunk.terrain_id == terrain_id)
        .map(|(_, chunk, hm, mesh)| {
            (chunk.coord, hm, mesh.0.clone())
        })
        .collect();

    super::generator::rebuild_meshes_seamless(
        &dirty_coords,
        &snapshot,
        &mut meshes,
    );
}

/// Показывает контур отдельной кисти эрозии над ландшафтом.
pub fn update_erosion_brush_gizmo(
    mouse: Res<ButtonInput<MouseButton>>,
    interaction: Res<ViewportInteraction>,
    active_terrain: Res<super::ActiveTerrain>,
    brush: Res<super::ErosionBrush>,
    erosion: Res<super::TerrainErosionState>,
    settings: Res<LevelSettings>,
    window_q: Query<&Window, With<PrimaryWindow>>,
    camera_q: Query<(&Camera, &GlobalTransform), With<FlyCamera>>,
    terrain_q: Query<(
        &super::TerrainChunk,
        &super::heightmap::TerrainHeightmap,
        &GlobalTransform,
    )>,
    mut gizmos: Gizmos<EditorGizmos>,
) {
    if !interaction.is_tool_active(ActiveViewportTool::TerrainErosion, &mouse) {
        return;
    }

    let Some(terrain_id) = active_terrain.id else {
        return;
    };

    let Ok(window) = window_q.single() else {
        return;
    };
    let Some(cursor_pos) = window.cursor_position() else {
        return;
    };

    let Ok((camera, camera_gtf)) = camera_q.single() else {
        return;
    };
    let Ok(ray) = camera.viewport_to_world(camera_gtf, cursor_pos) else {
        return;
    };

    let mut best_hit: Option<(f32, Vec3)> = None;

    for (chunk, heightmap, terrain_gtf) in &terrain_q {
        if chunk.terrain_id != terrain_id {
            continue;
        }

        let inverse = terrain_gtf.to_matrix().inverse();
        let local_origin = inverse.transform_point3(ray.origin);
        let local_direction = inverse
            .transform_vector3(*ray.direction)
            .normalize_or_zero();

        let Some(hit_local) =
            heightmap.raycast_local(local_origin, local_direction)
            else {
                continue;
            };

        let hit_world = terrain_gtf.transform_point(hit_local);
        let distance = ray.origin.distance_squared(hit_world);

        if best_hit.is_none_or(|(best_distance, _)| distance < best_distance) {
            best_hit = Some((distance, hit_world));
        }
    }

    let Some((_, hit)) = best_hit else {
        return;
    };

    let circle_transform = Isometry3d::new(
        hit + Vec3::Y * 0.15,
        Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
    );

    gizmos.circle(
        circle_transform,
        brush.radius,
        Color::srgb(0.25, 0.85, 1.0),
    );

    // Концентрические кольца зон октав
    let total = erosion.params.octaves.max(1) as f32;
    for (i, &[r_min, r_max]) in erosion
        .params
        .octave_rings
        .iter()
        .take(erosion.params.octaves)
        .enumerate()
        {
            let t = i as f32 / total;
            let ring_color = Color::srgba(0.35 + 0.55 * t, 0.85 - 0.35 * t, 1.0, 0.75);

            if r_min > 0.01 {
                gizmos.circle(circle_transform, brush.radius * r_min, ring_color);
            }
            if r_max < 0.99 && (r_max - r_min) > 0.01 {
                gizmos.circle(circle_transform, brush.radius * r_max, ring_color);
            }
        }
    {}

}

/// Обработка отдельной кисти эрозии.
/// Исходная карта хранится отдельно, результат фильтра записывается в TerrainHeightmap.
/// Обработка отдельной кисти эрозии.
pub fn update_terrain_erosion_brush(
    mouse: Res<ButtonInput<MouseButton>>,
    keyboard: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    settings: Res<LevelSettings>,
    interaction: Res<ViewportInteraction>,
    active_terrain: Res<super::ActiveTerrain>,
    mut brush: ResMut<super::ErosionBrush>,
    erosion: Res<super::TerrainErosionState>,
    mut history: ResMut<crate::engine::history::EditorHistory>,
    mut meshes: ResMut<Assets<Mesh>>,
    window_q: Query<&Window, With<PrimaryWindow>>,
    camera_q: Query<(&Camera, &GlobalTransform), With<FlyCamera>>,
    mut terrain_q: Query<(
        Entity,
        &TerrainChunk,
        &GlobalTransform,
        &mut TerrainHeightmap,
        &mut Mesh3d,
        Option<&mut MeshMaterial3d<crate::engine::materials::GraphMaterial>>,
        Option<&mut super::generator::GpuActiveChunk>,
    )>,
    mut commands: Commands,
    mut gpu_render: super::generator::GpuTerrainParams,
) {
    let brush = &mut *brush;
    // Завершаем штрих при отпускании ЛКМ.
    if brush.stroke_active && !mouse.pressed(MouseButton::Left) {
        if let Some(terrain_id) = active_terrain.id {
            history.commit_heights(
                terrain_id,
                terrain_q.iter().filter_map(|(_, chunk, _, hm, _, _, _)| {
                    (chunk.terrain_id == terrain_id).then_some((chunk.coord, hm))
                }),
            );
        }

        brush.stroke_active = false;
        brush.last_stroke_pos = None;
        brush.stroke_sources.clear();
        brush.stroke_raw.clear();
        brush.stroke_masks.clear();
        return;
    }

    if !interaction.is_tool_active(ActiveViewportTool::TerrainErosion, &mouse) {
        return;
    }

    let Some(terrain_id) = active_terrain.id else {
        return;
    };

    if !mouse.pressed(MouseButton::Left) {
        return;
    }

    let Ok(window) = window_q.single() else {
        return;
    };
    let Some(cursor_pos) = window.cursor_position() else {
        return;
    };

    let Ok((camera, camera_gtf)) = camera_q.single() else {
        return;
    };
    let Ok(ray) = camera.viewport_to_world(camera_gtf, cursor_pos) else {
        return;
    };

    let chunk_size = settings.space.cell_edge_length;

    // Ищем ближайшее пересечение луча с ландшафтом.
    let mut best_hit: Option<(f32, Vec2)> = None;

    for (_, chunk, terrain_gtf, heightmap, _, _, _) in terrain_q.iter() {
        if chunk.terrain_id != terrain_id {
            continue;
        }

        let inverse = terrain_gtf.to_matrix().inverse();
        let local_origin = inverse.transform_point3(ray.origin);
        let local_direction = inverse
            .transform_vector3(*ray.direction)
            .normalize_or_zero();

        let Some(hit_local) = heightmap.raycast_local(local_origin, local_direction) else {
            continue;
        };

        let hit_world = terrain_gtf.transform_point(hit_local);
        let distance = ray.origin.distance_squared(hit_world);

        if best_hit.is_none_or(|(best_distance, _)| distance < best_distance) {
            let grid_xz = Vec2::new(
                chunk.coord.x as f32 * chunk_size + hit_local.x,
                chunk.coord.y as f32 * chunk_size + hit_local.z,
            );
            best_hit = Some((distance, grid_xz));
        }
    }

    let Some((_, hit_grid_xz)) = best_hit else {
        return;
    };

    if !brush.stroke_active {
        history.begin_heights(
            terrain_id,
            "Erosion Brush",
            std::iter::empty::<(IVec2, &super::heightmap::TerrainHeightmap)>(),
        );
        brush.stroke_active = true;
        brush.last_stroke_pos = None;
        brush.stroke_sources.clear();
        brush.stroke_raw.clear();
        brush.stroke_masks.clear();
    }

    let points = if let Some(previous) = brush.last_stroke_pos {
        interpolate_stroke_points(previous, hit_grid_xz, brush.radius * 0.2)
    } else {
        vec![hit_grid_xz]
    };
    brush.last_stroke_pos = Some(hit_grid_xz);

    let shift = keyboard.pressed(KeyCode::ShiftLeft) || keyboard.pressed(KeyCode::ShiftRight);
    let direction = if shift { -1.0 } else { 1.0 };
    let delta_time = time.delta_secs() / points.len().max(1) as f32;
    let params = &erosion.params;
    let brush_radius = brush.radius;
    let brush_strength = brush.strength;

    // Накапливаем базовый рельеф (stroke_raw) и маску силы эрозии (stroke_masks)
    let mut touched_points: Vec<(IVec2, Vec2)> = Vec::new();
    for point in points {
        for (_, chunk, _, heightmap, _, _, _) in terrain_q.iter() {
            if chunk.terrain_id != terrain_id {
                continue;
            }
            let chunk_origin = Vec2::new(
                chunk.coord.x as f32 * chunk_size,
                chunk.coord.y as f32 * chunk_size,
            );
            let center_local = point - chunk_origin;
            let half_chunk = heightmap.size_meters * 0.5;
            if center_local.x.abs() > half_chunk + brush_radius
                || center_local.y.abs() > half_chunk + brush_radius
            {
                continue;
            }

            if !brush.stroke_raw.contains_key(&chunk.coord) {
                history.capture_height_chunk(terrain_id, chunk.coord, heightmap);
                let snapshot = heightmap.clone();
                let len = snapshot.heights.len();
                brush.stroke_sources.insert(chunk.coord, snapshot.clone());
                brush.stroke_raw.insert(chunk.coord, snapshot);
                brush.stroke_masks.insert(chunk.coord, vec![0.0; len]);
            }

            let raw = brush.stroke_raw.get_mut(&chunk.coord).unwrap();
            let mask = brush.stroke_masks.get_mut(&chunk.coord).unwrap();
            let res = raw.resolution;
            let step = raw.size_meters / (res - 1) as f32;
            let half = raw.size_meters * 0.5;
            let to_grid = |v: f32| ((v + half) / step).floor() as isize;

            let min_x = to_grid(center_local.x - brush_radius).clamp(0, res as isize - 1) as usize;
            let max_x = to_grid(center_local.x + brush_radius).clamp(0, res as isize - 1) as usize;
            let min_z = to_grid(center_local.y - brush_radius).clamp(0, res as isize - 1) as usize;
            let max_z = to_grid(center_local.y + brush_radius).clamp(0, res as isize - 1) as usize;

            for z in min_z..=max_z {
                for x in min_x..=max_x {
                    let profile =
                        erosion_brush_delta(raw.grid_to_local(x, z), center_local, brush_radius);
                    if profile.x <= 0.0 {
                        continue;
                    }
                    let idx = z * res + x;
                    let new_h = raw.get(x, z) + direction * brush_strength * delta_time * profile.x;
                    raw.set(x, z, new_h);
                    mask[idx] = (mask[idx] + profile.x * (delta_time * 8.0 + 0.15)).min(1.0);
                }
            }
            touched_points.push((chunk.coord, center_local));
        }
    }

    if touched_points.is_empty() {
        return;
    }

    // Собираем высоты соседей из stroke_raw / terrain_q и применяем эрозию с учётом швов
    let base_map: std::collections::HashMap<IVec2, super::heightmap::TerrainHeightmap> = terrain_q
        .iter()
        .filter(|(_, chunk, _, _, _, _, _)| chunk.terrain_id == terrain_id)
        .map(|(_, chunk, _, hm, _, _, _)| {
            let src = brush.stroke_raw.get(&chunk.coord).unwrap_or(hm).clone();
            (chunk.coord, src)
        })
        .collect();

    let mut dirty_coords = HashSet::new();
    for (coord, center_local) in touched_points {
        let Some(raw) = brush.stroke_raw.get(&coord) else {
            continue;
        };
        let Some(mask) = brush.stroke_masks.get(&coord) else {
            continue;
        };
        let res = raw.resolution;
        let get_n = |off: IVec2| base_map.get(&(coord + off)).filter(|n| n.resolution == res);

        let left = get_n(IVec2::new(-1, 0)).map(|n| (0..res).map(|z| n.get(res - 2, z)).collect::<Vec<_>>());
        let right = get_n(IVec2::new(1, 0)).map(|n| (0..res).map(|z| n.get(1, z)).collect::<Vec<_>>());
        let top = get_n(IVec2::new(0, -1)).map(|n| (0..res).map(|x| n.get(x, res - 2)).collect::<Vec<_>>());
        let bottom = get_n(IVec2::new(0, 1)).map(|n| (0..res).map(|x| n.get(x, 1)).collect::<Vec<_>>());

        let neighbors = super::heightmap::NeighborHeights {
            left: left.as_deref(),
            right: right.as_deref(),
            top: top.as_deref(),
            bottom: bottom.as_deref(),
        };

        for (entity, chunk, _, mut heightmap, _, _, _) in &mut terrain_q {
            if chunk.terrain_id == terrain_id && chunk.coord == coord {
                let changed = erode_heightmap_region(
                    raw,
                    mask,
                    &mut heightmap.heights,
                    coord,
                    center_local,
                    brush_radius,
                    &params,
                    &neighbors,
                );
                if changed > 0 {
                    dirty_coords.insert(coord);
                    commands.entity(entity).insert(super::DirtyChunk);
                }
                break;
            }
        }
    }

    if dirty_coords.is_empty() {
        return;
    }

    // Сшиваем границы затронутых чанков и перестраиваем меши
    let edge_snapshot: std::collections::HashMap<IVec2, super::heightmap::TerrainHeightmap> =
        terrain_q
        .iter()
        .filter(|(_, chunk, _, _, _, _, _)| chunk.terrain_id == terrain_id)
        .map(|(_, chunk, _, hm, _, _, _)| (chunk.coord, hm.clone()))
        .collect();

    for (_, chunk, _, mut hm, _, _, _) in &mut terrain_q {
        if chunk.terrain_id != terrain_id || !dirty_coords.contains(&chunk.coord) {
            continue;
        }
        let res = hm.resolution;

        if let Some(left) = edge_snapshot
            .get(&(chunk.coord + IVec2::new(-1, 0)))
            .filter(|n| n.resolution == res)
        {
            for z in 0..res {
                let avg = 0.5 * (hm.get(0, z) + left.get(res - 1, z));
                hm.set(0, z, avg);
            }
        }
        if let Some(right) = edge_snapshot
            .get(&(chunk.coord + IVec2::new(1, 0)))
            .filter(|n| n.resolution == res)
        {
            for z in 0..res {
                let avg = 0.5 * (hm.get(res - 1, z) + right.get(0, z));
                hm.set(res - 1, z, avg);
            }
        }
        if let Some(top) = edge_snapshot
            .get(&(chunk.coord + IVec2::new(0, -1)))
            .filter(|n| n.resolution == res)
        {
            for x in 0..res {
                let avg = 0.5 * (hm.get(x, 0) + top.get(x, res - 1));
                hm.set(x, 0, avg);
            }
        }
        if let Some(bottom) = edge_snapshot
            .get(&(chunk.coord + IVec2::new(0, 1)))
            .filter(|n| n.resolution == res)
        {
            for x in 0..res {
                let avg = 0.5 * (hm.get(x, res - 1) + bottom.get(x, 0));
                hm.set(x, res - 1, avg);
            }
        }
    }

    super::generator::update_chunks_visual(
        &mut commands,
        &mut gpu_render,
        &mut meshes,
        terrain_id,
        &dirty_coords,
        &mut terrain_q,
    );

}
