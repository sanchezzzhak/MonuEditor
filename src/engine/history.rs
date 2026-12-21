use crate::engine::generators::{CaveVolume, RockParams};
use crate::engine::terrain::{TerrainHeightmap, TerrainId};
use bevy::prelude::*;
use big_space::prelude::CellCoord;
use std::collections::{HashMap, HashSet};
use crate::engine::app::WorldGridRoot;
use crate::engine::generators::generate_rock_mesh;
use crate::engine::project::{GeneratedRockTag, PrimitiveKind, GltfAssetTag, ProjectPaths};
use crate::engine::terrain::{generator, DirtyChunk, NeighborHeights, TerrainChunk};
use crate::engine::world::{LevelObject, ManuallyHidden};
use crate::engine::assets::{AssetId, AssetRegistry};


const MAX_HISTORY_STEPS: usize = 32;

#[derive(Message, Debug, Clone, Copy)]
pub enum HistoryCommand {
    Undo,
    Redo,
}

#[derive(Debug, Clone)]
pub enum SavedEntityKind {
    Cube { size: Vec3 },
    Plane { size: f32 },
    Rock(RockParams),
    Cave(CaveVolume),
    TerrainChunk {
        terrain_id: crate::engine::terrain::TerrainId,
        coord: IVec2,
        hm: TerrainHeightmap,
    },
    ObjMesh(std::path::PathBuf),
    GltfMesh {
        asset_id: AssetId,
        scene_index: usize,
    },
}

#[derive(Debug, Clone)]
pub struct EntitySnapshot {
    pub orig_entity: Entity,
    pub name: String,
    pub cell: CellCoord,
    pub transform: Transform,
    pub hidden: bool,
    pub kind: SavedEntityKind,
    pub children: Vec<EntitySnapshot>,
}

#[derive(Debug, Clone)]
pub enum UndoAction {
    TerrainHeights {
        label: String,
        before: HashMap<(TerrainId, IVec2), Vec<f32>>,
        after: HashMap<(TerrainId, IVec2), Vec<f32>>,
    },
    TerrainHoles {
        label: String,
        before: HashMap<(TerrainId, IVec2), Vec<u8>>,
        after: HashMap<(TerrainId, IVec2), Vec<u8>>,
    },
    TerrainPaintWeights {
        label: String,
        before: HashMap<(TerrainId, IVec2), Vec<[u8; 4]>>,
        after: HashMap<(TerrainId, IVec2), Vec<[u8; 4]>>,
    },
    CaveDensity {
        entity: Entity,
        before: Vec<f32>,
        after: Vec<f32>,
    },
    Transforms {
        label: String,
        before: Vec<(Entity, CellCoord, Transform)>,
        after: Vec<(Entity, CellCoord, Transform)>,
    },
    Spawned(Vec<EntitySnapshot>),
    Deleted(Vec<EntitySnapshot>),
}

enum PendingTx {
    TerrainHeights {
        label: String,
        before: HashMap<(TerrainId, IVec2), Vec<f32>>,
    },
    TerrainHoles {
        label: String,
        before: HashMap<(TerrainId, IVec2), Vec<u8>>,
    },
    TerrainPaintWeights {
        label: String,
        before: HashMap<(TerrainId, IVec2), Vec<[u8; 4]>>,
    },
    Cave {
        entity: Entity,
        before: Vec<f32>,
    },
    Transforms {
        label: String,
        before: Vec<(Entity, CellCoord, Transform)>,
    },
}

#[derive(Resource, Default)]
pub struct EditorHistory {
    pub undo_stack: Vec<UndoAction>,
    pub redo_stack: Vec<UndoAction>,
    pending: Option<PendingTx>,
    pub entity_map: HashMap<Entity, Entity>,
}

impl EditorHistory {
    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn resolve(&self, mut e: Entity) -> Entity {
        while let Some(&next) = self.entity_map.get(&e) {
            if next == e {
                break;
            }
            e = next;
        }
        e
    }

    pub fn push(&mut self, action: UndoAction) {
        self.redo_stack.clear();
        if self.undo_stack.len() >= MAX_HISTORY_STEPS {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(action);
    }


    /// Добавляет чанк в текущую транзакцию высот.
    /// Снимок делается только при первом касании чанка.
    pub fn capture_height_chunk(
        &mut self,
        terrain_id: TerrainId,
        coord: IVec2,
        hm: &TerrainHeightmap,
    ) {
        if let Some(PendingTx::TerrainHeights { before, .. }) = &mut self.pending {
            before
                .entry((terrain_id, coord))
                .or_insert_with(|| hm.heights.clone());
        }
    }

    // --- Ландшафт (высоты) ---
    pub fn begin_heights<'a>(
        &mut self,
        terrain_id: TerrainId,
        label: impl Into<String>,
        chunks: impl IntoIterator<Item = (IVec2, &'a TerrainHeightmap)>,
    ) {
        if self.pending.is_some() {
            return;
        }
        let before = chunks
            .into_iter()
            .map(|(coord, hm)| ((terrain_id, coord), hm.heights.clone()))
            .collect();
        self.pending = Some(PendingTx::TerrainHeights {
            label: label.into(),
            before,
        });
    }

    pub fn commit_heights<'a>(
        &mut self,
        terrain_id: TerrainId,
        chunks: impl IntoIterator<Item = (IVec2, &'a TerrainHeightmap)>,
    ) {
        let Some(PendingTx::TerrainHeights { label, before }) = self.pending.take() else {
            return;
        };
        let mut after = HashMap::new();
        let mut changed = false;
        for (coord, hm) in chunks {
            let key = (terrain_id, coord);

            let Some(old) = before.get(&key) else {
                continue;
            };

            if *old != hm.heights {
                changed = true;
            }

            after.insert(key, hm.heights.clone());
        }
        if changed {
            self.push(UndoAction::TerrainHeights { label, before, after });
        }
    }

    // --- Ландшафт (вырезы) ---
    pub fn begin_holes<'a>(
        &mut self,
        terrain_id: TerrainId,
        label: impl Into<String>,
        chunks: impl IntoIterator<Item = (IVec2, &'a TerrainHeightmap)>,
    ) {
        if self.pending.is_some() {
            return;
        }
        let before = chunks
            .into_iter()
            .map(|(coord, hm)| ((terrain_id, coord), hm.holes.clone()))
            .collect();
        self.pending = Some(PendingTx::TerrainHoles {
            label: label.into(),
            before,
        });
    }

    pub fn commit_holes<'a>(
        &mut self,
        terrain_id: TerrainId,
        chunks: impl IntoIterator<Item = (IVec2, &'a TerrainHeightmap)>,
    ) {
        let Some(PendingTx::TerrainHoles { label, before }) = self.pending.take() else {
            return;
        };
        let mut after = HashMap::new();
        let mut changed = false;
        for (coord, hm) in chunks {
            let key = (terrain_id, coord);
            if before.get(&key).is_some_and(|old| *old != hm.holes) {
                changed = true;
            }
            after.insert(key, hm.holes.clone());
        }
        if changed {
            self.push(UndoAction::TerrainHoles { label, before, after });
        }
    }

    // --- Пещеры ---
    pub fn begin_cave(&mut self, entity: Entity, vol: &CaveVolume) {
        if self.pending.is_some() {
            return;
        }
        self.pending = Some(PendingTx::Cave {
            entity,
            before: vol.density.clone(),
        });
    }

    pub fn commit_cave(&mut self, entity: Entity, vol: &CaveVolume) {
        let Some(PendingTx::Cave { entity: e, before }) = self.pending.take() else {
            return;
        };
        if e == entity && before != vol.density {
            self.push(UndoAction::CaveDensity {
                entity,
                before,
                after: vol.density.clone(),
            });
        }
    }

    // --- Трансформации ---
    pub fn begin_transforms(
        &mut self,
        label: impl Into<String>,
        items: Vec<(Entity, CellCoord, Transform)>,
    ) {
        if self.pending.is_some() {
            return;
        }
        self.pending = Some(PendingTx::Transforms {
            label: label.into(),
            before: items,
        });
    }

    pub fn commit_transforms(&mut self, items: Vec<(Entity, CellCoord, Transform)>) {
        let Some(PendingTx::Transforms { label, before }) = self.pending.take() else {
            return;
        };
        if before != items {
            self.push(UndoAction::Transforms {
                label,
                before,
                after: items,
            });
        }
    }

    pub fn capture_layer_weights<'a>(
        &mut self,
        terrain_id: TerrainId,
        chunks: impl IntoIterator<Item = (IVec2, &'a TerrainHeightmap)>,
    ) {
        if let Some(PendingTx::TerrainPaintWeights { before, .. }) = &mut self.pending {
            for (coord, hm) in chunks {
                before
                    .entry((terrain_id, coord))
                    .or_insert_with(|| hm.layer_weights.clone());
            }
        }
    }

    // --- Ландшафт (покраска слоёв) ---
    pub fn begin_layer_weights<'a>(
        &mut self,
        terrain_id: TerrainId,
        label: impl Into<String>,
        chunks: impl IntoIterator<Item = (IVec2, &'a TerrainHeightmap)>,
    ) {
        if self.pending.is_some() {
            return;
        }

        let before = chunks
            .into_iter()
            .map(|(coord, hm)| ((terrain_id, coord), hm.layer_weights.clone()))
            .collect();

        self.pending = Some(PendingTx::TerrainPaintWeights {
            label: label.into(),
            before,
        });
    }

    // --- Ландшафт (покраска слоёв) ---
    pub fn commit_layer_weights<'a>(
        &mut self,
        terrain_id: TerrainId,
        chunks: impl IntoIterator<Item = (IVec2, &'a TerrainHeightmap)>,
    ) {
        let Some(PendingTx::TerrainPaintWeights { label, before }) = self.pending.take() else {
            return;
        };

        let mut after = HashMap::new();
        let mut changed = false;

        for (coord, hm) in chunks {
            let key = (terrain_id, coord);

            if let Some(old) = before.get(&key) {
                if *old != hm.layer_weights {
                    changed = true;
                }
                after.insert(key, hm.layer_weights.clone());
            }
        }

        if changed {
            self.push(UndoAction::TerrainPaintWeights {
                label,
                before,
                after,
            });
        }
    }
}


pub struct EditorHistoryPlugin;

impl Plugin for EditorHistoryPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<EditorHistory>()
            .add_message::<HistoryCommand>()
            .add_systems(Update, (history_hotkeys, handle_history_commands).chain());
    }
}

fn history_hotkeys(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut writer: MessageWriter<HistoryCommand>,
) {
    if mouse.pressed(MouseButton::Right) {
        return;
    }
    let ctrl = keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight);
    let shift = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);

    if ctrl && keys.just_pressed(KeyCode::KeyZ) {
        writer.write(if shift {
            HistoryCommand::Redo
        } else {
            HistoryCommand::Undo
        });
    } else if ctrl && keys.just_pressed(KeyCode::KeyY) {
        writer.write(HistoryCommand::Redo);
    }
}

fn handle_history_commands(
    mut commands: Commands,
    mut reader: MessageReader<HistoryCommand>,
    mut history: ResMut<EditorHistory>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    grid_root: Query<Entity, With<WorldGridRoot>>,
    mut chunks_q: Query<(Entity, &TerrainChunk, &mut TerrainHeightmap, &Mesh3d)>,
    mut caves_q: Query<(&mut CaveVolume, &Mesh3d)>,
    mut tf_q: Query<(&mut CellCoord, &mut Transform)>,
    asset_server: Res<AssetServer>,
    registry: Res<AssetRegistry>,
    project_paths: Res<ProjectPaths>,
) {
    let Ok(root_entity) = grid_root.single() else {
        return;
    };

    for cmd in reader.read() {
        let is_undo = matches!(cmd, HistoryCommand::Undo);
        let action_opt = if is_undo {
            history.undo_stack.pop()
        } else {
            history.redo_stack.pop()
        };
        let Some(action) = action_opt else {
            continue;
        };

        match &action {

            UndoAction::TerrainPaintWeights { before, after, .. } => {
                let target = if is_undo { before } else { after };
                let terrain_id = target.keys().next().map(|(id, _)| *id);
                let mut changed = HashSet::new();

                for (ent, chunk, mut hm, _) in &mut chunks_q {
                    if let Some(weights) = target.get(&(chunk.terrain_id, chunk.coord)) {
                        hm.layer_weights.clone_from(weights);
                        changed.insert(chunk.coord);
                        commands.entity(ent).insert(DirtyChunk);
                    }
                }

                let snap: Vec<_> = chunks_q
                    .iter()
                    .filter(|(_, c, _, _)| Some(c.terrain_id) == terrain_id)
                    .map(|(_, c, hm, m)| (c.coord, &*hm, m.0.clone()))
                    .collect();

                generator::rebuild_meshes_seamless(&changed, &snap, &mut meshes);
            }

            UndoAction::TerrainHeights { before, after, .. } => {
                let target = if is_undo { before } else { after };
                let terrain_id = target.keys().next().map(|(id, _)| *id);
                let mut changed = HashSet::new();
                for (ent, chunk, mut hm, _) in &mut chunks_q {
                    if let Some(h) = target.get(&(chunk.terrain_id, chunk.coord)) {
                        if hm.heights.len() == h.len() {
                            hm.heights.copy_from_slice(h);
                            changed.insert(chunk.coord);
                            commands.entity(ent).insert(DirtyChunk);
                        }
                    }
                }
                let snap: Vec<_> = chunks_q
                    .iter()
                    .filter(|(_, c, _, _)| Some(c.terrain_id) == terrain_id)
                    .map(|(_, c, hm, m)| (c.coord, &*hm, m.0.clone()))
                    .collect();
                generator::rebuild_meshes_seamless(&changed, &snap, &mut meshes);
            }

            UndoAction::TerrainHoles { before, after, .. } => {
                let target = if is_undo { before } else { after };
                let terrain_id = target.keys().next().map(|(id, _)| *id);
                let mut changed = HashSet::new();
                for (ent, chunk, mut hm, _) in &mut chunks_q {
                    if let Some(holes) = target.get(&(chunk.terrain_id, chunk.coord)) {
                        if hm.holes.len() == holes.len() {
                            hm.holes.copy_from_slice(holes);
                            changed.insert(chunk.coord);
                            commands.entity(ent).insert(DirtyChunk);
                        }
                    }
                }
                let snap: Vec<_> = chunks_q
                    .iter()
                    .filter(|(_, c, _, _)| Some(c.terrain_id) == terrain_id)
                    .map(|(_, c, hm, m)| (c.coord, &*hm, m.0.clone()))
                    .collect();
                generator::rebuild_meshes_seamless(&changed, &snap, &mut meshes);
            }

            UndoAction::CaveDensity { entity, before, after } => {
                let target = if is_undo { before } else { after };
                let ent = history.resolve(*entity);
                if let Ok((mut vol, mesh_h)) = caves_q.get_mut(ent) {
                    if vol.density.len() == target.len() {
                        vol.density.copy_from_slice(target);
                        if let Some(mut m) = meshes.get_mut(&mesh_h.0) {
                            *m = vol.build_mesh();
                        }
                    }
                }
            }

            UndoAction::Transforms { before, after, .. } => {
                let target = if is_undo { before } else { after };
                for (orig_ent, b_cell, b_tf) in target {
                    let ent = history.resolve(*orig_ent);
                    if let Ok((mut cell, mut tf)) = tf_q.get_mut(ent) {
                        *cell = *b_cell;
                        *tf = *b_tf;
                    }
                }
            }

            UndoAction::Spawned(snaps) => {
                if is_undo {
                    despawn_snapshots(&mut commands, &history, snaps);
                } else {
                    respawn_snapshots(
                        &mut commands,
                        &mut meshes,
                        &mut materials,
                        &mut history,
                        root_entity,
                        snaps,
                        &asset_server,
                        &registry,
                        &project_paths,
                    );
                }
            }

            UndoAction::Deleted(snaps) => {
                if is_undo {
                    respawn_snapshots(
                        &mut commands,
                        &mut meshes,
                        &mut materials,
                        &mut history,
                        root_entity,
                        snaps,
                        &asset_server,
                        &registry,
                        &project_paths,
                    );
                } else {
                    despawn_snapshots(&mut commands, &history, snaps);
                }
            }
        }

        if is_undo {
            history.redo_stack.push(action);
        } else {
            history.undo_stack.push(action);
        }
    }
}

fn despawn_snapshots(commands: &mut Commands, history: &EditorHistory, snaps: &[EntitySnapshot]) {
    for snap in snaps {
        let ent = history.resolve(snap.orig_entity);
        if let Ok(mut ec) = commands.get_entity(ent) {
            ec.despawn();
        }
    }
}

fn respawn_snapshots(
    commands: &mut Commands,
    meshes: &mut ResMut<Assets<Mesh>>,
    materials: &mut ResMut<Assets<StandardMaterial>>,
    history: &mut EditorHistory,
    parent: Entity,
    snaps: &[EntitySnapshot],
    asset_server: &AssetServer,
    registry: &AssetRegistry,
    project_paths: &ProjectPaths,
) {
    for snap in snaps {
        let new_ent = spawn_one_snapshot(
            commands,
            meshes,
            materials,
            parent,
            snap,
            asset_server,
            registry,
            project_paths,
        );

        history.entity_map.insert(snap.orig_entity, new_ent);

        respawn_snapshots(
            commands,
            meshes,
            materials,
            history,
            new_ent,
            &snap.children,
            asset_server,
            registry,
            project_paths,
        );
    }
}

fn spawn_one_snapshot(
    commands: &mut Commands,
    meshes: &mut ResMut<Assets<Mesh>>,
    materials: &mut ResMut<Assets<StandardMaterial>>,
    parent: Entity,
    snap: &EntitySnapshot,
    asset_server: &AssetServer,
    registry: &AssetRegistry,
    project_paths: &ProjectPaths,
) -> Entity {
    let vis = if snap.hidden { Visibility::Hidden } else { Visibility::default() };
    let mut ec = commands.spawn((
        Name::new(snap.name.clone()),
        LevelObject,
        snap.transform,
        vis,
        snap.cell,
    ));
    if snap.hidden {
        ec.insert(ManuallyHidden);
    }

    match &snap.kind {
        SavedEntityKind::GltfMesh {
            asset_id,
            scene_index,
        } => {
            if let Some(path) = registry.resolve(
                &project_paths.content_dir,
                *asset_id,
            ) {
                let scene_handle = asset_server
                    .load_builder()
                    .override_unapproved()
                    .load(
                        bevy::gltf::GltfAssetLabel::Scene(*scene_index)
                        .from_asset(path)
                    );

                ec.insert((
                    GltfAssetTag {
                        asset_id: *asset_id,
                        scene_index: *scene_index,
                    },
                    bevy::prelude::WorldAssetRoot(scene_handle),
                ));
            } else {
                error!("Не удалось восстановить GLB: AssetId {:?}", asset_id);
            }
        }
        SavedEntityKind::ObjMesh(path) => {
            if let Ok(raw_mesh) = crate::engine::obj_loader::load_obj_mesh(path) {
                let mesh = meshes.add(raw_mesh);
                let mat = materials.add(StandardMaterial {
                    base_color: Color::srgb(0.75, 0.75, 0.78),
                    perceptual_roughness: 0.85,
                    ..default()
                });
                ec.insert((crate::engine::project::ObjAssetTag(path.clone()), Mesh3d(mesh), MeshMaterial3d(mat)));
            }
        }
        SavedEntityKind::Cube { size } => {
            let mesh = meshes.add(Cuboid::from_size(*size));
            let mat = materials.add(Color::srgb(0.55, 0.55, 0.6));
            ec.insert((PrimitiveKind::Cube { size: *size }, Mesh3d(mesh), MeshMaterial3d(mat)));
        }
        SavedEntityKind::Plane { size } => {
            let mesh = meshes.add(Plane3d::default().mesh().size(*size, *size));
            let mat = materials.add(Color::srgb(0.2, 0.2, 0.22));
            ec.insert((PrimitiveKind::Plane { size: *size }, Mesh3d(mesh), MeshMaterial3d(mat)));
        }
        SavedEntityKind::Rock(params) => {
            let mesh = meshes.add(generate_rock_mesh(params));
            let mat = materials.add(StandardMaterial {
                base_color: Color::srgb(0.65, 0.63, 0.60),
                perceptual_roughness: 0.92,
                reflectance: 0.12,
                ..default()
            });
            ec.insert((GeneratedRockTag(params.clone()), Mesh3d(mesh), MeshMaterial3d(mat)));
        }
        SavedEntityKind::Cave(vol) => {
            let mesh = meshes.add(vol.build_mesh());
            let mat = materials.add(StandardMaterial {
                base_color: Color::WHITE,
                perceptual_roughness: 0.92,
                reflectance: 0.08,
                double_sided: true,
                cull_mode: None,
                ..default()
            });
            ec.insert((vol.clone(), Mesh3d(mesh), MeshMaterial3d(mat)));
        }
        SavedEntityKind::TerrainChunk {
            terrain_id,
            coord,
            hm,
        } => {
            let mesh = meshes.add(hm.build_mesh(&NeighborHeights::default()));
            let mat = materials.add(StandardMaterial {
                base_color: Color::WHITE,
                perceptual_roughness: 0.9,
                reflectance: 0.1,
                ..default()
            });

            ec.insert((
                TerrainChunk {
                    terrain_id: *terrain_id,
                    coord: *coord,
                },
                hm.clone(),
                DirtyChunk,
                Mesh3d(mesh),
                MeshMaterial3d(mat),
            ));
        }
    }

    let id = ec.id();
    commands.entity(parent).add_child(id);
    id
}
