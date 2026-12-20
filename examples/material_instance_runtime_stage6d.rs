
use bevy::prelude::*;
use std::path::{Path, PathBuf};

use monu::engine::materials::{
    AssignedMaterial,
    CompiledMaterialCache,
    GraphMaterial,
    MaterialInstanceAsset,
    MaterialLibrary,
    UniversalMaterialPlugin,
};

use monu::engine::materials::instance_validation::resolve_material_instance;
use monu::engine::materials::storage::{
    load_material_instance,
    save_material_instance,
};

const RED_NAME: &str = "MI_Stage6D_Red";
const BLUE_NAME: &str = "MI_Stage6D_Blue";

#[derive(Clone, Copy, PartialEq)]
enum Stage6DMode {
    Save,
    Load,
}

#[derive(Resource)]
struct Stage6DState {
    mode: Stage6DMode,
    phase: u8,

    red_entity: Option<Entity>,
    blue_entity: Option<Entity>,

    red_handle: Option<Handle<GraphMaterial>>,
    blue_handle: Option<Handle<GraphMaterial>>,

    red_tint: [f32; 3],
    blue_tint: [f32; 3],

    red_roughness: f32,
    blue_roughness: f32,

    verify_frames: u8,
}

impl Stage6DState {
    fn from_env() -> Self {
        let mode = match std::env::var("MONU_STAGE6D_MODE").as_deref() {
            Ok("load") => Stage6DMode::Load,
            _ => Stage6DMode::Save,
        };

        Self {
            mode,
            phase: 0,

            red_entity: None,
            blue_entity: None,

            red_handle: None,
            blue_handle: None,

            red_tint: [1.0, 0.08, 0.035],
            blue_tint: [0.025, 0.18, 1.0],

            red_roughness: 0.2,
            blue_roughness: 0.85,

            verify_frames: 0,
        }
    }
}

fn main() {
    App::new()
        .insert_resource(Stage6DState::from_env())
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Monu — Material Runtime Stage 6D".into(),
                resolution: (1200, 760).into(),
                ..default()
            }),
            ..default()
        }))
        .add_plugins(UniversalMaterialPlugin)
        .add_systems(Startup, setup_scene)
        .add_systems(PostUpdate, stage6d_controller)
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
        Name::new("Stage6D_RedCube"),
        Mesh3d(meshes.add(Cuboid::new(2.0, 2.0, 2.0))),
        MeshMaterial3d(placeholder.clone()),
        AssignedMaterial {
            instance_name: RED_NAME.into(),
        },
        Transform::from_xyz(-1.5, 0.0, 0.0),
    ));

    commands.spawn((
        Name::new("Stage6D_BlueCube"),
        Mesh3d(meshes.add(Cuboid::new(2.0, 2.0, 2.0))),
        MeshMaterial3d(placeholder),
        AssignedMaterial {
            instance_name: BLUE_NAME.into(),
        },
        Transform::from_xyz(1.5, 0.0, 0.0),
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

fn instance_path(name: &str) -> PathBuf {
    Path::new("target")
    .join("monu_stage6d")
    .join(format!("{name}.mmi"))
}

fn create_instances(
    library: &mut MaterialLibrary,
    state: &mut Stage6DState,
) -> bool {
    let Some(base) = library.instances.get("MI_DefaultPbr").cloned()
        else {
            return false;
        };

    let mut red = base.clone();
    red.name = RED_NAME.into();
    red.vector_overrides.insert(
        "BaseTint".into(),
        state.red_tint,
    );
    red.scalar_overrides.insert(
        "Roughness".into(),
        state.red_roughness,
    );

    let mut blue = base;
    blue.name = BLUE_NAME.into();
    blue.vector_overrides.insert(
        "BaseTint".into(),
        state.blue_tint,
    );
    blue.scalar_overrides.insert(
        "Roughness".into(),
        state.blue_roughness,
    );

    library.instances.insert(RED_NAME.into(), red);
    library.instances.insert(BLUE_NAME.into(), blue);

    true
}

fn load_instances(
    library: &mut MaterialLibrary,
    state: &mut Stage6DState,
) -> anyhow::Result<()> {
    let red = load_material_instance(instance_path(RED_NAME))?;
    let blue = load_material_instance(instance_path(BLUE_NAME))?;

    let graph = library.graphs
        .get("M_DefaultPbr")
        .ok_or_else(|| anyhow::anyhow!("M_DefaultPbr graph not found"))?;

    // Проверяем, что оба файла относятся к существующему графу
    // и содержат допустимые параметры.
    let red_resolved = resolve_material_instance(&red, graph)
        .map_err(|errors| anyhow::anyhow!(
            "Red Material Instance validation failed: {:?}",
            errors
        ))?;

    let blue_resolved = resolve_material_instance(&blue, graph)
        .map_err(|errors| anyhow::anyhow!(
            "Blue Material Instance validation failed: {:?}",
            errors
        ))?;

    if red.name != RED_NAME || blue.name != BLUE_NAME {
        anyhow::bail!("Material Instance name does not match its file");
    }

    if red.parent_graph != "M_DefaultPbr"
        || blue.parent_graph != "M_DefaultPbr"
    {
        anyhow::bail!("Unexpected parent graph in saved Material Instance");
    }

    state.red_tint = *red_resolved.vectors
        .get("BaseTint")
        .ok_or_else(|| anyhow::anyhow!("Red BaseTint is missing"))?;

    state.blue_tint = *blue_resolved.vectors
        .get("BaseTint")
        .ok_or_else(|| anyhow::anyhow!("Blue BaseTint is missing"))?;

    state.red_roughness = *red_resolved.scalars
        .get("Roughness")
        .ok_or_else(|| anyhow::anyhow!("Red Roughness is missing"))?;

    state.blue_roughness = *blue_resolved.scalars
        .get("Roughness")
        .ok_or_else(|| anyhow::anyhow!("Blue Roughness is missing"))?;

    library.instances.insert(RED_NAME.into(), red);
    library.instances.insert(BLUE_NAME.into(), blue);

    Ok(())
}

fn instances_match(
    a: &MaterialInstanceAsset,
    b: &MaterialInstanceAsset,
) -> bool {
    a.name == b.name
    && a.parent_graph == b.parent_graph
    && a.scalar_overrides == b.scalar_overrides
    && a.vector_overrides == b.vector_overrides
    && a.textures == b.textures
}

fn save_instances(library: &MaterialLibrary) -> anyhow::Result<()> {
    let red = library.instances
        .get(RED_NAME)
        .ok_or_else(|| anyhow::anyhow!("Red instance not found"))?;

    let blue = library.instances
        .get(BLUE_NAME)
        .ok_or_else(|| anyhow::anyhow!("Blue instance not found"))?;

    save_material_instance(instance_path(RED_NAME), red)?;
    save_material_instance(instance_path(BLUE_NAME), blue)?;

    // Сразу читаем файлы обратно и сравниваем с исходными данными.
    let red_loaded = load_material_instance(instance_path(RED_NAME))?;
    let blue_loaded = load_material_instance(instance_path(BLUE_NAME))?;

    if !instances_match(red, &red_loaded) {
        anyhow::bail!("Red instance serialization mismatch");
    }

    if !instances_match(blue, &blue_loaded) {
        anyhow::bail!("Blue instance serialization mismatch");
    }

    info!("[Stage 6D] PASS: both files saved and loaded.");
    info!("[Stage 6D] PASS: serialized instances match original data.");

    info!(
        "[Stage 6D] Red: BaseTint={:?}, Roughness={}",
        red.vector_overrides.get("BaseTint"),
        red.scalar_overrides.get("Roughness").unwrap_or(&0.0),
    );

    info!(
        "[Stage 6D] Blue: BaseTint={:?}, Roughness={}",
        blue.vector_overrides.get("BaseTint"),
        blue.scalar_overrides.get("Roughness").unwrap_or(&0.0),
    );

    Ok(())
}

fn stage6d_controller(
    keys: Res<ButtonInput<KeyCode>>,
    mut state: ResMut<Stage6DState>,
    mut library: ResMut<MaterialLibrary>,
    cache: Res<CompiledMaterialCache>,
    materials: Res<Assets<GraphMaterial>>,

    red_cubes: Query<
    (Entity, &MeshMaterial3d<GraphMaterial>),
    With<AssignedMaterial>,
    >,
    blue_cubes: Query<
    (Entity, &MeshMaterial3d<GraphMaterial>),
    With<AssignedMaterial>,
    >,
) {
    // Этап 1: создаём экземпляры или загружаем их с диска.
    if state.phase == 0 {
        if !cache.compiled.contains_key("M_DefaultPbr") {
            return;
        }

        match state.mode {
            Stage6DMode::Save => {
                if !create_instances(&mut library, &mut state) {
                    return;
                }

                info!("[Stage 6D] SAVE mode: new instances created.");
            }

            Stage6DMode::Load => {
                if let Err(error) = load_instances(&mut library, &mut state) {
                    error!("[Stage 6D] LOAD failed: {error}");
                    state.phase = 255;
                    return;
                }

                info!("[Stage 6D] LOAD mode: instances restored from disk.");
                info!("[Stage 6D] Red tint: {:?}", state.red_tint);
                info!("[Stage 6D] Blue tint: {:?}", state.blue_tint);
                info!("[Stage 6D] Red roughness: {}", state.red_roughness);
                info!("[Stage 6D] Blue roughness: {}", state.blue_roughness);
            }
        }

        library.dirty_instances.push(RED_NAME.into());
        library.dirty_instances.push(BLUE_NAME.into());

        state.phase = 1;
        return;
    }

    if state.phase == 255 {
        return;
    }

    // Этап 2: ждём назначения обоих GraphMaterial.
    if state.phase == 1 {
        let Some(red_handle) = cache.instance_handles.get(RED_NAME)
            else {
                return;
            };

        let Some(blue_handle) = cache.instance_handles.get(BLUE_NAME)
            else {
                return;
            };

        let Some((red_entity, red_material)) = red_cubes
            .iter()
            .find(|(_, material)| material.0 == *red_handle)
            else {
                return;
            };

        let Some((blue_entity, blue_material)) = blue_cubes
            .iter()
            .find(|(_, material)| material.0 == *blue_handle)
            else {
                return;
            };

        state.red_entity = Some(red_entity);
        state.blue_entity = Some(blue_entity);

        state.red_handle = Some(red_material.0.clone());
        state.blue_handle = Some(blue_material.0.clone());

        state.phase = 2;

        info!("[Stage 6D] Both instances assigned.");
        info!("[Stage 6D] Entity IDs and material handles captured.");

        if state.mode == Stage6DMode::Load {
            info!("[Stage 6D] Loaded values are now active in the scene.");
            info!("[Stage 6D] Check that both cubes show their saved colors.");
        }

        info!("[Stage 6D] Controls: same as Stage 6C.");
        info!("[Stage 6D] Press S to save both instances.");

        return;
    }

    if state.phase != 2 {
        return;
    }

    // Этап 3: изменение параметров экземпляров.
    let red_tint = if keys.just_pressed(KeyCode::Digit1) {
        Some([1.0, 0.08, 0.035])
    } else if keys.just_pressed(KeyCode::Digit2) {
        Some([0.025, 0.18, 1.0])
    } else if keys.just_pressed(KeyCode::Digit3) {
        Some([0.05, 1.0, 0.12])
    } else {
        None
    };

    let red_roughness = if keys.just_pressed(KeyCode::Digit4) {
        Some(0.05)
    } else if keys.just_pressed(KeyCode::Digit5) {
        Some(0.3)
    } else if keys.just_pressed(KeyCode::Digit6) {
        Some(0.9)
    } else {
        None
    };

    let blue_tint = if keys.just_pressed(KeyCode::Digit7) {
        Some([0.025, 0.18, 1.0])
    } else if keys.just_pressed(KeyCode::Digit8) {
        Some([1.0, 0.08, 0.035])
    } else if keys.just_pressed(KeyCode::Digit9) {
        Some([0.05, 1.0, 0.12])
    } else {
        None
    };

    let blue_roughness = if keys.just_pressed(KeyCode::KeyQ) {
        Some(0.05)
    } else if keys.just_pressed(KeyCode::KeyW) {
        Some(0.3)
    } else if keys.just_pressed(KeyCode::KeyE) {
        Some(0.9)
    } else {
        None
    };

    if let Some(instance) = library.instances.get_mut(RED_NAME) {
        let mut changed = false;

        if let Some(tint) = red_tint {
            instance.vector_overrides.insert("BaseTint".into(), tint);
            state.red_tint = tint;
            changed = true;
        }

        if let Some(value) = red_roughness {
            instance.scalar_overrides.insert("Roughness".into(), value);
            state.red_roughness = value;
            changed = true;
        }

        if changed {
            library.dirty_instances.push(RED_NAME.into());
        }
    }

    if let Some(instance) = library.instances.get_mut(BLUE_NAME) {
        let mut changed = false;

        if let Some(tint) = blue_tint {
            instance.vector_overrides.insert("BaseTint".into(), tint);
            state.blue_tint = tint;
            changed = true;
        }

        if let Some(value) = blue_roughness {
            instance.scalar_overrides.insert("Roughness".into(), value);
            state.blue_roughness = value;
            changed = true;
        }

        if changed {
            library.dirty_instances.push(BLUE_NAME.into());
        }
    }

    // Этап 4: сохраняем оба экземпляра по нажатию S.
    if keys.just_pressed(KeyCode::KeyS) {
        match save_instances(&library) {
            Ok(()) => {
                info!("[Stage 6D] Save completed.");
                info!("[Stage 6D] Files are in target/monu_stage6d/");
            }
            Err(error) => {
                error!("[Stage 6D] Save failed: {error}");
            }
        }
    }

    // Проверяем, что ссылки на объекты и материалы не изменились.
    let (Some(red_entity), Some(blue_entity)) =
        (state.red_entity, state.blue_entity)
        else {
            return;
        };

    let (Some(red_handle), Some(blue_handle)) =
        (state.red_handle.as_ref(), state.blue_handle.as_ref())
        else {
            return;
        };

    let red_ok = red_cubes.iter().any(|(entity, material)| {
        entity == red_entity && material.0 == *red_handle
    });

    let blue_ok = blue_cubes.iter().any(|(entity, material)| {
        entity == blue_entity && material.0 == *blue_handle
    });

    if !red_ok || !blue_ok {
        error!("[Stage 6D] FAIL: Entity or material handle changed.");
        state.phase = 255;
        return;
    }

    let _ = &materials;
    let _ = &mut state.verify_frames;
}
