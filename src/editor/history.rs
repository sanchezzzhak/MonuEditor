
use bevy::prelude::*;
use std::collections::HashMap;

use crate::engine::terrain::TerrainHeightmap;

const MAX_HISTORY_STEPS: usize = 32;

#[derive(Message, Debug, Clone, Copy)]
pub enum HistoryCommand {
    Undo,
    Redo,
}

#[derive(Debug, Clone)]
pub enum UndoAction {
    TerrainHeights {
        label: String,
        before: HashMap<IVec2, Vec<f32>>,
        after: HashMap<IVec2, Vec<f32>>,
    },
    TerrainHoles {
        label: String,
        before: HashMap<IVec2, Vec<u8>>,
        after: HashMap<IVec2, Vec<u8>>,
    },
}

enum PendingTx {
    TerrainHeights {
        label: String,
        before: HashMap<IVec2, Vec<f32>>,
    },
    TerrainHoles {
        label: String,
        before: HashMap<IVec2, Vec<u8>>,
    },
}

#[derive(Resource, Default)]
pub struct EditorHistory {
    pub undo_stack: Vec<UndoAction>,
    pub redo_stack: Vec<UndoAction>,
    pending: Option<PendingTx>,
}

impl EditorHistory {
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
        label: impl Into<String>,
        chunks: impl IntoIterator<Item = (IVec2, &'a TerrainHeightmap)>,
    ) {
        if self.pending.is_some() {
            return;
        }

        let before = chunks
            .into_iter()
            .map(|(coord, heightmap)| (coord, heightmap.heights.clone()))
            .collect();

        self.pending = Some(PendingTx::TerrainHeights {
            label: label.into(),
            before,
        });
    }

    pub fn commit_heights<'a>(
        &mut self,
        chunks: impl IntoIterator<Item = (IVec2, &'a TerrainHeightmap)>,
    ) {
        let Some(PendingTx::TerrainHeights { label, before }) =
            self.pending.take()
            else {
                return;
            };

        let mut after = HashMap::new();
        let mut changed = false;

        for (coord, heightmap) in chunks {
            if before
                .get(&coord)
                .is_some_and(|old| *old != heightmap.heights)
            {
                changed = true;
            }

            after.insert(coord, heightmap.heights.clone());
        }

        if changed {
            self.push(UndoAction::TerrainHeights {
                label,
                before,
                after,
            });
        }
    }

    pub fn begin_holes<'a>(
        &mut self,
        label: impl Into<String>,
        chunks: impl IntoIterator<Item = (IVec2, &'a TerrainHeightmap)>,
    ) {
        if self.pending.is_some() {
            return;
        }

        let before = chunks
            .into_iter()
            .map(|(coord, heightmap)| (coord, heightmap.holes.clone()))
            .collect();

        self.pending = Some(PendingTx::TerrainHoles {
            label: label.into(),
            before,
        });
    }

    pub fn commit_holes<'a>(
        &mut self,
        chunks: impl IntoIterator<Item = (IVec2, &'a TerrainHeightmap)>,
    ) {
        let Some(PendingTx::TerrainHoles { label, before }) =
            self.pending.take()
            else {
                return;
            };

        let mut after = HashMap::new();
        let mut changed = false;

        for (coord, heightmap) in chunks {
            if before
                .get(&coord)
                .is_some_and(|old| *old != heightmap.holes)
            {
                changed = true;
            }

            after.insert(coord, heightmap.holes.clone());
        }

        if changed {
            self.push(UndoAction::TerrainHoles {
                label,
                before,
                after,
            });
        }
    }

    pub fn cancel_pending(&mut self) {
        self.pending = None;
    }
}

