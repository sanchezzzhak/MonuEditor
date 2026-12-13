
use bevy::prelude::*;

use crate::engine::terrain::{
    importer::BrushStamp,
    TerrainId,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerrainBrushMode {
    Raise,
    Lower,
    Smooth,
    Flatten,
}

#[derive(Resource, Debug, Clone)]
pub struct TerrainBrush {
    pub enabled: bool,
    pub mode: TerrainBrushMode,
    pub radius: f32,
    pub strength: f32,
    pub falloff: f32,
    pub target_height: f32,
    pub pointer_over_ui: bool,
    pub stamps: Vec<BrushStamp>,
    pub active_stamp: Option<usize>,
    pub stamp_rotation: f32,
}

impl Default for TerrainBrush {
    fn default() -> Self {
        Self {
            enabled: false,
            mode: TerrainBrushMode::Raise,
            radius: 35.0,
            strength: 20.0,
            falloff: 1.0,
            target_height: 0.0,
            pointer_over_ui: false,
            stamps: BrushStamp::builtin_presets(),
            active_stamp: None,
            stamp_rotation: 0.0,
        }
    }
}

impl TerrainBrush {
    #[inline]
    pub fn evaluate_falloff(&self, norm_dist: f32) -> f32 {
        let distance = norm_dist.clamp(0.0, 1.0);
        (0.5 * (1.0 + (distance * std::f32::consts::PI).cos()))
        .powf(self.falloff)
    }
}

/// Выбранный в редакторе ландшафт.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct ActiveTerrain {
    pub id: Option<TerrainId>,
}

impl ActiveTerrain {
    pub fn select(&mut self, id: TerrainId) {
        self.id = Some(id);
    }

    pub fn clear(&mut self) {
        self.id = None;
    }

    pub fn is_active(&self, id: TerrainId) -> bool {
        self.id == Some(id)
    }
}
