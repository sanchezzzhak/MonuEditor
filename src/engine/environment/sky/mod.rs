pub mod material;

use super::{EnvironmentCamera, MonuEnvironmentRuntime, MonuEnvironmentSettings, SkyRenderMode};
use crate::engine::app::WorldGridRoot;
use bevy::prelude::*;
use big_space::prelude::CellCoord;
use material::{MonuSkyMaterial, SkyUniforms};

#[derive(Component)]
struct MonuSkyDome;

pub struct MonuSkyPlugin;

impl Plugin for MonuSkyPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(MaterialPlugin::<MonuSkyMaterial>::default())
            .add_systems(
                Update,
                (
                    sync_sky_dome_spawn,
                    follow_camera_sky_dome,
                    update_sky_uniforms,
                )
                .chain(),
            );
    }
}

fn sync_sky_dome_spawn(
    mut commands: Commands,
    roots: Query<Entity, With<WorldGridRoot>>,
    domes: Query<Entity, With<MonuSkyDome>>,
    settings: Res<MonuEnvironmentSettings>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<MonuSkyMaterial>>,
) {
    let should_render = settings.features.sky.enabled
        && matches!(
            settings.sky_mode,
            SkyRenderMode::CustomArtistic | SkyRenderMode::Hybrid
        );

    if !should_render {
        for ent in &domes {
            commands.entity(ent).despawn();
        }
        return;
    }

    if !domes.is_empty() {
        return;
    }

    let Some(root) = roots.iter().next() else {
        return;
    };

    // Купол большого радиуса вокруг камеры (не обрезается far plane, т.к. рисуется с GreaterEqual)
    let mesh = meshes.add(Sphere::new(1.0).mesh().uv(32, 18));
    let mat = materials.add(MonuSkyMaterial {
        uniforms: SkyUniforms::default(),
    });

    commands.entity(root).with_children(|parent| {
        parent.spawn((
            Name::new("MonuSkyDome"),
            MonuSkyDome,
            Mesh3d(mesh),
            MeshMaterial3d(mat),
            CellCoord::default(),
            Transform {
                translation: Vec3::ZERO,
                scale: Vec3::splat(90_000.0),
                ..default()
            },
        ));
    });
}

fn follow_camera_sky_dome(
    cameras: Query<(&Transform, &CellCoord), (With<EnvironmentCamera>, Without<MonuSkyDome>)>,
    mut domes: Query<(&mut Transform, &mut CellCoord), (With<MonuSkyDome>, Without<EnvironmentCamera>)>,
) {
    let Some((cam_tf, cam_cell)) = cameras.iter().next() else {
        return;
    };

    for (mut tf, mut cell) in &mut domes {
        *cell = *cam_cell;
        tf.translation = cam_tf.translation;
    }
}

fn update_sky_uniforms(
    time: Res<Time>,
    settings: Res<MonuEnvironmentSettings>,
    runtime: Res<MonuEnvironmentRuntime>,
    domes: Query<&MeshMaterial3d<MonuSkyMaterial>, With<MonuSkyDome>>,
    mut materials: ResMut<Assets<MonuSkyMaterial>>,
) {
    let overcast = if settings.features.clouds.enabled {
        ((settings.clouds.coverage - 0.35) / 0.65).clamp(0.0, 1.0)
    } else {
        0.0
    };

    let sun_power = (runtime.current_sun_illuminance / 25_000.0).clamp(0.0, 2.5);

    for dome in &domes {
        let Some(mut mat) = materials.get_mut(&dome.0) else {
            continue;
        };

        mat.uniforms = SkyUniforms {
            sun_dir_time: runtime.sun_direction.extend(settings.time_of_day),
            moon_dir_phase: runtime.moon_direction.extend(settings.moon_phase),
            sun_color_power: Vec3::new(
                runtime.sun_color.red,
                runtime.sun_color.green,
                runtime.sun_color.blue,
            )
            .extend(sun_power),
            zenith_and_stars: Vec3::from_array(settings.sky_zenith_tint)
            .extend(settings.starfield_intensity),
            horizon_and_overcast: Vec3::from_array(settings.sky_horizon_tint).extend(overcast),
            quality_and_anim: Vec4::new(
                settings.features.sky.quality,
                time.elapsed_secs(),
                0.0,
                0.0,
            ),
        };
    }
}
