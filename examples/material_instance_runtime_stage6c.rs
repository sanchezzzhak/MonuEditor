
use bevy::prelude::*;
use monu::engine::materials::{
    AssignedMaterial,
    CompiledMaterialCache,
    GraphMaterial,
    MaterialLibrary,
    UniversalMaterialPlugin,
};

#[derive(Component)]
struct Stage6CRedCube;

#[derive(Component)]
struct Stage6CBlueCube;

#[derive(Resource)]
struct Stage6CState {
    phase: u8,

    red_entity: Option<Entity>,
    blue_entity: Option<Entity>,

    red_handle: Option<Handle<GraphMaterial>>,
    blue_handle: Option<Handle<GraphMaterial>>,

    red_tint: [f32; 3],
    blue_tint: [f32; 3],

    red_roughness: f32,
    blue_roughness: f32,

    pending_check: bool,
    pending_frames: u8,
}

impl Default for Stage6CState {
    fn default() -> Self {
        Self {
            phase: 0,

            red_entity: None,
            blue_entity: None,

            red_handle: None,
            blue_handle: None,

            red_tint: [1.0, 0.08, 0.035],
            blue_tint: [0.025, 0.18, 1.0],

            red_roughness: 0.2,
            blue_roughness: 0.85,

            pending_check: false,
            pending_frames: 0,
        }
    }
}

fn main() {
    App::new()
        .init_resource::<Stage6CState>()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Monu — Material Runtime Stage 6C".into(),
                resolution: (1200, 760).into(),
                ..default()
            }),
            ..default()
        }))
        .add_plugins(UniversalMaterialPlugin)
        .add_systems(Startup, setup_scene)
        .add_systems(PostUpdate, stage6c_controller)
        .run();
}

fn setup_scene(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut standard_materials: ResMut<Assets<StandardMaterial>>,
) {
    let placeholder = standard_materials.add(StandardMaterial {
        base_color: Color::srgb(0.7, 0.7, 0.7),
        ..default()
    });

    // Красный объект.
    commands.spawn((
        Name::new("Stage6C_RedCube"),
        Mesh3d(meshes.add(Cuboid::new(2.0, 2.0, 2.0))),
        MeshMaterial3d(placeholder.clone()),
        AssignedMaterial {
            instance_name: "MI_Stage6C_Red".into(),
        },
        Transform::from_xyz(-1.5, 0.0, 0.0),
        Stage6CRedCube,
    ));

    // Синий объект.
    commands.spawn((
        Name::new("Stage6C_BlueCube"),
        Mesh3d(meshes.add(Cuboid::new(2.0, 2.0, 2.0))),
        MeshMaterial3d(placeholder),
        AssignedMaterial {
            instance_name: "MI_Stage6C_Blue".into(),
        },
        Transform::from_xyz(1.5, 0.0, 0.0),
        Stage6CBlueCube,
    ));

    commands.spawn((
        Camera3d::default(),
        Transform::from_xyz(5.0, 3.8, 9.0)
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

fn stage6c_controller(
    keys: Res<ButtonInput<KeyCode>>,
    mut state: ResMut<Stage6CState>,
    mut library: ResMut<MaterialLibrary>,
    cache: Res<CompiledMaterialCache>,
    materials: Res<Assets<GraphMaterial>>,

    red_cubes: Query<
    (Entity, &MeshMaterial3d<GraphMaterial>),
    With<Stage6CRedCube>,
    >,

    blue_cubes: Query<
    (Entity, &MeshMaterial3d<GraphMaterial>),
    With<Stage6CBlueCube>,
    >,
) {
    // Создаём два независимых Instance на основе одного PBR-графа.
    if state.phase == 0 {
        let Some(base) = library.instances.get("MI_DefaultPbr").cloned()
            else {
                return;
            };

        if !cache.compiled.contains_key(&base.parent_graph) {
            return;
        }

        let mut red = base.clone();
        red.name = "MI_Stage6C_Red".into();
        red.vector_overrides
            .insert("BaseTint".into(), state.red_tint);
        red.scalar_overrides
            .insert("Roughness".into(), state.red_roughness);

        let mut blue = base;
        blue.name = "MI_Stage6C_Blue".into();
        blue.vector_overrides
            .insert("BaseTint".into(), state.blue_tint);
        blue.scalar_overrides
            .insert("Roughness".into(), state.blue_roughness);

        library.instances.insert(red.name.clone(), red);
        library.instances.insert(blue.name.clone(), blue);

        library.dirty_instances.push("MI_Stage6C_Red".into());
        library.dirty_instances.push("MI_Stage6C_Blue".into());

        info!("[Stage 6C] Created two independent Material Instances.");

        state.phase = 1;
        return;
    }

    // Ждём, пока оба GraphMaterial будут назначены объектам.
    if state.phase == 1 {
        let Some((red_entity, red_material)) = red_cubes.iter().next()
            else {
                return;
            };

        let Some((blue_entity, blue_material)) = blue_cubes.iter().next()
            else {
                return;
            };

        if !cache.instance_handles.contains_key("MI_Stage6C_Red")
            || !cache.instance_handles.contains_key("MI_Stage6C_Blue")
        {
            return;
        }

        state.red_entity = Some(red_entity);
        state.blue_entity = Some(blue_entity);

        state.red_handle = Some(red_material.0.clone());
        state.blue_handle = Some(blue_material.0.clone());

        state.phase = 2;

        info!("[Stage 6C] Both Material Instances are ready.");
        info!("[Stage 6C] Red cube controls:");
        info!("[Stage 6C] 1/2/3 = red tint presets.");
        info!("[Stage 6C] 4/5/6 = red roughness 0.05/0.3/0.9.");
        info!("[Stage 6C] Blue cube controls:");
        info!("[Stage 6C] 7/8/9 = blue tint presets.");
        info!("[Stage 6C] Q/W/E = blue roughness 0.05/0.3/0.9.");
        info!("[Stage 6C] Change one material and watch the other cube.");

        return;
    }

    if state.phase != 2 {
        return;
    }

    // Не начинаем новое изменение, пока не проверено предыдущее.
    if state.pending_check {
        state.pending_frames = state.pending_frames.saturating_add(1);

        let (
            Some(red_entity),
            Some(blue_entity),
            Some(red_handle),
            Some(blue_handle),
        ) = (
            state.red_entity,
            state.blue_entity,
            state.red_handle.as_ref(),
            state.blue_handle.as_ref(),
        )
            else {
                return;
            };

        // Проверяем, что Entity и handles не изменились.
        let Ok((current_red_entity, current_red_material)) =
            red_cubes.get(red_entity)
            else {
                error!("[Stage 6C] FAIL: Red Entity disappeared.");
                state.pending_check = false;
                return;
            };

        let Ok((current_blue_entity, current_blue_material)) =
            blue_cubes.get(blue_entity)
            else {
                error!("[Stage 6C] FAIL: Blue Entity disappeared.");
                state.pending_check = false;
                return;
            };

        if current_red_entity != red_entity
            || current_blue_entity != blue_entity
            || current_red_material.0 != *red_handle
            || current_blue_material.0 != *blue_handle
        {
            error!("[Stage 6C] FAIL: Entity or material handle changed.");
            state.pending_check = false;
            return;
        }

        // Получаем актуальные GPU-материалы.
        let Some(red_material) = materials.get(red_handle) else {
            return;
        };

        let Some(blue_material) = materials.get(blue_handle) else {
            return;
        };

        let Some(compiled) = cache.compiled.get("M_DefaultPbr") else {
            return;
        };

        let Some(&tint_slot) = compiled.vector_slots.get("BaseTint") else {
            error!("[Stage 6C] BaseTint slot not found.");
            state.pending_check = false;
            return;
        };

        let Some(&rough_slot) = compiled.scalar_slots.get("Roughness") else {
            error!("[Stage 6C] Roughness slot not found.");
            state.pending_check = false;
            return;
        };

        // Читаем параметры обоих материалов.
        let red_actual_tint = red_material.uniforms.vectors[tint_slot];
        let blue_actual_tint = blue_material.uniforms.vectors[tint_slot];

        let red_actual_roughness =
            red_material.uniforms.scalars[rough_slot / 4][rough_slot % 4];

        let blue_actual_roughness =
            blue_material.uniforms.scalars[rough_slot / 4][rough_slot % 4];

        let red_ok = uniforms_match(
            red_actual_tint,
            red_actual_roughness,
            state.red_tint,
            state.red_roughness,
        );

        let blue_ok = uniforms_match(
            blue_actual_tint,
            blue_actual_roughness,
            state.blue_tint,
            state.blue_roughness,
        );

        if red_ok && blue_ok {
            info!(
                "[Stage 6C] PASS: both instances have correct independent uniforms."
            );
            info!(
                "[Stage 6C] PASS: both Entity IDs and material handles stayed unchanged."
            );

            state.pending_check = false;
            state.pending_frames = 0;
            return;
        }

        if state.pending_frames > 30 {
            error!(
                "[Stage 6C] FAIL: uniforms did not reach expected values."
            );
            error!(
                "[Stage 6C] Red correct: {}, Blue correct: {}",
                red_ok,
                blue_ok
            );

            state.pending_check = false;
            state.pending_frames = 0;
        }

        return;
    }

    // Изменения BaseTint красного материала.
    let red_tint = if keys.just_pressed(KeyCode::Digit1) {
        Some([1.0, 0.08, 0.035])
    } else if keys.just_pressed(KeyCode::Digit2) {
        Some([0.025, 0.18, 1.0])
    } else if keys.just_pressed(KeyCode::Digit3) {
        Some([0.05, 1.0, 0.12])
    } else {
        None
    };

    // Изменения Roughness красного материала.
    let red_roughness = if keys.just_pressed(KeyCode::Digit4) {
        Some(0.05)
    } else if keys.just_pressed(KeyCode::Digit5) {
        Some(0.3)
    } else if keys.just_pressed(KeyCode::Digit6) {
        Some(0.9)
    } else {
        None
    };

    // Изменения BaseTint синего материала.
    let blue_tint = if keys.just_pressed(KeyCode::Digit7) {
        Some([0.025, 0.18, 1.0])
    } else if keys.just_pressed(KeyCode::Digit8) {
        Some([1.0, 0.08, 0.035])
    } else if keys.just_pressed(KeyCode::Digit9) {
        Some([0.05, 1.0, 0.12])
    } else {
        None
    };

    // Изменения Roughness синего материала.
    let blue_roughness = if keys.just_pressed(KeyCode::KeyQ) {
        Some(0.05)
    } else if keys.just_pressed(KeyCode::KeyW) {
        Some(0.3)
    } else if keys.just_pressed(KeyCode::KeyE) {
        Some(0.9)
    } else {
        None
    };

    let mut changed = false;

    if red_tint.is_some() || red_roughness.is_some() {
        if let Some(instance) = library.instances.get_mut("MI_Stage6C_Red") {
            if let Some(tint) = red_tint {
                instance.vector_overrides
                    .insert("BaseTint".into(), tint);
                state.red_tint = tint;

                info!("[Stage 6C] Red BaseTint changed to {:?}", tint);
            }

            if let Some(value) = red_roughness {
                instance.scalar_overrides
                    .insert("Roughness".into(), value);
                state.red_roughness = value;

                info!("[Stage 6C] Red Roughness changed to {}", value);
            }

            library.dirty_instances.push("MI_Stage6C_Red".into());
            changed = true;
        }
    }

    if blue_tint.is_some() || blue_roughness.is_some() {
        if let Some(instance) = library.instances.get_mut("MI_Stage6C_Blue") {
            if let Some(tint) = blue_tint {
                instance.vector_overrides
                    .insert("BaseTint".into(), tint);
                state.blue_tint = tint;

                info!("[Stage 6C] Blue BaseTint changed to {:?}", tint);
            }

            if let Some(value) = blue_roughness {
                instance.scalar_overrides
                    .insert("Roughness".into(), value);
                state.blue_roughness = value;

                info!("[Stage 6C] Blue Roughness changed to {}", value);
            }

            library.dirty_instances.push("MI_Stage6C_Blue".into());
            changed = true;
        }
    }

    if changed {
        state.pending_check = true;
        state.pending_frames = 0;
    }
}

fn uniforms_match(
    actual_tint: Vec4,
    actual_roughness: f32,
    expected_tint: [f32; 3],
    expected_roughness: f32,
) -> bool {
    let tint_ok =
        (actual_tint.x - expected_tint[0]).abs() < 0.001
        && (actual_tint.y - expected_tint[1]).abs() < 0.001
        && (actual_tint.z - expected_tint[2]).abs() < 0.001;

    let roughness_ok =
        (actual_roughness - expected_roughness).abs() < 0.001;

    tint_ok && roughness_ok
}
