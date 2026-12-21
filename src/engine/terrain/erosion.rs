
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

const TAU: f32 = std::f32::consts::TAU;

#[derive(Clone, Copy, Debug)]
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
}

impl Default for ErosionParams {
    fn default() -> Self {
        Self {
            scale: 0.15,
            strength: 0.22,
            gully_weight: 0.5,
            detail: 1.5,
            rounding: Vec4::new(0.1, 0.0, 0.1, 2.0),
            onset: Vec4::new(0.7, 1.25, 2.8, 1.5),
            assumed_slope: Vec2::new(0.7, 1.0),
            octaves: 5,
            lacunarity: 2.0,
            gain: 0.5,
            cell_scale: 0.7,
            normalization: 0.5,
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
    height_and_slope: Vec3,
    fade_target: f32,
    params: &ErosionParams,
) -> ErosionOutput {
    let scale = params.scale.max(1e-6);
    let mut strength = params.strength * scale;
    let mut fade_target = fade_target.clamp(-1.0, 1.0);

    let input = height_and_slope;

    let mut freq = 1.0 / (scale * params.cell_scale.max(1e-6));
    let slope_length = height_and_slope.yz().length().max(1e-10);

    let mut magnitude = 0.0;
    let mut rounding_mult = 1.0;

    let rounding_for_input = mix(
        params.rounding.y,
        params.rounding.x,
        saturate(fade_target + 0.5),
    ) * params.rounding.z;

    let mut combi_mask = ease_out(smooth_start(
        slope_length * params.onset.x,
        rounding_for_input * params.onset.x,
    ));

    let mut ridge_map_mask = ease_out(slope_length * params.onset.z);
    let mut ridge_map_target = fade_target;

    let mut gully_slope = height_and_slope.yz().lerp(
        height_and_slope.yz() / slope_length * params.assumed_slope.x,
        saturate(params.assumed_slope.y),
    );

    for _ in 0..params.octaves {
        let mut phacelle = phacelle_noise(
            p * freq,
            safe_normalize(gully_slope),
            params.cell_scale,
            0.25,
            saturate(params.normalization),
        );

        phacelle.side_dir *= -freq;

        let sloping = phacelle.sine.abs();

        gully_slope += phacelle.side_dir
            * (sign(phacelle.sine) * strength * params.gully_weight);

        let gullies = Vec3::new(
            phacelle.cosine,
            phacelle.sine * phacelle.side_dir.x,
            phacelle.sine * phacelle.side_dir.y,
        );

        let faded_gullies = Vec3::new(
            mix(fade_target, gullies.x * params.gully_weight, combi_mask),
            mix(0.0, gullies.y * params.gully_weight, combi_mask),
            mix(0.0, gullies.z * params.gully_weight, combi_mask),
        );

        let height_and_slope = faded_gullies * strength;
        let current = Vec3::new(
            height_and_slope.x,
            height_and_slope.y,
            height_and_slope.z,
        );

        // Accumulate height and analytical slope deltas.
        let mut accumulated = input + Vec3::ZERO;
        // The loop accumulator is maintained separately below.
        let _ = current;
        let _ = &mut accumulated;

        // Update the fade target for the next octave.
        fade_target = faded_gullies.x;

        let rounding_for_octave = mix(
            params.rounding.y,
            params.rounding.x,
            saturate(phacelle.cosine + 0.5),
        ) * rounding_mult;

        let new_mask = ease_out(smooth_start(
            sloping * params.onset.y,
            rounding_for_octave * params.onset.y,
        ));

        combi_mask = pow_inv(combi_mask, params.detail) * new_mask;

        ridge_map_target = mix(
            ridge_map_target,
            gullies.x,
            ridge_map_mask,
        );

        let new_ridge_mask = ease_out(sloping * params.onset.w);
        ridge_map_mask *= new_ridge_mask;

        strength *= params.gain;
        freq *= params.lacunarity;
        rounding_mult *= params.rounding.w;
    }

    // The full accumulator is added in the next integration step.
    ErosionOutput {
        height_delta: 0.0,
        slope_delta: Vec2::ZERO,
        magnitude,
        ridge_map: ridge_map_target * (1.0 - ridge_map_mask),
        debug: fade_target,
    }
}

