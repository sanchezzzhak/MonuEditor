//! Stage 6: verify independent Material Instances and live parameter updates.
//!
//! Run from the workspace root:
//!   cargo run -p monu_engine --example material_instance_runtime_stage6
//!
//! Two instances share M_DefaultPbr but keep independent BaseTint/Roughness
//! values. The test changes both instances at runtime and verifies that the
//! GPU material assets receive the new values without recompiling the graph.

use bevy::prelude::*;
use monu_engine::materials::{
    AssignedMaterial,
    CompiledMaterialCache,
    GraphMaterial,
    MaterialLibrary,
    UniversalMaterialPlugin,
};

#[derive(Component)]
struct Stage6Cube;

#[derive(Default)]
struct Stage6State {
    phase: u8,
    original_graph_function: Option<String>,
}

fn main() {
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Monu — Material Instance Stage 6".into(),
                resolution: (1100, 720).into(),
                ..default()
            }),
            ..default()
        }))
        .add_plugins(UniversalMaterialPlugin)
        .add_systems(Startup, setup_scene)
        // PostUpdate runs after the material runtime's Update systems.
        .add_systems(PostUpdate, stage6_controller)
        .run();
}

fn setup_scene(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut standard_materials: ResMut<Assets<StandardMaterial>>,
) {
    let cube_mesh = meshes.add(Cuboid::new(1.8, 1.8, 1.8));
    let placeholder = standard_materials.add(StandardMaterial::default());

    commands.spawn((
        Mesh3d(cube_mesh.clone()),
        MeshMaterial3d(placeholder.clone()),
        AssignedMaterial {
            instance_name: "MI_Stage6_Red".into(),
        },
        Transform::from_xyz(-1.5, 0.0, 0.0),
        Stage6Cube,
    ));

    commands.spawn((
        Mesh3d(cube_mesh),
        MeshMaterial3d(placeholder),
        AssignedMaterial {
            instance_name: "MI_Stage6_Blue".into(),
        },
        Transform::from_xyz(1.5, 0.0, 0.0),
        Stage6Cube,
    ));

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
}

fn stage6_controller(
    mut commands: Commands,
    mut state: Local<Stage6State>,
    mut library: ResMut<MaterialLibrary>,
    cache: Res<CompiledMaterialCache>,
    mut materials: ResMut<Assets<GraphMaterial>>,
    cubes: Query<(Entity, &AssignedMaterial, Option<&MeshMaterial3d<GraphMaterial>>), With<Stage6Cube>>,
) {
    match state.phase {
        // Wait until the built-in graph and its default instance are ready.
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
            red.name = "MI_Stage6_Red".into();
            red.vector_overrides.insert("BaseTint".into(), [1.0, 0.12, 0.035]);
            red.scalar_overrides.insert("Roughness".into(), 0.2);

            let mut blue = base_instance;
            blue.name = "MI_Stage6_Blue".into();
            blue.vector_overrides.insert("BaseTint".into(), [0.025, 0.18, 1.0]);
            blue.scalar_overrides.insert("Roughness".into(), 0.85);

            library.instances.insert(red.name.clone(), red);
            library.instances.insert(blue.name.clone(), blue);
            library.dirty_instances.extend([
                "MI_Stage6_Red".into(),
                "MI_Stage6_Blue".into(),
            ]);

            info!("[Monu Stage 6] Created two Material Instances sharing M_DefaultPbr");
            state.phase = 1;
        }

        // Wait until both instances have been built and assigned to their cubes.
        1 => {
            let ready = ["MI_Stage6_Red", "MI_Stage6_Blue"].iter().all(|name| {
                cache.instance_handles.contains_key(*name)
            });

            let assigned = cubes.iter().filter(|(_, assigned, material)| {
                material.is_some()
                    && (assigned.instance_name == "MI_Stage6_Red"
                        || assigned.instance_name == "MI_Stage6_Blue")
            }).count();

            if !ready || assigned < 2 {
                return;
            }

            let Some(compiled) = cache.compiled.get("M_DefaultPbr") else {
                return;
            };
            state.original_graph_function = Some(compiled.wgsl_function.clone());

            // Change both instances after their initial material assets exist.
            if let Some(instance) = library.instances.get_mut("MI_Stage6_Red") {
                instance.vector_overrides.insert("BaseTint".into(), [1.0, 0.48, 0.025]);
                instance.scalar_overrides.insert("Roughness".into(), 0.35);
            }
            if let Some(instance) = library.instances.get_mut("MI_Stage6_Blue") {
                instance.vector_overrides.insert("BaseTint".into(), [0.025, 0.78, 0.92]);
                instance.scalar_overrides.insert("Roughness".into(), 0.95);
            }

            library.dirty_instances.extend([
                "MI_Stage6_Red".into(),
                "MI_Stage6_Blue".into(),
            ]);

            info!("[Monu Stage 6] Changed BaseTint and Roughness at runtime; waiting for asset updates");
            state.phase = 2;
        }

        // Verify that only per-instance GPU data changed, not the parent graph.
        2 => {
            let Some(compiled) = cache.compiled.get("M_DefaultPbr") else {
                return;
            };
            let Some(original_function) = state.original_graph_function.as_ref() else {
                return;
            };

            if &compiled.wgsl_function != original_function {
                error!("[Monu Stage 6] FAIL: parent graph WGSL changed during instance-only edits");
                state.phase = 3;
                return;
            }

            let Some(&color_slot) = compiled.vector_slots.get("BaseTint") else {
                error!("[Monu Stage 6] FAIL: BaseTint parameter slot was not found");
                state.phase = 3;
                return;
            };
            let Some(&roughness_slot) = compiled.scalar_slots.get("Roughness") else {
                error!("[Monu Stage 6] FAIL: Roughness parameter slot was not found");
                state.phase = 3;
                return;
            };

            let Some(red_handle) = cache.instance_handles.get("MI_Stage6_Red") else {
                return;
            };
            let Some(blue_handle) = cache.instance_handles.get("MI_Stage6_Blue") else {
                return;
            };

            let (Some(red_material), Some(blue_material)) =
                (materials.get(red_handle), materials.get(blue_handle))
            else {
                return;
            };

            let red_color = red_material.extension.uniforms.vectors[color_slot].truncate();
            let blue_color = blue_material.extension.uniforms.vectors[color_slot].truncate();
            let red_roughness =
                red_material.extension.uniforms.scalars[roughness_slot / 4][roughness_slot % 4];
            let blue_roughness =
                blue_material.extension.uniforms.scalars[roughness_slot / 4][roughness_slot % 4];

            let colors_are_independent = red_color.distance(Vec3::new(1.0, 0.48, 0.025)) < 0.01
                && blue_color.distance(Vec3::new(0.025, 0.78, 0.92)) < 0.01
                && red_color.distance(blue_color) > 0.5;

            let roughness_is_independent =
                (red_roughness - 0.35).abs() < 0.001
                    && (blue_roughness - 0.95).abs() < 0.001;

            let handles_are_independent = red_handle.id() != blue_handle.id();

            if colors_are_independent && roughness_is_independent && handles_are_independent {
                info!("[Monu Stage 6] SUCCESS: both instances updated independently");
                info!("[Monu Stage 6] SUCCESS: BaseTint and Roughness changed without graph recompilation");
                info!("[Monu Stage 6] Red BaseTint={:?}, Roughness={:.2}", red_color, red_roughness);
                info!("[Monu Stage 6] Blue BaseTint={:?}, Roughness={:.2}", blue_color, blue_roughness);
            } else {
                error!(
                    "[Monu Stage 6] FAIL: independent update check failed. Red={:?}/{:.3}, Blue={:?}/{:.3}, separate_handles={}",
                    red_color,
                    red_roughness,
                    blue_color,
                    blue_roughness,
                    handles_are_independent
                );
            }

            state.phase = 3;
        }

        _ => {}
    }

    // Keep Commands in the signature intentionally: it makes this controller
    // easy to extend with a completion marker without changing its schedule.
    let _ = &mut commands;
}
