
use bevy::prelude::*;
use monu::engine::materials::{
    AssignedMaterial,
    CompiledMaterialCache,
    GraphMaterial,
    MaterialInstanceAsset,
    MaterialLibrary,
    UniversalMaterialPlugin,
};
use monu::engine::materials::storage::{
    load_instances_into_library,
    save_material_instance,
};
use std::path::PathBuf;

const INSTANCE_NAMES: [&str; 4] = [
    "MI_Stage6G_Red",
    "MI_Stage6G_Blue",
    "MI_Stage6G_Green",
    "MI_Stage6G_Yellow",
];

const TINTS: [[f32; 3]; 4] = [
    [1.0, 0.08, 0.035],
    [0.025, 0.18, 1.0],
    [0.05, 1.0, 0.12],
    [1.0, 0.75, 0.025],
];

const ROUGHNESS: [f32; 4] = [0.05, 0.3, 0.6, 0.9];

#[derive(Component)]
struct Stage6GCube {
    index: usize,
}

#[derive(Resource, Default)]
struct Stage6GState {
    phase: u8,
    directory: Option<PathBuf>,
}

fn main() {
    App::new()
        .init_resource::<Stage6GState>()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Monu — Material Runtime Stage 6G".into(),
                resolution: (1200, 760).into(),
                ..default()
            }),
            ..default()
        }))
        .add_plugins(UniversalMaterialPlugin)
        .add_systems(Startup, setup_scene)
        .add_systems(PostUpdate, stage6g_controller)
        .run();
}

fn setup_scene(
    mut commands: Commands,
) {
    commands.spawn((
        Camera3d::default(),
        Transform::from_xyz(7.0, 5.0, 11.0)
        .looking_at(Vec3::ZERO, Vec3::Y),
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

fn stage6g_controller(
    mut commands: Commands,
    mut state: ResMut<Stage6GState>,
    mut library: ResMut<MaterialLibrary>,
    cache: Res<CompiledMaterialCache>,
    materials: Res<Assets<GraphMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut standard_materials: ResMut<Assets<StandardMaterial>>,
    cubes: Query<(
        Entity,
        &Stage6GCube,
        &AssignedMaterial,
        &MeshMaterial3d<GraphMaterial>,
    )>,
) {
    // Создаём четыре файла на основе одного родительского графа.
    if state.phase == 0 {
        let Some(base) = library.instances.get("MI_DefaultPbr").cloned()
            else {
                return;
            };

        if !cache.compiled.contains_key(&base.parent_graph) {
            return;
        }

        let directory = PathBuf::from("target/monu_stage6g");

        if let Err(error) = std::fs::remove_dir_all(&directory) {
            if error.kind() != std::io::ErrorKind::NotFound {
                error!(
                    "[Stage 6G] Cannot clean test directory: {}",
                    error
                );
                state.phase = 255;
                return;
            }
        }

        for index in 0..INSTANCE_NAMES.len() {
            let mut instance: MaterialInstanceAsset = base.clone();

            instance.name = INSTANCE_NAMES[index].into();
            instance.vector_overrides.insert(
                "BaseTint".into(),
                TINTS[index],
            );
            instance.scalar_overrides.insert(
                "Roughness".into(),
                ROUGHNESS[index],
            );

            let path = directory.join(
                format!("{}.mmi", INSTANCE_NAMES[index])
            );

            if let Err(error) = save_material_instance(&path, &instance) {
                error!(
                    "[Stage 6G] Save failed for {}: {:#}",
                    INSTANCE_NAMES[index],
                    error
                );
                state.phase = 255;
                return;
            }
        }

        info!("[Stage 6G] Four Material Instance files saved.");

        // Загружаем все четыре файла одной операцией.
        match load_instances_into_library(&directory, &mut library) {
            Ok(count) => {
                if count != INSTANCE_NAMES.len() {
                    error!(
                        "[Stage 6G] FAIL: expected 4 instances, loaded {}",
                        count
                    );
                    state.phase = 255;
                    return;
                }

                info!(
                    "[Stage 6G] PASS: four instances loaded into library."
                );
            }
            Err(error) => {
                error!(
                    "[Stage 6G] LOAD failed: {:#}",
                    error
                );
                state.phase = 255;
                return;
            }
        }

        // Проверяем уникальные имена и общий родительский граф.
        for name in INSTANCE_NAMES {
            let Some(instance) = library.instances.get(name) else {
                error!(
                    "[Stage 6G] FAIL: missing instance {}",
                    name
                );
                state.phase = 255;
                return;
            };

            if instance.parent_graph != base.parent_graph {
                error!(
                    "[Stage 6G] FAIL: wrong parent graph for {}",
                    name
                );
                state.phase = 255;
                return;
            }

            library.dirty_instances.push(name.into());
        }

        let placeholder = standard_materials.add(StandardMaterial {
            base_color: Color::srgb(0.7, 0.7, 0.7),
            ..default()
        });

        for index in 0..INSTANCE_NAMES.len() {
            let x = (index as f32 - 1.5) * 2.5;

            commands.spawn((
                Name::new(INSTANCE_NAMES[index]),
                Mesh3d(meshes.add(Cuboid::new(1.8, 1.8, 1.8))),
                MeshMaterial3d(placeholder.clone()),
                AssignedMaterial {
                    instance_name: INSTANCE_NAMES[index].into(),
                },
                Transform::from_xyz(x, 0.0, 0.0),
                Stage6GCube { index },
            ));
        }

        state.directory = Some(directory);
        state.phase = 1;

        info!("[Stage 6G] Four cubes spawned.");
        info!("[Stage 6G] Waiting for runtime materials...");
        return;
    }

    if state.phase != 1 {
        return;
    }

    if cubes.iter().count() != INSTANCE_NAMES.len() {
        return;
    }

    let Some(compiled) = cache.compiled.get("M_DefaultPbr") else {
        return;
    };

    let Some(&tint_slot) = compiled.vector_slots.get("BaseTint") else {
        error!("[Stage 6G] BaseTint slot not found.");
        state.phase = 255;
        return;
    };

    let Some(&rough_slot) = compiled.scalar_slots.get("Roughness") else {
        error!("[Stage 6G] Roughness slot not found.");
        state.phase = 255;
        return;
    };

    let mut seen = [false; 4];
    let mut handles = Vec::new();
    let mut entity_ids = Vec::new();

    for (entity, cube, assigned, material_component) in &cubes {
        let index = cube.index;

        if index >= INSTANCE_NAMES.len() || seen[index] {
            error!("[Stage 6G] FAIL: invalid or duplicate cube index.");
            state.phase = 255;
            return;
        }

        seen[index] = true;

        if assigned.instance_name != INSTANCE_NAMES[index] {
            error!(
                "[Stage 6G] FAIL: wrong assignment on cube {}",
                index
            );
            state.phase = 255;
            return;
        }

        let Some(expected_handle) =
            cache.instance_handles.get(INSTANCE_NAMES[index])
            else {
                return;
            };

        if material_component.0 != *expected_handle {
            error!(
                "[Stage 6G] FAIL: wrong material handle for {}",
                INSTANCE_NAMES[index]
            );
            state.phase = 255;
            return;
        }

        let Some(material) = materials.get(&material_component.0) else {
            return;
        };

        let actual_tint = material.uniforms.vectors[tint_slot];
        let actual_roughness =
            material.uniforms.scalars[rough_slot / 4][rough_slot % 4];

        let tint_ok =
            (actual_tint.x - TINTS[index][0]).abs() < 0.001
            && (actual_tint.y - TINTS[index][1]).abs() < 0.001
            && (actual_tint.z - TINTS[index][2]).abs() < 0.001;

        let roughness_ok =
            (actual_roughness - ROUGHNESS[index]).abs() < 0.001;

        if !tint_ok || !roughness_ok {
            error!(
                "[Stage 6G] FAIL: wrong uniforms for {}. Tint: {}, Roughness: {}",
                INSTANCE_NAMES[index],
                tint_ok,
                roughness_ok
            );
            state.phase = 255;
            return;
        }

        handles.push(material_component.0.id());
        entity_ids.push(entity);
    }

    if seen.iter().any(|value| !value) {
        return;
    }

    // Каждый Instance должен иметь отдельный GPU material handle.
    handles.sort();
    handles.dedup();

    if handles.len() != INSTANCE_NAMES.len() {
        error!(
            "[Stage 6G] FAIL: instances share material handles."
        );
        state.phase = 255;
        return;
    }

    entity_ids.sort();
    entity_ids.dedup();

    if entity_ids.len() != INSTANCE_NAMES.len() {
        error!("[Stage 6G] FAIL: duplicate Entity IDs.");
        state.phase = 255;
        return;
    }

    info!(
        "[Stage 6G] PASS: four instances loaded from separate files."
    );
    info!(
        "[Stage 6G] PASS: all instances use the same parent graph."
    );
    info!(
        "[Stage 6G] PASS: names, assignments and parameters are correct."
    );
    info!(
        "[Stage 6G] PASS: all four material handles are independent."
    );

    state.phase = 2;
}
