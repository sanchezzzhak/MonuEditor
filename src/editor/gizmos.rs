use crate::engine::settings::LevelSettings;
use crate::editor::camera::FlyCamera;

use bevy::gizmos::config::GizmoConfigGroup;
use bevy::prelude::*;
use big_space::prelude::CellCoord;

#[derive(Resource)]
pub struct GridShown;

#[derive(GizmoConfigGroup, Default, Debug, Reflect)]
pub struct EditorGizmos;

pub struct EditorGizmosPlugin;

impl Plugin for EditorGizmosPlugin {
    fn build(&self, app: &mut App) {
        app.init_gizmo_group::<EditorGizmos>()
            .insert_resource(GridShown)
            .add_systems(
                Last,
                draw_editor_grid.run_if(resource_exists::<GridShown>),
            );
    }
}

fn draw_editor_grid(
    mut gizmos: Gizmos<EditorGizmos>,
    settings: Res<LevelSettings>,
    camera_query: Query<&CellCoord, With<FlyCamera>>,
) {
    let chunk_size = settings.space.cell_edge_length;

    let origin_offset = if let Ok(camera_cell) = camera_query.single() {
        Vec3::new(
            -(camera_cell.x as f32) * chunk_size,
            -(camera_cell.y as f32) * chunk_size,
            -(camera_cell.z as f32) * chunk_size,
        )
    } else {
        Vec3::ZERO
    };

    let sea_level = origin_offset.y;
    let origin = Vec3::new(origin_offset.x, sea_level, origin_offset.z);

    gizmos.linestrip(
        [origin, origin + Vec3::X * 4.0],
        Color::srgb(0.9, 0.2, 0.2),
    );
    gizmos.linestrip(
        [origin, origin + Vec3::Y * 4.0],
        Color::srgb(0.2, 0.9, 0.2),
    );
    gizmos.linestrip(
        [origin, origin + Vec3::Z * 4.0],
        Color::srgb(0.2, 0.2, 0.9),
    );

    let [grid_x, grid_z] = settings.space.world_grid_size;
    let half_chunks_x = (grid_x as i32) / 2;
    let half_chunks_z = (grid_z as i32) / 2;

    let min_x = (-half_chunks_x as f32 - 0.5) * chunk_size;
    let max_x = ((grid_x as i32 - half_chunks_x) as f32 - 0.5) * chunk_size;
    let min_z = (-half_chunks_z as f32 - 0.5) * chunk_size;
    let max_z = ((grid_z as i32 - half_chunks_z) as f32 - 0.5) * chunk_size;

    let border_color = Color::srgb(1.0, 0.45, 0.1);

    let p1 = Vec3::new(origin_offset.x + min_x, sea_level, origin_offset.z + min_z);
    let p2 = Vec3::new(origin_offset.x + max_x, sea_level, origin_offset.z + min_z);
    let p3 = Vec3::new(origin_offset.x + max_x, sea_level, origin_offset.z + max_z);
    let p4 = Vec3::new(origin_offset.x + min_x, sea_level, origin_offset.z + max_z);

    gizmos.linestrip([p1, p2, p3, p4, p1], border_color);

    let chunk_color = Color::srgba(0.2, 0.7, 1.0, 0.45);

    for ix in 1..grid_x {
        let x = origin_offset.x + min_x + ix as f32 * chunk_size;

        gizmos.line(
            Vec3::new(x, sea_level, origin_offset.z + min_z),
            Vec3::new(x, sea_level, origin_offset.z + max_z),
            chunk_color,
        );
    }

    for iz in 1..grid_z {
        let z = origin_offset.z + min_z + iz as f32 * chunk_size;

        gizmos.line(
            Vec3::new(origin_offset.x + min_x, sea_level, z),
            Vec3::new(origin_offset.x + max_x, sea_level, z),
            chunk_color,
        );
    }
}
