
use bevy::prelude::*;
use monu::engine::materials::{
    AssignedMaterial,
    CompiledMaterialCache,
    GraphMaterial,
    MaterialInstanceAsset,
    MaterialLibrary,
    UniversalMaterialPlugin,
};

#[derive(Component)]
struct Stage6BCube;

#[derive(Resource, Default)]
struct Stage6BState {
    phase: u8,
    entity: Option<Entity>,
    handle: Option<Handle<GraphMaterial>>,
    expected_tint: [f32; 3],
    expected_roughness: f32,
    pending_check: bool,
}

fn main() {
    App::new()
        .init_resource::<Stage6BState>()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Monu — Material Runtime Stage 6B".into(),
                resolution: (1100, 720).into(),
                ..default()
            }),
            ..default()
        }))
        .add_plugins(UniversalMaterialPlugin)
        .add_systems(Startup, setup_scene)
        .add_systems(PostUpdate, stage6b_controller)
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

    commands.spawn((
        Name::new("Stage6B_RuntimeCube"),
        Mesh3d(meshes.add(Cuboid::new(2.0, 2.0, 2.0))),
        MeshMaterial3d(placeholder),
        AssignedMaterial {
            instance_name: "MI_Stage6B_Runtime".into(),
        },
        Transform::default(),
        Stage6BCube,
    ));

    commands.spawn((
        Camera3d::default(),
        Transform::from_xyz(4.5, 3.5, 7.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));

    commands.spawn((
        DirectionalLight {
            illuminance: 12_000.0,
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_rotation(Quat::from_euler(
            EulerRot::XYZ, -0.7, -0.8, 0.0,
        )),
    ));
}

fn stage6b_controller(
    keys: Res<ButtonInput<KeyCode>>,
    mut state: ResMut<Stage6BState>,
    mut library: ResMut<MaterialLibrary>,
    cache: Res<CompiledMaterialCache>,
    materials: Res<Assets<GraphMaterial>>,
    cubes: Query<(Entity, &MeshMaterial3d<GraphMaterial>), With<Stage6BCube>>,
) {
    // Создаём отдельный Instance на основе встроенного PBR.
    if state.phase == 0 {
        let Some(mut instance) = library.instances.get("MI_DefaultPbr").cloned() else {
            return;
        };

        if !cache.compiled.contains_key(&instance.parent_graph) {
            return;
        }

        instance.name = "MI_Stage6B_Runtime".into();
        instance.vector_overrides
            .insert("BaseTint".into(), [0.75, 0.75, 0.78]);
        instance.scalar_overrides
            .insert("Roughness".into(), 0.75);

        library.instances.insert(instance.name.clone(), instance);
        library.dirty_instances.push("MI_Stage6B_Runtime".into());

        info!("[Stage 6B] Created runtime Material Instance.");
        state.phase = 1;
        return;
    }

    // Ждём назначения GraphMaterial на куб.
    if state.phase == 1 {
        let Some((entity, material)) = cubes.iter().next() else {
            return;
        };

        if !cache.instance_handles.contains_key("MI_Stage6B_Runtime") {
            return;
        }

        state.entity = Some(entity);
        state.handle = Some(material.0.clone());
        state.phase = 2;

        info!("[Stage 6B] Ready. Entity and material handle captured.");
        info!("[Stage 6B] Controls: 1 red, 2 blue, 3 green.");
        info!("[Stage 6B] Controls: 4 roughness 0.05, 5 = 0.3, 6 = 0.9.");
        return;
    }

    if state.phase != 2 {
        return;
    }

    // Изменяем параметры существующего Instance.
    let mut changed = false;

    let tint = if keys.just_pressed(KeyCode::Digit1) {
        Some([1.0, 0.08, 0.035])
    } else if keys.just_pressed(KeyCode::Digit2) {
        Some([0.025, 0.18, 1.0])
    } else if keys.just_pressed(KeyCode::Digit3) {
        Some([0.05, 1.0, 0.12])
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

    if tint.is_some() || roughness.is_some() {
        if let Some(instance) = library.instances.get_mut("MI_Stage6B_Runtime") {
            if let Some(tint) = tint {
                instance.vector_overrides.insert("BaseTint".into(), tint);
                state.expected_tint = tint;
                info!("[Stage 6B] BaseTint changed to {:?}", tint);
            }

            if let Some(value) = roughness {
                instance.scalar_overrides.insert("Roughness".into(), value);
                state.expected_roughness = value;
                info!("[Stage 6B] Roughness changed to {}", value);
            }

            library.dirty_instances.push("MI_Stage6B_Runtime".into());
            state.pending_check = true;
            changed = true;
        }
    }

    if changed {
        return;
    }

    // Проверяем обновление на следующем кадре.
    if !state.pending_check {
        return;
    }

    let (Some(entity), Some(original_handle)) =
        (state.entity, state.handle.as_ref())
        else {
            return;
        };

    let Ok((current_entity, current_material)) = cubes.get(entity) else {
        error!("[Stage 6B] FAIL: original Entity disappeared.");
        state.pending_check = false;
        return;
    };

    if current_entity != entity || current_material.0 != *original_handle {
        error!("[Stage 6B] FAIL: Entity or material handle changed.");
        state.pending_check = false;
        return;
    }

    let Some(material) = materials.get(original_handle) else {
        return;
    };

    let Some(compiled) = cache.compiled.get("M_DefaultPbr") else {
        return;
    };

    let Some(&tint_slot) = compiled.vector_slots.get("BaseTint") else {
        error!("[Stage 6B] BaseTint slot not found.");
        return;
    };

    let Some(&rough_slot) = compiled.scalar_slots.get("Roughness") else {
        error!("[Stage 6B] Roughness slot not found.");
        return;
    };

    let actual_tint = material.uniforms.vectors[tint_slot];
    let actual_roughness =
        material.uniforms.scalars[rough_slot / 4][rough_slot % 4];

    let tint_ok =
        (actual_tint.x - state.expected_tint[0]).abs() < 0.001
        && (actual_tint.y - state.expected_tint[1]).abs() < 0.001
        && (actual_tint.z - state.expected_tint[2]).abs() < 0.001;

    let roughness_ok =
        (actual_roughness - state.expected_roughness).abs() < 0.001;

    if tint_ok && roughness_ok {
        info!(
            "[Stage 6B] PASS: uniforms updated. Entity and material handle stayed unchanged."
        );
        state.pending_check = false;
    }
}
