//! Stage 5: exercise Monu's actual UniversalMaterialPlugin runtime.
//!
//! Run from the workspace root:
//!   cargo run -p monu_engine --example material_pbr_runtime_stage5
//!
//! This test uses the built-in MI_DefaultPbr instance and AssignedMaterial
//! component. It exercises graph compilation, dynamic Shader asset updates,
//! texture-array preparation, material creation, and ECS material assignment.

use bevy::prelude::*;
use monu::engine::materials::{
    AssignedMaterial,
    GraphMaterial,
    MaterialLibrary,
    UniversalMaterialPlugin,
};
#[derive(Component)]
struct RuntimeAssignmentReported;

fn main() {
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Monu — Material Runtime Stage 5".into(),
                resolution: (1100, 720).into(),
                ..default()
            }),
            ..default()
        }))
        // DefaultPlugins must be installed first: UniversalMaterialPlugin
        // registers and updates Bevy's Assets<Shader>.
        .add_plugins(UniversalMaterialPlugin)
        .add_systems(Startup, setup_scene)
        .add_systems(
            Update,
            (report_runtime_assignment, test_material_controls).chain(),
        )
        .run();
}

fn setup_scene(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut standard_materials: ResMut<Assets<StandardMaterial>>,
) {
    info!(
        "[Monu Stage 5] Spawning cube assigned to built-in instance MI_DefaultPbr"
    );

    commands.spawn((
        Mesh3d(meshes.add(Cuboid::new(2.0, 2.0, 2.0))),
        MeshMaterial3d(standard_materials.add(StandardMaterial {
            base_color: Color::srgb(0.2, 0.8, 0.25),
            perceptual_roughness: 0.8,
            ..default()
        })),
        AssignedMaterial {
            instance_name: "MI_DefaultPbr".to_string(),
        },
        Transform::default(),
    ));

    commands.spawn((
        Camera3d::default(),
        Transform::from_xyz(4.5, 3.5, 7.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));

    commands.spawn((
        DirectionalLight {
            illuminance: 2_000.0,
            shadow_maps_enabled: true,
            ..default()
        },
        // Дополнительный источник света для проверки бликов и Roughness.
        Transform::from_rotation(Quat::from_euler(
            EulerRot::XYZ,
            -0.7,
            -0.8,
            0.0,
        )),
    ));

    commands.spawn((
        PointLight {
            intensity: 150_000.0,
            range: 20.0,
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_xyz(2.0, 3.0, 3.0),
    ));


}

fn report_runtime_assignment(
    mut commands: Commands,
    query: Query<(
        Entity,
        Option<&MeshMaterial3d<GraphMaterial>>,
        Option<&RuntimeAssignmentReported>,
    )>,
) {
    for (entity, graph_material, reported) in &query {
        if graph_material.is_some() && reported.is_none() {
            info!(
                "[Monu Stage 5] SUCCESS: AssignedMaterial was replaced with Monu GraphMaterial on entity {:?}",
                entity
            );
            commands
                .entity(entity)
                .insert(RuntimeAssignmentReported);
        }
    }
}


fn test_material_controls(
    keys: Res<ButtonInput<KeyCode>>,
    mut library: ResMut<MaterialLibrary>,
) {
    let color = if keys.just_pressed(KeyCode::Digit1) {
        Some([0.1, 0.8, 0.2])
    } else if keys.just_pressed(KeyCode::Digit2) {
        Some([0.8, 0.1, 0.1])
    } else if keys.just_pressed(KeyCode::Digit3) {
        Some([0.1, 0.2, 0.9])
    } else {
        None
    };

    let roughness = if keys.just_pressed(KeyCode::Digit4) {
        Some(0.05)
    } else if keys.just_pressed(KeyCode::Digit5) {
        Some(0.3)
    } else if keys.just_pressed(KeyCode::Digit6) {
        Some(0.9)
    } else {
        None
    };

    if color.is_none() && roughness.is_none() {
        return;
    }

    if let Some(instance) = library.instances.get_mut("MI_DefaultPbr") {
        if let Some(color) = color {
            instance.vector_overrides.insert(
                "BaseTint".into(),
                color,
            );
        }

        if let Some(value) = roughness {
            instance.scalar_overrides.insert(
                "Roughness".into(),
                value,
            );
        }

        library.dirty_instances.push("MI_DefaultPbr".into());
    }
}



