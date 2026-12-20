//! Stage 6A: isolate material-instance assignment from shader compilation.
//!
//! Run from the workspace root. Select a scenario with MONU_STAGE6A_CASE:
//!   one_material_two_cubes
//!   two_instances_one_assigned_cube
//!   two_instances_two_cubes
//!
//! Example:
//!   MONU_STAGE6A_CASE=two_instances_two_cubes cargo run -p monu_engine --example material_instance_runtime_stage6a
//!
//! This example verifies CPU-side asset creation and ECS material assignment.
//! It deliberately does NOT claim that the GPU rendered successfully: keep the
//! window open and visually inspect the cubes, and check whether the async
//! pipeline cache reports a Naga panic.

use bevy::prelude::*;
use monu::engine::materials::{
    AssignedMaterial,
    CompiledMaterialCache,
    GraphMaterial,
    MaterialLibrary,
    UniversalMaterialPlugin,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Resource)]
enum Stage6ACase {
    OneMaterialTwoCubes,
    TwoInstancesOneAssignedCube,
    TwoInstancesTwoCubes,
}

impl Stage6ACase {
    fn from_env() -> Self {
        match std::env::var("MONU_STAGE6A_CASE").as_deref() {
            Ok("one_material_two_cubes") => Self::OneMaterialTwoCubes,
            Ok("two_instances_one_assigned_cube") => Self::TwoInstancesOneAssignedCube,
            Ok("two_instances_two_cubes") | Err(_) => Self::TwoInstancesTwoCubes,
            Ok(other) => {
                warn!(
                    "[Monu Stage 6A] Unknown MONU_STAGE6A_CASE='{}'. Using two_instances_two_cubes.",
                    other
                );
                Self::TwoInstancesTwoCubes
            }
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::OneMaterialTwoCubes => "one_material_two_cubes",
            Self::TwoInstancesOneAssignedCube => "two_instances_one_assigned_cube",
            Self::TwoInstancesTwoCubes => "two_instances_two_cubes",
        }
    }
}

#[derive(Component)]
struct Stage6ACube;

#[derive(Resource, Default)]
struct Stage6AState {
    phase: u8,
    original_graph_function: Option<String>,
}

fn main() {
    let test_case = Stage6ACase::from_env();

    App::new()
        .insert_resource(test_case)
        .init_resource::<Stage6AState>()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: format!("Monu — Material Runtime Stage 6A ({})", test_case.label()),
                resolution: (1100, 720).into(),
                ..default()
            }),
            ..default()
        }))
        .add_plugins(UniversalMaterialPlugin)
        .add_systems(Startup, setup_scene)
        .add_systems(PostUpdate, stage6a_controller)
        .run();
}

fn setup_scene(
    mut commands: Commands,
    test_case: Res<Stage6ACase>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut standard_materials: ResMut<Assets<StandardMaterial>>,
) {
    let cube_mesh = meshes.add(Cuboid::new(1.8, 1.8, 1.8));
    let placeholder = standard_materials.add(StandardMaterial {
        base_color: Color::srgb(0.72, 0.72, 0.76),
        ..default()
    });

    let left_instance = match *test_case {
        Stage6ACase::OneMaterialTwoCubes => "MI_DefaultPbr",
        Stage6ACase::TwoInstancesOneAssignedCube
            | Stage6ACase::TwoInstancesTwoCubes => "MI_Stage6A_Red",
    };

    commands.spawn((
        Name::new("Stage6A_LeftCube"),
        Mesh3d(cube_mesh.clone()),
        MeshMaterial3d(placeholder.clone()),
        AssignedMaterial {
            instance_name: left_instance.into(),
        },
        Transform::from_xyz(-1.5, 0.0, 0.0),
        Stage6ACube,
    ));

    let mut right = (
        Name::new("Stage6A_RightCube"),
        Mesh3d(cube_mesh),
        MeshMaterial3d(placeholder),
        Transform::from_xyz(1.5, 0.0, 0.0),
        Stage6ACube,
    );

    commands.spawn((
        Camera3d::default(),
        Transform::from_xyz(5.0, 3.8, 8.0).looking_at(Vec3::ZERO, Vec3::Y),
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

    match *test_case {
        Stage6ACase::OneMaterialTwoCubes => {
            commands.spawn((
                right.0,
                right.1,
                right.2,
                AssignedMaterial {
                    instance_name: "MI_DefaultPbr".into(),
                },
                right.3,
                right.4,
            ));
        }
        Stage6ACase::TwoInstancesOneAssignedCube => {
            // No AssignedMaterial on the right cube: it remains a regular
            // StandardMaterial. This isolates the effect of one graph material.
            commands.spawn(right);
        }
        Stage6ACase::TwoInstancesTwoCubes => {
            commands.spawn((
                right.0,
                right.1,
                right.2,
                AssignedMaterial {
                    instance_name: "MI_Stage6A_Blue".into(),
                },
                right.3,
                right.4,
            ));
        }
    }

    info!(
        "[Monu Stage 6A] Scenario '{}'. Window should remain open for visual inspection.",
        test_case.label()
    );
}

fn stage6a_controller(
    test_case: Res<Stage6ACase>,
    mut state: ResMut<Stage6AState>,
    mut library: ResMut<MaterialLibrary>,
    cache: Res<CompiledMaterialCache>,
    cubes: Query<(
        &Name,
        Option<&AssignedMaterial>,
        Option<&MeshMaterial3d<GraphMaterial>>,
        Option<&MeshMaterial3d<StandardMaterial>>,
    ), With<Stage6ACube>>,
) {
    match state.phase {
        // Wait until the built-in parent graph and default instance are ready.
        0 => {
            let Some(base_instance) = library.instances.get("MI_DefaultPbr").cloned() else {
                return;
            };

            if !cache.compiled.contains_key(&base_instance.parent_graph)
                || !cache.instance_handles.contains_key("MI_DefaultPbr")
            {
                return;
            }

            let mut red = base_instance.clone();
            red.name = "MI_Stage6A_Red".into();
            red.vector_overrides
                .insert("BaseTint".into(), [1.0, 0.12, 0.035]);
            red.scalar_overrides.insert("Roughness".into(), 0.2);

            let mut blue = base_instance;
            blue.name = "MI_Stage6A_Blue".into();
            blue.vector_overrides
                .insert("BaseTint".into(), [0.025, 0.18, 1.0]);
            blue.scalar_overrides.insert("Roughness".into(), 0.85);

            library.instances.insert(red.name.clone(), red);
            library.instances.insert(blue.name.clone(), blue);
            library.dirty_instances.extend([
                "MI_Stage6A_Red".into(),
                "MI_Stage6A_Blue".into(),
            ]);

            let Some(compiled) = cache.compiled.get("M_DefaultPbr") else {
                return;
            };
            state.original_graph_function = Some(compiled.wgsl_function.clone());

            info!(
                "[Monu Stage 6A] Created Red and Blue instances from M_DefaultPbr. Waiting for their material assets."
            );
            state.phase = 1;
        }

        // Wait for runtime creation of both instance material assets.
        1 => {
            if !cache.instance_handles.contains_key("MI_Stage6A_Red")
                || !cache.instance_handles.contains_key("MI_Stage6A_Blue")
            {
                return;
            }

            let expected_graph_materials = match *test_case {
                Stage6ACase::OneMaterialTwoCubes => 2,
                Stage6ACase::TwoInstancesOneAssignedCube => 1,
                Stage6ACase::TwoInstancesTwoCubes => 2,
            };

            let graph_material_count = cubes
                .iter()
                .filter(|(_, _, graph_material, _)| graph_material.is_some())
                .count();

            let assigned_names: Vec<String> = cubes
                .iter()
                .filter_map(|(_, assigned, _, _)| {
                    assigned.map(|value| value.instance_name.clone())
                })
                .collect();

            let graph_function_unchanged = cache
                .compiled
                .get("M_DefaultPbr")
                .zip(state.original_graph_function.as_ref())
                .is_some_and(|(compiled, original)| {
                    &compiled.wgsl_function == original
                });

            info!(
                "[Monu Stage 6A] CPU CHECK: scenario='{}', GraphMaterial components={}/{}, assigned instances={:?}",
                test_case.label(),
                graph_material_count,
                expected_graph_materials,
                assigned_names
            );

            if !graph_function_unchanged {
                error!(
                    "[Monu Stage 6A] FAIL: parent graph WGSL changed while only instances were created."
                );
            } else {
                info!(
                    "[Monu Stage 6A] PASS: instance creation did not change the parent graph WGSL."
                );
            }

            if graph_material_count == expected_graph_materials {
                info!(
                    "[Monu Stage 6A] PASS: ECS material assignment count matches this scenario."
                );
            } else {
                warn!(
                    "[Monu Stage 6A] Assignment count is not ready yet; waiting one more frame."
                );
                return;
            }

            info!(
                "[Monu Stage 6A] CPU-side checks complete. This is NOT proof of successful GPU rendering."
            );
            info!(
                "[Monu Stage 6A] Keep the window open 15–20 seconds. Check cube visibility and terminal for Naga panic."
            );
            state.phase = 2;
        }
        _ => {}
    }
}
