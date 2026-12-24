use super::{
    EnvironmentCamera, MonuEnvironmentRuntime, MonuEnvironmentSettings, MoonLight, SkyRenderMode,
    SunLight,
};
use crate::engine::app::WorldGridRoot;
use crate::engine::settings::LevelSettings;
use bevy::light::atmosphere::ScatteringMedium;
use bevy::light::Atmosphere;
use bevy::prelude::*;
use big_space::prelude::CellCoord;

#[derive(Component)]
pub(crate) struct MonuBevyAtmosphereEntity;

pub(crate) fn ensure_environment_lights(
    mut commands: Commands,
    roots: Query<Entity, With<WorldGridRoot>>,
    suns: Query<Entity, With<SunLight>>,
    moons: Query<Entity, With<MoonLight>>,
) {
    let Ok(root) = roots.single() else {
        return;
    };

    if suns.is_empty() {
        let sun = commands
            .spawn((
                Name::new("SunLight"),
                SunLight,
                DirectionalLight {
                    illuminance: 32_000.0,
                    shadow_maps_enabled: true,
                    ..default()
                },
                Transform::default(),
                CellCoord::default(),
            ))
            .id();
        commands.entity(root).add_child(sun);
    }

    if moons.is_empty() {
        let moon = commands
            .spawn((
                Name::new("MoonLight"),
                MoonLight,
                DirectionalLight {
                    illuminance: 0.0,
                    shadow_maps_enabled: false,
                    ..default()
                },
                Transform::default(),
                CellCoord::default(),
            ))
            .id();
        commands.entity(root).add_child(moon);
    }
}

pub(crate) fn update_lighting_and_atmosphere(
    mut commands: Commands,
    time: Res<Time>,
    level: Res<LevelSettings>,
    mut settings: ResMut<MonuEnvironmentSettings>,
    mut runtime: ResMut<MonuEnvironmentRuntime>,
    mut clear_color: ResMut<ClearColor>,
    mut ambient: ResMut<GlobalAmbientLight>,
    mut mediums: ResMut<Assets<ScatteringMedium>>,
    atmo_q: Query<Entity, With<MonuBevyAtmosphereEntity>>,
    mut sun_q: Query<(&mut DirectionalLight, &mut Transform), (With<SunLight>, Without<MoonLight>)>,
    mut moon_q: Query<(&mut DirectionalLight, &mut Transform), (With<MoonLight>, Without<SunLight>)>,
    mut cam_q: Query<(Entity, Option<&mut DistanceFog>), With<EnvironmentCamera>>,
) {
    if settings.time_speed.abs() > 0.0001 {
        settings.time_of_day =
            (settings.time_of_day + time.delta_secs() * settings.time_speed / 3600.0)
            .rem_euclid(24.0);
    }

    let day_angle = ((settings.time_of_day - 6.0) / 24.0) * std::f32::consts::TAU;
    let lat_rad = settings.latitude_deg.to_radians();
    let az_rad = settings.sun_azimuth_deg.to_radians();

    let raw_sun = Vec3::new(
        day_angle.cos(),
        day_angle.sin() * lat_rad.sin(),
        day_angle.sin() * lat_rad.cos(),
    )
        .normalize();

    let sun_dir = (Quat::from_rotation_y(az_rad) * raw_sun).normalize();
    let moon_dir = -sun_dir;

    runtime.sun_direction = sun_dir;
    runtime.moon_direction = moon_dir;

    let sun_elev = sun_dir.y;
    runtime.is_night = sun_elev < -0.05;

    let cloud_dim = if settings.features.clouds.enabled {
        1.0 - (settings.clouds.coverage * 0.65).clamp(0.0, 0.75)
    } else {
        1.0
    };

    let day_factor = smoothstep(-0.08, 0.25, sun_elev);
    let sunset_factor = (1.0 - (sun_elev.abs() / 0.25).clamp(0.0, 1.0)).powf(1.5);
    let night_factor = smoothstep(0.05, -0.2, sun_elev);

    let noon_color = Vec3::new(1.0, 0.97, 0.92);
    let sunset_color = Vec3::new(1.0, 0.48, 0.22);
    let sun_rgb = noon_color.lerp(sunset_color, sunset_factor);
    runtime.sun_color = LinearRgba::rgb(sun_rgb.x, sun_rgb.y, sun_rgb.z);

    let moon_phase_gain = 0.25 + 0.75 * (1.0 - (settings.moon_phase - 0.5).abs() * 2.0);
    runtime.current_sun_illuminance = settings.max_sun_illuminance * day_factor * cloud_dim;
    runtime.current_moon_illuminance =
        settings.max_moon_illuminance * night_factor * moon_phase_gain * cloud_dim;

    if settings.features.lighting.enabled {
        for (mut light, mut tf) in &mut sun_q {
            light.illuminance = runtime.current_sun_illuminance;
            light.color = Color::LinearRgba(runtime.sun_color);
            light.shadow_maps_enabled =
                level.env.shadows_enabled && runtime.current_sun_illuminance > 100.0;
            tf.rotation = Transform::IDENTITY.looking_to(-sun_dir, Vec3::Y).rotation;
        }

        for (mut light, mut tf) in &mut moon_q {
            light.illuminance = runtime.current_moon_illuminance;
            light.color = Color::LinearRgba(runtime.moon_color);
            light.shadow_maps_enabled = level.env.shadows_enabled
                && runtime.current_sun_illuminance <= 100.0
                && runtime.current_moon_illuminance > 20.0;
            tf.rotation = Transform::IDENTITY.looking_to(-moon_dir, Vec3::Y).rotation;
        }

        let lightning_boost = runtime.lightning_flash * 1800.0;
        ambient.brightness = settings
            .ambient_night_brightness
            .lerp(settings.ambient_day_brightness, day_factor)
            + lightning_boost;
    }

    let day_sky = Vec3::from_array(settings.sky_horizon_tint);
    let night_sky = Vec3::new(0.02, 0.03, 0.06);
    let storm_sky = Vec3::new(0.22, 0.25, 0.30);

    let mut fog_rgb = night_sky
        .lerp(day_sky, day_factor)
        .lerp(sunset_color * 0.75, sunset_factor * 0.65);

    if settings.features.clouds.enabled {
        fog_rgb = fog_rgb.lerp(storm_sky, (settings.clouds.coverage - 0.5).max(0.0) * 1.1);
    }
    fog_rgb += Vec3::new(0.4, 0.5, 0.8) * (runtime.lightning_flash * 0.5);

    runtime.current_fog_color = LinearRgba::rgb(fog_rgb.x, fog_rgb.y, fog_rgb.z);
    clear_color.0 = Color::LinearRgba(runtime.current_fog_color);

    let use_bevy_atmo = settings.features.sky.enabled
        && matches!(
            settings.sky_mode,
            SkyRenderMode::BevyAtmosphere | SkyRenderMode::Hybrid
        );

    if use_bevy_atmo && atmo_q.is_empty() {
        let medium = mediums.add(ScatteringMedium::default());
        commands.spawn((
            Name::new("BevyAtmosphere"),
            MonuBevyAtmosphereEntity,
            Atmosphere::earth(medium),
        ));
    } else if !use_bevy_atmo && !atmo_q.is_empty() {
        for ent in &atmo_q {
            commands.entity(ent).despawn();
        }
    }

    for (cam_ent, fog_opt) in &mut cam_q {
        if let Some(mut fog) = fog_opt {
            if !settings.features.fog.enabled {
                fog.falloff = FogFalloff::Linear {
                    start: 1_000_000.0,
                    end: 1_000_001.0,
                };
            } else {
                fog.color = Color::LinearRgba(runtime.current_fog_color);
                fog.falloff = FogFalloff::ExponentialSquared {
                    density: settings.fog_density,
                };
            }
        } else if settings.features.fog.enabled {
            commands.entity(cam_ent).insert(DistanceFog {
                color: Color::LinearRgba(runtime.current_fog_color),
                falloff: FogFalloff::ExponentialSquared {
                    density: settings.fog_density,
                },
                ..default()
            });
        }
    }
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
