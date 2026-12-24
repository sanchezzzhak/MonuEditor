use super::{MonuEnvironmentRuntime, MonuEnvironmentSettings, WeatherPreset, WeatherTransition};
use bevy::ecs::system::SystemParam;
use bevy::math::DVec3;
use bevy::prelude::*;
use std::time::Duration;
use super::clouds::CloudNoise3D;

#[derive(SystemParam)]
pub struct MonuEnvironmentApi<'w> {
    pub settings: ResMut<'w, MonuEnvironmentSettings>,
    pub runtime: ResMut<'w, MonuEnvironmentRuntime>,
    pub noise: Option<Res<'w, CloudNoise3D>>,
}

impl<'w> MonuEnvironmentApi<'w> {
    pub fn transition_to(&mut self, preset: WeatherPreset, duration: Duration) {
        let mut target = self.settings.clone();
        preset.apply_to(&mut target);

        let secs = duration.as_secs_f32();
        if secs <= 0.01 {
            *self.settings = target;
            self.runtime.active_transition = None;
        } else {
            self.runtime.active_transition = Some(WeatherTransition {
                from: self.settings.clone(),
                to: target,
                elapsed: 0.0,
                duration: secs,
            });
        }
    }

    /// Точная 3D-плотность облака в мировой точке (0.0..=1.0) для драконов и AI
    pub fn sample_cloud_density_at(&self, world_pos: DVec3) -> f32 {
        if !self.settings.features.clouds.enabled {
            return 0.0;
        }
        let Some(noise) = &self.noise else {
            return self.cloud_altitude_factor(world_pos);
        };
        noise.evaluate_density_at(
            world_pos,
            self.runtime.wind_offset_meters,
            self.settings.clouds.altitude,
            self.settings.clouds.thickness,
            self.settings.clouds.coverage,
            self.settings.clouds.density,
            self.settings.clouds.shape_scale,
        )
    }

    pub fn sample_wind_at(&self, world_pos: DVec3) -> Vec3 {
        if !self.settings.features.wind.enabled {
            return Vec3::ZERO;
        }
        let altitude_factor = 1.0 + (world_pos.y as f32 / 2000.0).clamp(0.0, 1.5) * 0.4;
        self.runtime.current_wind_vec * altitude_factor
    }

    pub fn cloud_altitude_factor(&self, world_pos: DVec3) -> f32 {
        if !self.settings.features.clouds.enabled || self.settings.clouds.coverage <= 0.05 {
            return 0.0;
        }
        let bottom = self.settings.clouds.altitude as f64;
        let top = bottom + self.settings.clouds.thickness as f64;
        if world_pos.y < bottom || world_pos.y > top {
            return 0.0;
        }
        let h = ((world_pos.y - bottom) / (top - bottom).max(1.0)) as f32;
        let edge = (h * std::f32::consts::PI).sin();
        (edge * self.settings.clouds.coverage).clamp(0.0, 1.0)
    }

    pub fn trigger_lightning(&mut self, world_pos: Option<DVec3>) {
        self.runtime.pending_lightning_pos = world_pos;
        self.runtime.lightning_flash = 1.0;
        self.runtime.lightning_timer = 0.0;
    }
}

pub(crate) fn update_weather_transitions(
    time: Res<Time>,
    mut settings: ResMut<MonuEnvironmentSettings>,
    mut runtime: ResMut<MonuEnvironmentRuntime>,
) {
    let Some(mut tr) = runtime.active_transition.take() else {
        return;
    };

    tr.elapsed += time.delta_secs();
    let t = (tr.elapsed / tr.duration.max(0.001)).clamp(0.0, 1.0);
    let k = t * t * (3.0 - 2.0 * t);

    settings.clouds.coverage = tr.from.clouds.coverage.lerp(tr.to.clouds.coverage, k);
    settings.clouds.density = tr.from.clouds.density.lerp(tr.to.clouds.density, k);
    settings.clouds.thickness = tr.from.clouds.thickness.lerp(tr.to.clouds.thickness, k);
    settings.clouds.silver_lining = tr.from.clouds.silver_lining.lerp(tr.to.clouds.silver_lining, k);
    settings.fog_density = tr.from.fog_density.lerp(tr.to.fog_density, k);
    settings.god_rays_intensity = tr.from.god_rays_intensity.lerp(tr.to.god_rays_intensity, k);
    settings.wind_speed = tr.from.wind_speed.lerp(tr.to.wind_speed, k);
    settings.wind_gust_strength = tr.from.wind_gust_strength.lerp(tr.to.wind_gust_strength, k);
    settings.rain_intensity = tr.from.rain_intensity.lerp(tr.to.rain_intensity, k);
    settings.snow_intensity = tr.from.snow_intensity.lerp(tr.to.snow_intensity, k);
    settings.lightning_frequency = tr.from.lightning_frequency.lerp(tr.to.lightning_frequency, k);
    settings.surface_wetness = tr.from.surface_wetness.lerp(tr.to.surface_wetness, k);
    settings.snow_coverage = tr.from.snow_coverage.lerp(tr.to.snow_coverage, k);

    if t < 1.0 {
        runtime.active_transition = Some(tr);
    }
}

