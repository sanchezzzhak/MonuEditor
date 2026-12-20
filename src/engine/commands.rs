use crate::engine::ecs::Primitives;
use crate::engine::generators::{CaveVolume, RockParams, RockPreset};
use crate::engine::gizmos::GridShown;
use crate::engine::history::{EditorHistory, EntitySnapshot, SavedEntityKind, UndoAction};
use crate::engine::project::{GeneratedRockTag, ObjAssetTag, PrimitiveKind, GltfAssetTag, ProjectPaths};
use crate::engine::terrain::{TerrainChunk, TerrainHeightmap};
use crate::engine::world::{LevelObject, ManuallyHidden};
use crate::engine::assets::{AssetId, AssetRegistry};

use bevy::math::DVec3;
use bevy::prelude::*;
use big_space::prelude::CellCoord;

use std::path::PathBuf;

/// Выносим громоздкий кортеж компонентов в псевдоним типа
type SnapshotQueryItem<'a> = (
    Option<&'a Name>,
    &'a Transform,
    Option<&'a CellCoord>,
    Option<&'a ManuallyHidden>,
    Option<&'a PrimitiveKind>,
    Option<&'a GeneratedRockTag>,
    Option<&'a CaveVolume>,
    Option<(&'a TerrainChunk, &'a TerrainHeightmap)>,
    Option<&'a Children>,
    Option<&'a ObjAssetTag>,
    Option<&'a GltfAssetTag>,
);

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
    SpawnGeneratedRock { params: RockParams, world_pos: DVec3 },
    SpawnObjAsset { path: PathBuf, world_pos: DVec3 },
    SpawnGltfAsset {
        asset_id: AssetId,
        scene_index: usize,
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
    registry: Res<AssetRegistry>,
    project_paths: Res<ProjectPaths>,
    asset_server: Res<AssetServer>,
    settings: Res<crate::engine::settings::LevelSettings>,
    grid_root: Query<Entity, With<crate::engine::app::WorldGridRoot>>,
    grid_shown: Option<Res<GridShown>>,
    mut vis_q: Query<&mut Visibility>,
    is_manually_hidden: Query<(), With<ManuallyHidden>>,
    snap_q: Query<SnapshotQueryItem>,
) {
    let Ok(root_entity) = grid_root.single() else { return };

    for cmd in reader.read() {
        match cmd {
            EditorCommand::SpawnObjAsset { path, world_pos } => {
                let Ok(raw_mesh) = crate::engine::obj_loader::load_obj_mesh(path) else {
                    error!("Failed to load OBJ: {:?}", path);
                    continue;
                };

                let (cell, local_pos) = settings.space.from_world_pos(*world_pos);
                let name = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("ObjMesh")
                    .to_string();
                let tf = Transform::from_translation(local_pos);

                let ent = commands
                    .spawn((
                        Name::new(name.clone()),
                        LevelObject,
                        ObjAssetTag(path.clone()),
                        Mesh3d(meshes.add(raw_mesh)),
                        MeshMaterial3d(materials.add(StandardMaterial {
                            base_color: Color::srgb(0.75, 0.75, 0.78),
                            perceptual_roughness: 0.85,
                            ..default()
                        })),
                        tf,
                        Visibility::default(),
                        cell,
                    ))
                    .id();

                register_spawned(
                    &mut commands,
                    &mut history,
                    root_entity,
                    ent,
                    name,
                    cell,
                    tf,
                    SavedEntityKind::ObjMesh(path.clone()),
                );
            }

            EditorCommand::SpawnGltfAsset {
                asset_id,
                scene_index,
                world_pos,
            } => {
                let Some(path) = registry.resolve(
                    &project_paths.content_dir,
                    *asset_id,
                ) else {
                    error!("GLB не найден в Asset Registry: {:?}", asset_id);
                    continue;
                };

                let (cell, local_pos) = settings.space.from_world_pos(*world_pos);

                let name = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("GltfAsset")
                    .to_string();

                let scene_handle = asset_server
                    .load_builder()
                    .override_unapproved()
                    .load(
                        bevy::gltf::GltfAssetLabel::Scene(*scene_index)
                        .from_asset(path.clone())
                    );

                let tf = Transform::from_translation(local_pos);

                let ent = commands.spawn((
                    Name::new(name.clone()),
                    LevelObject,
                    GltfAssetTag {
                        asset_id: *asset_id,
                        scene_index: *scene_index,
                    },
                    tf,
                    Visibility::default(),
                    cell,
                    bevy::prelude::WorldAssetRoot(scene_handle),
                )).id();

                register_spawned(
                    &mut commands,
                    &mut history,
                    root_entity,
                    ent,
                    name,
                    cell,
                    tf,
                    SavedEntityKind::GltfMesh {
                        asset_id: *asset_id,
                        scene_index: *scene_index,
                    },
                );
            }

            EditorCommand::SpawnGeneratedRock { params, world_pos } => {
                let (cell, local_pos) = settings.space.from_world_pos(*world_pos);
                let label = match params.preset {
                    RockPreset::Boulder => "Boulder",
                    RockPreset::Cliff => "Cliff",
                    RockPreset::SharpRock => "SharpRock",
                    RockPreset::FlatSlab => "FlatSlab",
                };
                let name = format!("{label}_{}", params.seed);
                let tf = Transform::from_translation(local_pos);

                let ent = commands
                    .spawn((
                        Name::new(name.clone()),
                        LevelObject,
                        GeneratedRockTag(params.clone()),
                        Mesh3d(meshes.add(crate::engine::generators::generate_rock_mesh(params))),
                        MeshMaterial3d(materials.add(StandardMaterial {
                            base_color: Color::srgb(0.65, 0.63, 0.60),
                            perceptual_roughness: 0.92,
                            reflectance: 0.12,
                            ..default()
                        })),
                        tf,
                        Visibility::default(),
                        cell,
                    ))
                    .id();

                register_spawned(
                    &mut commands,
                    &mut history,
                    root_entity,
                    ent,
                    name,
                    cell,
                    tf,
                    SavedEntityKind::Rock(params.clone()),
                );
            }

            EditorCommand::SpawnCube { name, size, pos } => {
                let ent = Primitives::cube(&mut commands, &mut meshes, &mut materials, name, *size, *pos)
                    .insert((CellCoord::default(), PrimitiveKind::Cube { size: *size }))
                    .id();

                register_spawned(
                    &mut commands,
                    &mut history,
                    root_entity,
                    ent,
                    name.clone(),
                    CellCoord::default(),
                    Transform::from_translation(*pos),
                    SavedEntityKind::Cube { size: *size },
                );
            }

            EditorCommand::SpawnPlane { size } => {
                let ent = Primitives::plane(&mut commands, &mut meshes, &mut materials, *size)
                    .insert((CellCoord::default(), PrimitiveKind::Plane { size: *size }))
                    .id();

                register_spawned(
                    &mut commands,
                    &mut history,
                    root_entity,
                    ent,
                    "Ground".into(),
                    CellCoord::default(),
                    Transform::default(),
                    SavedEntityKind::Plane { size: *size },
                );
            }

            EditorCommand::ToggleVisibility(entity) => {
                let hide = !is_manually_hidden.contains(*entity);
                if hide {
                    commands.entity(*entity).insert(ManuallyHidden);
                } else {
                    commands.entity(*entity).remove::<ManuallyHidden>();
                }
                if let Ok(mut vis) = vis_q.get_mut(*entity) {
                    *vis = if hide { Visibility::Hidden } else { Visibility::Inherited };
                }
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

/// Единый хелпер: привязывает объект к корню сцены и записывает в историю Undo
#[allow(clippy::too_many_arguments)]
fn register_spawned(
    commands: &mut Commands,
    history: &mut EditorHistory,
    root: Entity,
    entity: Entity,
    name: String,
    cell: CellCoord,
    transform: Transform,
    kind: SavedEntityKind,
) {
    commands.entity(root).add_child(entity);
    history.push(UndoAction::Spawned(vec![EntitySnapshot {
        orig_entity: entity,
        name,
        cell,
        transform,
        hidden: false,
        kind,
        children: Vec::new(),
    }]));
}

pub fn capture_snapshot(entity: Entity , q: &Query<SnapshotQueryItem>) -> Option<EntitySnapshot> {
    let (
        name_o,
        tf,
        cell_o,
        hid_o,
        prim_o,
        rock_o,
        cave_o,
        chunk_o,
        ch_o,
        at_o,
        gltf_o,
    ) = q.get(entity).ok()?;

    let kind = match (prim_o, at_o, gltf_o, rock_o, cave_o, chunk_o) {
        (Some(PrimitiveKind::Cube { size }), ..) => {
            SavedEntityKind::Cube { size: *size }
        }
        (Some(PrimitiveKind::Plane { size }), ..) => {
            SavedEntityKind::Plane { size: *size }
        }
        (_, Some(a), ..) => SavedEntityKind::ObjMesh(a.0.clone()),
        (_, _, Some(gltf), ..) => {
            SavedEntityKind::GltfMesh {
                asset_id: gltf.asset_id,
                scene_index: gltf.scene_index,
            }
        }
        (_, _, _, Some(r), ..) => SavedEntityKind::Rock(r.0.clone()),
        (_, _, _, _, Some(c), _) => SavedEntityKind::Cave(c.clone()),
        (_, _, _, _, _, Some((tc, hm))) => SavedEntityKind::TerrainChunk {
            terrain_id: tc.terrain_id,
            coord: tc.coord,
            hm: hm.clone(),
        },
        _ => return None,
    };

    let children = ch_o
        .map(|list| list.iter().filter_map(|c| capture_snapshot(c, q)).collect())
        .unwrap_or_default();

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
