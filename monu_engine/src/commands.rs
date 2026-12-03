use crate::ecs::Primitives;
use crate::generators::CaveVolume;
use crate::gizmos::GridShown;
use crate::history::{EditorHistory, EntitySnapshot, SavedEntityKind, UndoAction};
use crate::project::{GeneratedRockTag, PrimitiveKind};
use crate::terrain::{TerrainChunk, TerrainHeightmap};
use crate::world::{LevelObject, ManuallyHidden};
use bevy::math::DVec3;
use bevy::prelude::*;
use big_space::prelude::CellCoord;

/// Команды, которые UI редактора отправляет в ядро движка
#[derive(Message, Debug, Clone)]
pub enum EditorCommand {
    SpawnCube { name: String, size: Vec3, pos: Vec3 },
    SpawnPlane { size: f32 },
    DeleteEntity(Entity),
    ToggleGrid,
    SaveLevelSettings,
    ReloadLevelSettings,
    SetCameraWorldPos(DVec3),
    SetCameraTransform { world_pos: DVec3, rotation: Quat },
    ToggleVisibility(Entity),
    DeleteRecursive(Entity),
    SpawnGeneratedRock {
        params: crate::generators::RockParams,
        world_pos: DVec3,
    },
}

pub struct EditorCommandsPlugin;

impl Plugin for EditorCommandsPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<EditorCommand>()
            .add_systems(Update, handle_scene_commands);
    }
}

fn handle_scene_commands(
    mut commands: Commands,
    mut reader: MessageReader<EditorCommand>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut history: ResMut<EditorHistory>,
    settings: Res<crate::settings::LevelSettings>,
    grid_root: Query<Entity, With<crate::app::WorldGridRoot>>,
    grid_shown: Option<Res<GridShown>>,
    mut vis_q: Query<&mut Visibility>,
    is_manually_hidden: Query<(), With<ManuallyHidden>>,
    snap_q: Query<(
        Option<&Name>,
        &Transform,
        Option<&CellCoord>,
        Option<&ManuallyHidden>,
        Option<&PrimitiveKind>,
        Option<&GeneratedRockTag>,
        Option<&CaveVolume>,
        Option<(&TerrainChunk, &TerrainHeightmap)>,
        Option<&Children>,
    )>,
) {
    let Ok(root_entity) = grid_root.single() else { return };

    for cmd in reader.read() {
        match cmd {
            EditorCommand::SpawnGeneratedRock { params, world_pos } => {
                let mesh = meshes.add(crate::generators::generate_rock_mesh(params));
                let mat = materials.add(StandardMaterial {
                    base_color: Color::srgb(0.65, 0.63, 0.60),
                    perceptual_roughness: 0.92,
                    reflectance: 0.12,
                    ..default()
                });
                let (cell, local_pos) = settings.space.from_world_pos(*world_pos);
                let label = match params.preset {
                    crate::generators::RockPreset::Boulder => "Boulder",
                    crate::generators::RockPreset::Cliff => "Cliff",
                    crate::generators::RockPreset::SharpRock => "SharpRock",
                    crate::generators::RockPreset::FlatSlab => "FlatSlab",
                };
                let name = format!("{label}_{}", params.seed);
                let tf = Transform::from_translation(local_pos);
                let ent = commands
                    .spawn((
                        Name::new(name.clone()),
                        LevelObject,
                        GeneratedRockTag(params.clone()),
                        Mesh3d(mesh),
                        MeshMaterial3d(mat),
                        tf,
                        Visibility::default(),
                        cell,
                    ))
                    .id();
                commands.entity(root_entity).add_child(ent);

                history.push(UndoAction::Spawned(vec![EntitySnapshot {
                    orig_entity: ent,
                    name,
                    cell,
                    transform: tf,
                    hidden: false,
                    kind: SavedEntityKind::Rock(params.clone()),
                    children: Vec::new(),
                }]));
            }
            EditorCommand::ToggleVisibility(entity) => {
                if is_manually_hidden.contains(*entity) {
                    commands.entity(*entity).remove::<ManuallyHidden>();
                    if let Ok(mut vis) = vis_q.get_mut(*entity) {
                        *vis = Visibility::Inherited;
                    }
                } else {
                    commands.entity(*entity).insert(ManuallyHidden);
                    if let Ok(mut vis) = vis_q.get_mut(*entity) {
                        *vis = Visibility::Hidden;
                    }
                }
            }
            EditorCommand::SpawnCube { name, size, pos } => {
                let entity = Primitives::cube(&mut commands, &mut meshes, &mut materials, name, *size, *pos)
                    .insert((CellCoord::default(), PrimitiveKind::Cube { size: *size }))
                    .id();
                commands.entity(root_entity).add_child(entity);

                history.push(UndoAction::Spawned(vec![EntitySnapshot {
                    orig_entity: entity,
                    name: name.clone(),
                    cell: CellCoord::default(),
                    transform: Transform::from_translation(*pos),
                    hidden: false,
                    kind: SavedEntityKind::Cube { size: *size },
                    children: Vec::new(),
                }]));
            }
            EditorCommand::SpawnPlane { size } => {
                let entity = Primitives::plane(&mut commands, &mut meshes, &mut materials, *size)
                    .insert((CellCoord::default(), PrimitiveKind::Plane { size: *size }))
                    .id();
                commands.entity(root_entity).add_child(entity);

                history.push(UndoAction::Spawned(vec![EntitySnapshot {
                    orig_entity: entity,
                    name: "Ground".into(),
                    cell: CellCoord::default(),
                    transform: Transform::default(),
                    hidden: false,
                    kind: SavedEntityKind::Plane { size: *size },
                    children: Vec::new(),
                }]));
            }
            EditorCommand::DeleteEntity(entity) | EditorCommand::DeleteRecursive(entity) => {
                let target = history.resolve(*entity);
                if let Some(snap) = capture_snapshot(target, &snap_q) {
                    history.push(UndoAction::Deleted(vec![snap]));
                }
                if let Ok(mut ent_cmds) = commands.get_entity(target) {
                    ent_cmds.despawn();
                }
            }
            EditorCommand::ToggleGrid => {
                if grid_shown.is_some() {
                    commands.remove_resource::<GridShown>();
                } else {
                    commands.insert_resource(GridShown);
                }
            }
            _ => {}
        }
    }
}

pub fn capture_snapshot(
    entity: Entity,
    q: &Query<(
        Option<&Name>,
        &Transform,
        Option<&CellCoord>,
        Option<&ManuallyHidden>,
        Option<&PrimitiveKind>,
        Option<&GeneratedRockTag>,
        Option<&CaveVolume>,
        Option<(&TerrainChunk, &TerrainHeightmap)>,
        Option<&Children>,
    )>,
) -> Option<EntitySnapshot> {
    let (name_o, tf, cell_o, hid_o, prim_o, rock_o, cave_o, chunk_o, ch_o) = q.get(entity).ok()?;
    let kind = if let Some(p) = prim_o {
        match p {
            PrimitiveKind::Cube { size } => SavedEntityKind::Cube { size: *size },
            PrimitiveKind::Plane { size } => SavedEntityKind::Plane { size: *size },
        }
    } else if let Some(r) = rock_o {
        SavedEntityKind::Rock(r.0.clone())
    } else if let Some(c) = cave_o {
        SavedEntityKind::Cave(c.clone())
    } else if let Some((tc, hm)) = chunk_o {
        SavedEntityKind::TerrainChunk { coord: tc.coord, hm: hm.clone() }
    } else {
        return None;
    };

    let mut children = Vec::new();
    if let Some(list) = ch_o {
        for child in list.iter() {
            if let Some(cs) = capture_snapshot(child, q) {
                children.push(cs);
            }
        }
    }

    Some(EntitySnapshot {
        orig_entity: entity,
        name: name_o.map(|n| n.as_str().to_string()).unwrap_or_else(|| "Entity".into()),
        cell: cell_o.copied().unwrap_or_default(),
        transform: *tf,
        hidden: hid_o.is_some(),
        kind,
        children,
    })
}
