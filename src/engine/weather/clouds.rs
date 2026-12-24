pub mod material;

use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use big_space::prelude::{BigSpace, CellCoord};
use material::MonuCloudMaterial;
use crate::engine::weather::{MonuWeatherSettings, WeatherCamera};

#[derive(Component)]
struct MonuCloudVolume;

/// Собственные настройки облачного рендерера Monu.
/// Не зависят от bevy_weather.
#[derive(Resource, Reflect, Serialize, Deserialize, Debug, Clone)]
#[reflect(Resource)]
#[serde(default)]
pub struct MonuCloudSettings {
    pub enabled: bool,

    // Общая форма облачного слоя
    pub coverage: f32,
    pub density: f32,
    pub altitude: f32,
    pub thickness: f32,

    // Движение
    pub wind_direction: [f32; 2],
    pub wind_speed: f32,

    // Процедурная детализация
    pub shape_scale: f32,
    pub detail_scale: f32,
    pub detail_strength: f32,

    // Оптические свойства
    pub extinction: f32,
    pub scattering: f32,

    // Производительность
    pub render_scale: f32,
    pub max_steps: u32,
    pub light_steps: u32,
}

impl Default for MonuCloudSettings {
    fn default() -> Self {
        Self {
            enabled: true,

            coverage: 0.45,
            density: 0.65,
            altitude: 1800.0,
            thickness: 2500.0,

            wind_direction: [1.0, 0.0],
            wind_speed: 12.0,

            shape_scale: 0.00035,
            detail_scale: 0.003,
            detail_strength: 0.35,

            extinction: 0.8,
            scattering: 0.7,

            render_scale: 0.25,
            max_steps: 32,
            light_steps: 2,
        }
    }
}

pub struct MonuCloudsPlugin;

impl Plugin for MonuCloudsPlugin {
    fn build(&self, app: &mut App) {
        app.register_type::<MonuCloudSettings>()
            .init_resource::<MonuCloudSettings>()
            .add_plugins(MaterialPlugin::<MonuCloudMaterial>::default())
            .add_systems(
                Update,
                (
                    spawn_cloud_volume,
                    follow_camera,
                    update_cloud_material,
                ),
            );
    }
}

fn follow_camera(
    cameras: Query<
    (&Transform, &CellCoord),
    (With<WeatherCamera>, Without<MonuCloudVolume>),
    >,
    mut volumes: Query<
    (&mut Transform, &mut CellCoord),
    (With<MonuCloudVolume>, Without<WeatherCamera>),
    >,
    settings: Res<MonuCloudSettings>,
) {
    let Some((camera_transform, camera_cell)) = cameras.iter().next() else {
        return;
    };

    for (mut transform, mut cell) in &mut volumes {
        cell.x = camera_cell.x;
        cell.z = camera_cell.z;
        cell.y = 0;

        transform.translation.x = camera_transform.translation.x;
        transform.translation.z = camera_transform.translation.z;
        transform.translation.y =
            settings.altitude + settings.thickness * 0.5;
    }
}

fn spawn_cloud_volume(
    mut commands: Commands,
    roots: Query<Entity, With<BigSpace>>,
    volumes: Query<Entity, With<MonuCloudVolume>>,
    weather: Res<MonuWeatherSettings>,
    settings: Res<MonuCloudSettings>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<MonuCloudMaterial>>,
) {
    if !weather.clouds || !settings.enabled {
        for entity in &volumes {
            commands.entity(entity).despawn();
        }
        return;
    }

    if !volumes.is_empty() {
        return;
    }

    let Some(root) = roots.iter().next() else {
        return;
    };

    let mesh = meshes.add(Cuboid::new(2.0, 2.0, 2.0));

    let material = materials.add(MonuCloudMaterial {
        camera_position: Vec4::ZERO,
        cloud_bounds: Vec4::new(
            0.0,
            settings.altitude,
            0.0,
            settings.thickness,
        ),
        cloud_shape: Vec4::new(
            settings.coverage,
            settings.density,
            settings.shape_scale,
            settings.detail_scale,
        ),
        cloud_optics: Vec4::new(
            settings.extinction,
            settings.scattering,
            settings.wind_speed,
            0.0,
        ),
        cloud_quality: Vec4::new(
            settings.max_steps as f32,
            settings.render_scale,
            settings.light_steps as f32,
            settings.detail_strength,
        ),
    });

    commands.entity(root).with_children(|parent| {
        parent.spawn((
            Name::new("MonuCloudVolume"),
            MonuCloudVolume,
            Mesh3d(mesh),
            MeshMaterial3d(material),
            CellCoord::default(),
            Transform {
                translation: Vec3::new(
                    0.0,
                    settings.altitude + settings.thickness * 0.5,
                    0.0,
                ),
                scale: Vec3::new(
                    50_000.0,
                    settings.thickness * 0.5,
                    50_000.0,
                ),
                ..default()
            },
        ));
    });

    info!("Monu cloud volume created");
}

fn update_cloud_material(
    settings: Res<MonuCloudSettings>,
    time: Res<Time>,
    cameras: Query<&GlobalTransform, With<WeatherCamera>>,
    volumes: Query<&MeshMaterial3d<MonuCloudMaterial>, With<MonuCloudVolume>>,
    mut materials: ResMut<Assets<MonuCloudMaterial>>,
    weather: Res<MonuWeatherSettings>,
) {
    if !weather.clouds || !settings.enabled {
        return;
    }
    let Some(camera_transform) = cameras.iter().next() else {
        return;
    };

    let camera_position = camera_transform.translation();

    for volume in &volumes {
        let Some(mut material) = materials.get_mut(&volume.0) else {
            continue;
        };

        material.camera_position = camera_position.extend(1.0);

        material.cloud_bounds = Vec4::new(
            0.0,
            settings.altitude,
            0.0,
            settings.thickness,
        );

        material.cloud_shape = Vec4::new(
            settings.coverage,
            settings.density,
            settings.shape_scale,
            settings.detail_scale,
        );

        material.cloud_optics = Vec4::new(
            settings.extinction,
            settings.scattering,
            settings.wind_speed,
            time.elapsed_secs(),
        );

        material.cloud_quality = Vec4::new(
            settings.max_steps as f32,
            settings.render_scale,
            settings.light_steps as f32,
            settings.detail_strength,
        );
    }
}
