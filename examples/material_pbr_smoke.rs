//! Manual integration smoke test for Monu's dynamic Material Graph shader.
//!
//! Run from the workspace root:
//!   cargo run -p monu_engine --example material_pbr_smoke
//!
//! This example deliberately uses DefaultPlugins (including the real Bevy PBR
//! renderer) rather than Naga test doubles. It assigns two different built-in
//! Material Instances so the shared shader's graph-index dispatch is exercised.

use bevy::prelude::*;
use monu::engine::materials::{
    AssignedMaterial,
    GraphMaterial,
    UniversalMaterialPlugin,
};

#[derive(Component)]
struct MaterialSmokeTarget;

#[derive(Resource, Default)]
struct MaterialSmokeStatus {
    assignment_reported: bool,
}

fn main() {
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Monu — Bevy PBR Material Smoke Test".into(),
                resolution: (1280, 720).into(),
                ..default()
            }),
            ..default()
        }))
        // Must be added after DefaultPlugins: the plugin registers its dynamic
        // shader in Assets<Shader>, which is initialized by Bevy's asset stack.
        .add_plugins(UniversalMaterialPlugin)
        .init_resource::<MaterialSmokeStatus>()
        .add_systems(Startup, setup_scene)
        .add_systems(PostUpdate, report_material_assignment)
        .run();
}

fn setup_scene(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut standard_materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.spawn((
        Camera3d::default(),
        Transform::from_xyz(5.0, 4.0, 8.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));

    commands.spawn((
        DirectionalLight {
            illuminance: 12_000.0,
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_rotation(Quat::from_euler(
            EulerRot::XYZ,
            -0.7,
            -0.8,
            0.0,
        )),
    ));

    let cube_mesh = meshes.add(Cuboid::new(2.0, 2.0, 2.0));
    let temporary_material = standard_materials.add(StandardMaterial {
        base_color: Color::srgb(0.8, 0.8, 0.8),
        ..default()
    });

    // Default PBR graph. The temporary StandardMaterial is replaced by the
    // runtime once MI_DefaultPbr has been compiled and instantiated.
    commands.spawn((
        Mesh3d(cube_mesh.clone()),
        MeshMaterial3d(temporary_material.clone()),
        Transform::from_xyz(-1.5, 0.0, 0.0),
        AssignedMaterial {
            instance_name: "MI_DefaultPbr".into(),
        },
        MaterialSmokeTarget,
    ));

    // Open-world graph. This exercises a second compiled function selected by
    // InstanceUniforms.graph_index in the same shared fragment shader.
    commands.spawn((
        Mesh3d(cube_mesh),
        MeshMaterial3d(temporary_material),
        Transform::from_xyz(1.5, 0.0, 0.0),
        AssignedMaterial {
            instance_name: "MI_OpenWorldLandscape".into(),
        },
        MaterialSmokeTarget,
    ));
}

fn report_material_assignment(
    targets: Query<Option<&MeshMaterial3d<GraphMaterial>>, With<MaterialSmokeTarget>>,
    mut status: ResMut<MaterialSmokeStatus>,
) {
    if status.assignment_reported {
        return;
    }

    let assigned = targets
        .iter()
        .filter(|material| material.is_some())
        .count();

    if assigned == 2 {
        status.assignment_reported = true;
        info!(concat!(
            "[Monu Material Smoke] Both Material Instances were assigned as GraphMaterial. ",
            "The real Bevy PBR render pipeline should now compile/use the dynamic fragment shader. ",
            "Check the following render logs for shader/pipeline validation errors."
        ));
    }
}
