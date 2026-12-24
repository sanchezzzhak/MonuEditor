pub mod material;
pub mod noise3d;

pub use noise3d::CloudNoise3D;

use super::{EnvironmentCamera, MonuEnvironmentRuntime, MonuEnvironmentSettings};
use crate::engine::app::WorldGridRoot;
use crate::engine::settings::LevelSettings;
use bevy::math::DVec3;
use bevy::prelude::*;
use big_space::prelude::CellCoord;
use material::{CloudUniforms, MonuCloudMaterial};

#[derive(Component)]
struct MonuCloudVolume;

pub struct MonuCloudsPlugin;

impl Plugin for MonuCloudsPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(MaterialPlugin::<MonuCloudMaterial>::default())
            .add_systems(Startup, init_cloud_noise)
            .add_systems(
                Update,
                (
                    sync_cloud_volume_spawn,
                    follow_environment_camera,
                    update_cloud_uniforms,
                )
                .chain(),
            );
    }
}

fn init_cloud_noise(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let noise = CloudNoise3D::generate(&mut images);
    commands.insert_resource(noise);
}

fn sync_cloud_volume_spawn(
    mut commands: Commands,
    roots: Query<Entity, With<WorldGridRoot>>,
    volumes: Query<Entity, With<MonuCloudVolume>>,
    settings: Res<MonuEnvironmentSettings>,
    noise: Option<Res<CloudNoise3D>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<MonuCloudMaterial>>,
) {
    if !settings.features.clouds.enabled {
        for entity in &volumes {
            commands.entity(entity).despawn();
        }
        return;
    }

    if !volumes.is_empty() {
        return;
    }

    let (Some(root), Some(noise)) = (roots.iter().next(), noise) else {
        return;
    };

    let mesh = meshes.add(Cuboid::new(2.0, 2.0, 2.0));
    let material = materials.add(MonuCloudMaterial {
        uniforms: CloudUniforms::default(),
        noise_3d: noise.texture.clone(),
    });

    commands.entity(root).with_children(|parent| {
        parent.spawn((
            Name::new("MonuCloudVolume"),
            MonuCloudVolume,
            Mesh3d(mesh),
            MeshMaterial3d(material),
            CellCoord::default(),
            Transform {
                translation: Vec3::new(0.0, 4000.0, 0.0),
                scale: Vec3::new(160_000.0, 18_000.0, 160_000.0),
                ..default()
            },
        ));
    });
}

fn follow_environment_camera(
    cameras: Query<(&Transform, &CellCoord), (With<EnvironmentCamera>, Without<MonuCloudVolume>)>,
    mut volumes: Query<(&mut Transform, &mut CellCoord), (With<MonuCloudVolume>, Without<EnvironmentCamera>)>,
) {
    let Some((cam_tf, cam_cell)) = cameras.iter().next() else {
        return;
    };

    for (mut tf, mut cell) in &mut volumes {
        *cell = *cam_cell;
        tf.translation = Vec3::new(cam_tf.translation.x, 4000.0, cam_tf.translation.z);
    }
}

fn update_cloud_uniforms(
    time: Res<Time>,
    level: Res<LevelSettings>,
    settings: Res<MonuEnvironmentSettings>,
    runtime: Res<MonuEnvironmentRuntime>,
    cameras: Query<(&GlobalTransform, Option<&CellCoord>), With<EnvironmentCamera>>,
    volumes: Query<&MeshMaterial3d<MonuCloudMaterial>, With<MonuCloudVolume>>,
    mut materials: ResMut<Assets<MonuCloudMaterial>>,
) {
    if !settings.features.clouds.enabled {
        return;
    }

    let Some((cam_gtf, cam_cell_opt)) = cameras.iter().next() else {
        return;
    };

    let edge = level.space.cell_edge_length as f64;
    let cam_cell = cam_cell_opt.copied().unwrap_or_default();
    let cell_origin = DVec3::new(
        cam_cell.x as f64 * edge,
        cam_cell.y as f64 * edge,
        cam_cell.z as f64 * edge,
    );
    let cam_local = cam_gtf.translation();
    let cam_world_y = (cell_origin.y + cam_local.y as f64) as f32;

    // Переводим нижнюю границу облаков и позицию молнии в локальную СК текущей ячейки камеры
    let local_altitude = (settings.clouds.altitude as f64 - cell_origin.y) as f32;
    let lightning_local = (runtime.lightning_world_pos - cell_origin).as_vec3();

    // Выбираем активное светило (Солнце днём, Луна ночью)
    let (light_dir, light_col, light_gain) = if runtime.current_sun_illuminance > 80.0 {
        (
            runtime.sun_direction,
            Vec3::new(runtime.sun_color.red, runtime.sun_color.green, runtime.sun_color.blue),
            (runtime.current_sun_illuminance / 22_000.0).clamp(0.15, 2.2),
        )
    } else {
        (
            runtime.moon_direction,
            Vec3::new(runtime.moon_color.red, runtime.moon_color.green, runtime.moon_color.blue),
            (runtime.current_moon_illuminance / 200.0).clamp(0.1, 1.2),
        )
    };

    // Ползунок качества (0.0..1.0) плавно масштабирует число шагов реймаршинга
    let q = settings.features.clouds.quality.clamp(0.0, 1.0);
    let max_steps = (14.0 + q * 34.0).round();
    let light_steps = (1.0 + q * 3.0).round();

    // Оборачиваем wind_offset по периоду тайла шума, чтобы не терять точность f32
    let period = 1.0 / settings.clouds.shape_scale.max(1e-5) as f64;
    let wrapped_wind = Vec3::new(
        (runtime.wind_offset_meters.x.rem_euclid(period)) as f32,
        0.0,
        (runtime.wind_offset_meters.z.rem_euclid(period)) as f32,
    );



    for vol in &volumes {
        let Some(mut mat) = materials.get_mut(&vol.0) else {
            continue;
        };

        let combined_haze = (settings.clouds.aerial_haze
                             + if settings.features.fog.enabled {
                                 (settings.fog_density * 400.0).clamp(0.0, 0.85)
                             } else {
                                 0.0
                             })
            .clamp(0.0, 1.0);

        mat.uniforms = CloudUniforms {
            camera_pos: cam_local.extend(cam_world_y),
            layer_params: Vec4::new(
                local_altitude,
                settings.clouds.thickness,
                settings.clouds.coverage,
                settings.clouds.density,
            ),
            shape_params: Vec4::new(
                settings.clouds.shape_scale,
                settings.clouds.detail_scale,
                settings.clouds.detail_strength,
                settings.clouds.curl_speed,
            ),
            wind_and_time: wrapped_wind.extend(time.elapsed_secs()),
            optics_params: Vec4::new(
                settings.clouds.extinction,
                settings.clouds.scattering,
                settings.clouds.silver_lining,
                settings.clouds.multi_scatter,
            ),
            sun_dir_cirrus: light_dir.extend(settings.clouds.cirrus_coverage),
            sun_color_intensity: light_col.extend(light_gain),
            sky_zenith_stars: Vec3::from_array(settings.sky_zenith_tint)
            .extend(if runtime.is_night { settings.starfield_intensity } else { 0.0 }),
            lightning_data: lightning_local.extend(runtime.lightning_flash),
            quality_params: Vec4::new(max_steps, light_steps, q, combined_haze),
            algo_params: Vec4::new(
                settings.clouds.cloud_type,
                (settings.clouds.seed as f32 * 0.1731).fract(),
                settings.clouds.region_scale,
                settings.clouds.edge_softness,
            ),
            horizon_and_gaps: Vec4::new(
                settings.clouds.max_distance,
                settings.clouds.sky_fog_influence,
                settings.clouds.gap_streaks,
                settings.clouds.gap_contrast,
            ),
            profile_and_grain: Vec4::new(
                match settings.clouds.height_profile {
                    super::CloudHeightProfile::AutoMixed => 0.0,
                    super::CloudHeightProfile::Cumulus => 1.0,
                    super::CloudHeightProfile::Cumulonimbus => 2.0,
                    super::CloudHeightProfile::Stratus => 3.0,
                },
                settings.clouds.grain_scale,
                settings.clouds.grain_opacity,
                0.0,
            ),
        };
    }
}

