use super::{EnvironmentCamera, MonuEnvironmentRuntime, MonuEnvironmentSettings};
use crate::engine::settings::LevelSettings;
use bevy::math::DVec3;
use bevy::prelude::*;
use big_space::prelude::CellCoord;

pub(crate) fn update_wind_and_lightning(
    time: Res<Time>,
    settings: Res<MonuEnvironmentSettings>,
    level: Res<LevelSettings>,
    cameras: Query<(&Transform, Option<&CellCoord>), With<EnvironmentCamera>>,
    mut runtime: ResMut<MonuEnvironmentRuntime>,
) {
    let dt = time.delta_secs();
    let elapsed = time.elapsed_secs();

    if settings.features.wind.enabled {
        let rad = settings.wind_direction_deg.to_radians();
        let dir = Vec3::new(rad.cos(), 0.0, rad.sin());

        let gust = if settings.features.wind.quality > 0.1 {
            let phase = elapsed * settings.wind_gust_frequency * std::f32::consts::TAU;
            (phase.sin() * 0.6 + (phase * 2.37).cos() * 0.4) * settings.wind_gust_strength
        } else {
            0.0
        };

        let effective_speed = (settings.wind_speed * (1.0 + gust)).max(0.0);
        let wind_vec = dir * effective_speed;
        runtime.current_wind_vec = wind_vec;
        runtime.wind_offset_meters += wind_vec.as_dvec3() * dt as f64;

    } else {
        runtime.current_wind_vec = Vec3::ZERO;
    }

    if !settings.features.weather_fx.enabled {
        runtime.lightning_flash = 0.0;
        return;
    }

    if runtime.lightning_flash > 0.0 {
        runtime.lightning_timer += dt;
        let t = runtime.lightning_timer;
        if t < 0.08 {
            runtime.lightning_flash = 1.0;
        } else if t < 0.14 {
            runtime.lightning_flash = 0.25;
        } else if t < 0.22 {
            runtime.lightning_flash = 0.85;
        } else {
            runtime.lightning_flash = (runtime.lightning_flash - dt * 3.5).max(0.0);
        }
    }

    let cam_world_pos = cameras
        .iter()
        .next()
        .map(|(tf, cell_opt)| {
            if let Some(cell) = cell_opt {
                level.space.to_world_pos(*cell, tf.translation)
            } else {
                tf.translation.as_dvec3()
            }
        })
        .unwrap_or(DVec3::ZERO);

    if let Some(forced_pos) = runtime.pending_lightning_pos.take() {
        runtime.lightning_world_pos = forced_pos;
        return;
    }

    if settings.lightning_frequency > 0.001 {
        runtime.lightning_cooldown -= dt;
        if runtime.lightning_cooldown <= 0.0 {
            let hash1 = (elapsed * 12.9898).sin() * 43758.5453;
            let hash2 = (elapsed * 78.233).cos() * 19341.123;
            let rx = (hash1.fract() - 0.5) * 16_000.0;
            let rz = (hash2.fract() - 0.5) * 16_000.0;
            let cloud_mid_y = (settings.clouds.altitude + settings.clouds.thickness * 0.4) as f64;

            runtime.lightning_world_pos =
                DVec3::new(cam_world_pos.x + rx as f64, cloud_mid_y, cam_world_pos.z + rz as f64);
            runtime.lightning_flash = 1.0;
            runtime.lightning_timer = 0.0;

            let jitter = 0.5 + hash1.fract().abs();
            runtime.lightning_cooldown = (jitter / settings.lightning_frequency).clamp(1.2, 25.0);
        }
    }
}

