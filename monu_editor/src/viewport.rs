
use bevy::math::DVec3;
use bevy::prelude::*;

use crate::settings::LevelSettings;
use crate::CellCoord;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ActiveViewportTool {
    #[default]
    SelectAndTransform,
    TerrainSculpt,
    TerrainHoles,
    TerrainPaint,
    CaveSculpt,
    Place3DCursor,
}

/// Общее состояние инструментов, используемое редактором и системами Engine.
#[derive(Resource, Debug, Clone, Default)]
pub struct ViewportInteraction {
    pub active_tool: ActiveViewportTool,
    pub pointer_over_ui: bool,
    /// Мировая координата точки спавна новых объектов (3D Cursor).
    pub cursor_3d: Option<DVec3>,
}

impl ViewportInteraction {
    #[inline]
    pub fn is_tool_active(
        &self,
        tool: ActiveViewportTool,
        mouse: &ButtonInput<MouseButton>,
    ) -> bool {
        self.active_tool == tool
        && !self.pointer_over_ui
        && !mouse.pressed(MouseButton::Right)
    }

    pub fn resolve_spawn_pos(
        &self,
        settings: &LevelSettings,
        cam_tf: Transform,
        cam_cell: CellCoord,
        fallback_distance: f32,
    ) -> DVec3 {
        if let Some(cursor_wp) = self.cursor_3d {
            cursor_wp
        } else {
            let local = cam_tf.translation + *cam_tf.forward() * fallback_distance;
            settings.space.to_world_pos(cam_cell, local)
        }
    }
}
