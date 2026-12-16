
use bevy::prelude::*;
use big_space::prelude::CellCoord;
use std::collections::{HashMap, HashSet};
use crate::engine::scene::SceneDirtyState;
use crate::engine::terrain::{
    generator,
    DirtyChunk,
    TerrainChunk,
    TerrainHeightmap,
    TerrainId,
};

const MAX_HISTORY_STEPS: usize = 32;

#[derive(Message, Debug, Clone, Copy)]
pub enum HistoryCommand {
    Undo,
    Redo,
}

#[derive(Debug, Clone)]
pub enum UndoAction {
    TerrainHeights {
        terrain_id: TerrainId,
        label: String,
        before: HashMap<IVec2, Vec<f32>>,
        after: HashMap<IVec2, Vec<f32>>,
    },
    TerrainHoles {
        terrain_id: TerrainId,
        label: String,
        before: HashMap<IVec2, Vec<u8>>,
        after: HashMap<IVec2, Vec<u8>>,
    },
    Transforms {
        label: String,
        before: Vec<(Entity, Option<CellCoord>, Transform)>,
        after: Vec<(Entity, Option<CellCoord>, Transform)>,
    },
}

enum PendingTx {
    TerrainHeights {
        terrain_id: TerrainId,
        label: String,
        before: HashMap<IVec2, Vec<f32>>,
    },
    TerrainHoles {
        terrain_id: TerrainId,
        label: String,
        before: HashMap<IVec2, Vec<u8>>,
    },
    Transforms {
        label: String,
        before: Vec<(Entity, Option<CellCoord>, Transform)>,
    },
}

#[derive(Resource, Default)]
pub struct EditorHistory {
    pub undo_stack: Vec<UndoAction>,
    pub redo_stack: Vec<UndoAction>,
    pending: Option<PendingTx>,
}

impl EditorHistory {
    pub fn has_pending(&self) -> bool {
        self.pending.is_some()
    }

    pub fn has_pending_heights(&self) -> bool {
        matches!(
            &self.pending,
            Some(PendingTx::TerrainHeights { .. })
        )
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn push(&mut self, action: UndoAction) {
        self.redo_stack.clear();

        if self.undo_stack.len() >= MAX_HISTORY_STEPS {
            self.undo_stack.remove(0);
        }

        self.undo_stack.push(action);
    }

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
            .map(|(coord, hm)| (coord, hm.heights.clone()))
            .collect();

        self.pending = Some(PendingTx::TerrainHeights {
            terrain_id,
            label: label.into(),
            before,
        });
    }

    pub fn commit_heights<'a>(
        &mut self,
        terrain_id: TerrainId,
        chunks: impl IntoIterator<Item = (IVec2, &'a TerrainHeightmap)>,
    ) -> bool {
        if !matches!(
            &self.pending,
            Some(PendingTx::TerrainHeights {
                terrain_id: pending_id,
                ..
            }) if *pending_id == terrain_id
        ) {
            return false;
        }

        let Some(PendingTx::TerrainHeights {
            terrain_id,
            label,
            before,
        }) = self.pending.take()
            else {
                return false;
            };

        let mut after = HashMap::new();
        let mut changed = false;

        for (coord, hm) in chunks {
            if before
                .get(&coord)
                .is_some_and(|old| *old != hm.heights)
            {
                changed = true;
            }

            after.insert(coord, hm.heights.clone());
        }

        if changed {
            self.push(UndoAction::TerrainHeights {
                terrain_id,
                label,
                before,
                after,
            });
        }

        changed
    }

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
            .map(|(coord, hm)| (coord, hm.holes.clone()))
            .collect();

        self.pending = Some(PendingTx::TerrainHoles {
            terrain_id,
            label: label.into(),
            before,
        });
    }

    pub fn commit_holes<'a>(
        &mut self,
        terrain_id: TerrainId,
        chunks: impl IntoIterator<Item = (IVec2, &'a TerrainHeightmap)>,
    ) -> bool {
        if !matches!(
            &self.pending,
            Some(PendingTx::TerrainHoles {
                terrain_id: pending_id,
                ..
            }) if *pending_id == terrain_id
        ) {
            return false;
        }

        let Some(PendingTx::TerrainHoles {
            terrain_id: pending_id,
            label,
            before,
        }) = self.pending.take()
            else {
                return false;
            };

        let mut after = HashMap::new();
        let mut changed = false;

        for (coord, hm) in chunks {
            if before
                .get(&coord)
                .is_some_and(|old| *old != hm.holes)
            {
                changed = true;
            }

            after.insert(coord, hm.holes.clone());
        }

        if changed {
            self.push(UndoAction::TerrainHoles {
                terrain_id: pending_id,
                label,
                before,
                after,
            });
        }

        changed
    }

    pub fn begin_transforms(
        &mut self,
        label: impl Into<String>,
        items: Vec<(Entity, Option<CellCoord>, Transform)>,
    ) {
        if self.pending.is_some() {
            return;
        }

        self.pending = Some(PendingTx::Transforms {
            label: label.into(),
            before: items,
        });
    }

    pub fn commit_transforms(
        &mut self,
        items: Vec<(Entity, Option<CellCoord>, Transform)>,
    ) -> bool {
        if !matches!(&self.pending, Some(PendingTx::Transforms { .. })) {
            return false;
        }

        let Some(PendingTx::Transforms { label, before }) =
            self.pending.take()
            else {
                return false;
            };

        if before == items {
            return false;
        }

        self.push(UndoAction::Transforms {
            label,
            before,
            after: items,
        });

        true
    }

    pub fn cancel_pending(&mut self) {
        self.pending = None;
    }
}

// -----------------------------------------------------------------------------
// Plugin
// -----------------------------------------------------------------------------

pub struct EditorHistoryPlugin;

impl Plugin for EditorHistoryPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<EditorHistory>()
            .add_message::<HistoryCommand>()
            .add_systems(
                Update,
                (history_hotkeys, handle_history_commands).chain(),
            );
    }
}

// -----------------------------------------------------------------------------
// Hotkeys
// -----------------------------------------------------------------------------

fn history_hotkeys(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut writer: MessageWriter<HistoryCommand>,
) {
    if mouse.pressed(MouseButton::Right) {
        return;
    }

    let ctrl = keys.pressed(KeyCode::ControlLeft)
        || keys.pressed(KeyCode::ControlRight);

    let shift = keys.pressed(KeyCode::ShiftLeft)
        || keys.pressed(KeyCode::ShiftRight);

    if !ctrl {
        return;
    }

    if keys.just_pressed(KeyCode::KeyZ) {
        writer.write(if shift {
            HistoryCommand::Redo
        } else {
            HistoryCommand::Undo
        });
    } else if keys.just_pressed(KeyCode::KeyY) {
        writer.write(HistoryCommand::Redo);
    }
}

// -----------------------------------------------------------------------------
// Undo / Redo
// -----------------------------------------------------------------------------

fn handle_history_commands(
    mut commands: Commands,
    mut reader: MessageReader<HistoryCommand>,
    mut history: ResMut<EditorHistory>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut dirty_state: ResMut<SceneDirtyState>,
    mut terrain_q: Query<(Entity, &TerrainChunk, &mut TerrainHeightmap, &Mesh3d)>,
    mut transforms_q: Query<(&mut Transform, Option<&mut CellCoord>)>,
) {
    for command in reader.read() {
        let is_undo = matches!(command, HistoryCommand::Undo);

        let action = if is_undo {
            history.undo_stack.pop()
        } else {
            history.redo_stack.pop()
        };

        let Some(action) = action else {
            continue;
        };

        let mut scene_changed = false;

        match &action {
            UndoAction::TerrainHeights {
                terrain_id,
                before,
                after,
                ..
            } => {
                let target = if is_undo { before } else { after };
                let mut changed = HashSet::new();

                for (entity, chunk, mut heightmap, _) in &mut terrain_q {
                    if chunk.terrain_id != *terrain_id {
                        continue;
                    }

                    if let Some(values) = target.get(&chunk.coord) {
                        if heightmap.heights.len() != values.len() {
                            continue;
                        }

                        heightmap.heights.copy_from_slice(values);
                        changed.insert(chunk.coord);
                        commands.entity(entity).insert(DirtyChunk);
                        scene_changed = true;
                    }
                }

                rebuild_changed_terrain(*terrain_id, &changed, &terrain_q, &mut meshes);
            }

            UndoAction::TerrainHoles {
                terrain_id,
                before,
                after,
                ..
            } => {
                let target = if is_undo { before } else { after };
                let mut changed = HashSet::new();

                for (entity, chunk, mut heightmap, _) in &mut terrain_q {
                    if chunk.terrain_id != *terrain_id {
                        continue;
                    }

                    if let Some(values) = target.get(&chunk.coord) {
                        if heightmap.holes.len() != values.len() {
                            continue;
                        }

                        heightmap.holes.copy_from_slice(values);
                        changed.insert(chunk.coord);
                        commands.entity(entity).insert(DirtyChunk);
                        scene_changed = true;
                    }
                }

                rebuild_changed_terrain(
                    *terrain_id,
                    &changed,
                    &terrain_q,
                    &mut meshes,
                );
            }

            UndoAction::Transforms {
                before,
                after,
                ..
            } => {
                let target = if is_undo { before } else { after };

                for (entity, cell, transform) in target {
                    if let Ok((mut current_transform, mut current_cell)) =
                        transforms_q.get_mut(*entity)
                    {
                        *current_transform = *transform;

                        match (cell, current_cell.as_deref_mut()) {
                            (Some(saved), Some(current)) => {
                                *current = *saved;
                            }
                            (Some(saved), None) => {
                                commands.entity(*entity).insert(*saved);
                            }
                            (None, Some(_)) => {
                                commands.entity(*entity).remove::<CellCoord>();
                            }
                            (None, None) => {}
                        }

                        scene_changed = true;
                    }
                }
            }
        }

        if scene_changed {
            dirty_state.mark_dirty();
        }

        if is_undo {
            history.redo_stack.push(action);
        } else {
            history.undo_stack.push(action);
        }
    }
}


fn rebuild_changed_terrain(
    terrain_id: TerrainId,
    changed: &HashSet<IVec2>,
    terrain_q: &Query<(
        Entity,
        &TerrainChunk,
        &mut TerrainHeightmap,
        &Mesh3d,
    )>,
    meshes: &mut Assets<Mesh>,
) {
    if changed.is_empty() {
        return;
    }

    let snapshot: Vec<_> = terrain_q
        .iter()
        .filter(|(_, chunk, _, _)| chunk.terrain_id == terrain_id)
        .map(|(_, chunk, heightmap, mesh)| {
            (
                chunk.coord,
                &*heightmap,
                mesh.0.clone(),
            )
        })
        .collect();

    generator::rebuild_meshes_seamless(
        changed,
        &snapshot,
        meshes,
    );
}

