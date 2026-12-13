pub mod cut;
pub mod paint;
pub mod sculpt;
pub mod state;

pub use state::ActiveTerrain;
pub use cut::{TerrainCutAction, TerrainCutShape, TerrainCutTool};
pub use paint::TerrainPaintBrush;
use monu_engine::{
    settings::LevelSettings,
    terrain::TerrainChunk,
    world::ManuallyHidden,
};
use crate::camera::FlyCamera;
use big_space::prelude::CellCoord;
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
                    update_terrain_distance_culling,
                ),
            );
    }
}

fn update_terrain_distance_culling(
    settings: Res<LevelSettings>,
    cam_q: Query<(&Transform, &CellCoord), With<FlyCamera>>,
    mut chunks_q: Query<(&TerrainChunk, &mut Visibility, Has<ManuallyHidden>)>,
) {
    let Ok((cam_tf, cam_cell)) = cam_q.single() else {
        return;
    };

    let chunk_size = settings.space.cell_edge_length;
    let cam_wx = cam_cell.x as f32 * chunk_size + cam_tf.translation.x;
    let cam_wz = cam_cell.z as f32 * chunk_size + cam_tf.translation.z;
    let height_bonus = (cam_tf.translation.y.max(0.0) * 1.5).min(chunk_size * 6.0);

    let base_dist =
        (settings.space.streaming_radius.max(2) as f32 * chunk_size) + height_bonus;

    let show_dist_sq = base_dist * base_dist;
    let hide_dist = base_dist + chunk_size * 0.5;
    let hide_dist_sq = hide_dist * hide_dist;

    for (chunk, mut visibility, manually_hidden) in &mut chunks_q {
        if manually_hidden {
            *visibility = Visibility::Hidden;
            continue;
        }

        let half_chunk = chunk_size * 0.5;
        let chunk_wx = chunk.coord.x as f32 * chunk_size;
        let chunk_wz = chunk.coord.y as f32 * chunk_size;

        let dx = ((chunk_wx - cam_wx).abs() - half_chunk).max(0.0);
        let dz = ((chunk_wz - cam_wz).abs() - half_chunk).max(0.0);
        let distance_sq = dx * dx + dz * dz;

        let currently_visible = *visibility != Visibility::Hidden;
        let should_be_visible = if currently_visible {
            distance_sq <= hide_dist_sq
        } else {
            distance_sq <= show_dist_sq
        };

        *visibility = if should_be_visible {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
}
