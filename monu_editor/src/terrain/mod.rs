pub mod cut;
pub mod paint;
pub mod sculpt;
pub mod state;

pub use state::ActiveTerrain;
pub use cut::{TerrainCutAction, TerrainCutShape, TerrainCutTool};
pub use paint::TerrainPaintBrush;

use bevy::prelude::*;

pub struct TerrainToolsPlugin;

impl Plugin for TerrainToolsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<TerrainCutTool>()
            .init_resource::<TerrainPaintBrush>()
            .add_systems(
                Update,
                (
                    state::sync_active_terrain,
                    sculpt::update_terrain_sculpting,
                    cut::update_terrain_cut_tool,
                    paint::handle_terrain_paint_commands,
                    paint::update_terrain_painting,
                ),
            );
    }
}
