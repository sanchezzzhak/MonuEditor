
use bevy::math::DVec3;
use bevy::picking::mesh_picking::ray_cast::{
    MeshRayCast,
    MeshRayCastSettings,
    RayCastVisibility,
};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use big_space::prelude::CellCoord;

use crate::engine::settings::LevelSettings;
use crate::engine::terrain::{TerrainChunk, TerrainHeightmap};
use crate::engine::core::world::{LevelObject, ManuallyHidden};

use crate::editor::camera::FlyCamera;
use crate::editor::gizmos::EditorGizmos;
use crate::editor::viewport::{
    ActiveViewportTool,
    ViewportInteraction,
};

pub struct ViewportCursorPlugin;

impl Plugin for ViewportCursorPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ViewportInteraction>()
            .add_systems(Update, update_3d_cursor_system);
    }
}

fn update_3d_cursor_system(
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    settings: Res<LevelSettings>,
    mut interaction: ResMut<ViewportInteraction>,
    window_q: Query<&Window, With<PrimaryWindow>>,
    cam_q: Query<
    (&Camera, &GlobalTransform, &CellCoord),
    With<FlyCamera>,
    >,
    chunks_q: Query<
    (&TerrainHeightmap, &GlobalTransform),
    Without<ManuallyHidden>,
    >,
    objects_q: Query<
    (),
    (
        With<LevelObject>,
        Without<TerrainChunk>,
        Without<ManuallyHidden>,
    ),
    >,
    mut ray_cast: MeshRayCast,
    mut gizmos: Gizmos<EditorGizmos>,
) {
    let Ok(window) = window_q.single() else {
        return;
    };

    let Ok((camera, cam_gtf, cam_cell)) = cam_q.single() else {
        return;
    };

    let chunk_size = settings.space.cell_edge_length;

    let cam_origin = DVec3::new(
        cam_cell.x as f64 * chunk_size as f64,
        cam_cell.y as f64 * chunk_size as f64,
        cam_cell.z as f64 * chunk_size as f64,
    );

    // Отрисовка 3D-курсора.
    if let Some(cursor_wp) = interaction.cursor_3d {
        let render_pos = (cursor_wp - cam_origin).as_vec3();
        let dist = cam_gtf.translation().distance(render_pos).max(2.0);
        let radius = (dist * 0.035).clamp(0.4, 8.0);

        gizmos.line(
            render_pos - Vec3::X * radius * 1.4,
            render_pos + Vec3::X * radius * 1.4,
            Color::srgb(1.0, 0.25, 0.25),
        );

        gizmos.line(
            render_pos - Vec3::Y * radius * 1.4,
            render_pos + Vec3::Y * radius * 1.4,
            Color::srgb(0.25, 1.0, 0.35),
        );

        gizmos.line(
            render_pos - Vec3::Z * radius * 1.4,
            render_pos + Vec3::Z * radius * 1.4,
            Color::srgb(0.3, 0.6, 1.0),
        );

        gizmos.circle(
            Isometry3d::new(
                render_pos,
                Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
            ),
            radius,
            Color::WHITE,
        );
    }

    if interaction.pointer_over_ui {
        return;
    }

    let shift = keys.pressed(KeyCode::ShiftLeft)
        || keys.pressed(KeyCode::ShiftRight);

    // Сброс курсора.
    if shift && keys.just_pressed(KeyCode::KeyC) {
        interaction.cursor_3d = None;
        return;
    }

    let place_by_shortcut =
        shift && mouse.just_pressed(MouseButton::Right);

    let place_by_tool =
        interaction.active_tool == ActiveViewportTool::Place3DCursor
        && mouse.just_pressed(MouseButton::Left);

    if !place_by_shortcut && !place_by_tool {
        return;
    }

    let Some(cursor_pos) = window.cursor_position() else {
        return;
    };

    let Ok(ray) = camera.viewport_to_world(cam_gtf, cursor_pos) else {
        return;
    };

    let mut best_hit: Option<Vec3> = None;
    let mut best_dist = f32::MAX;

    // Поиск пересечения с объектами сцены.
    let filter = |entity: Entity| objects_q.contains(entity);

    let cast_settings = MeshRayCastSettings::default()
        .with_filter(&filter)
        .with_visibility(RayCastVisibility::VisibleInView);

    if let Some((_, hit)) = ray_cast
        .cast_ray(ray, &cast_settings)
        .first()
    {
        best_dist = ray.origin.distance(hit.point);
        best_hit = Some(hit.point);
    }

    // Поиск пересечения с ландшафтом.
    for (heightmap, chunk_gtf) in &chunks_q {
        let chunk_pos = chunk_gtf.translation();

        if let Some(local_hit) = heightmap.raycast_local(
            ray.origin - chunk_pos,
            *ray.direction,
        ) {
            let world_hit = local_hit + chunk_pos;
            let distance = ray.origin.distance(world_hit);

            if distance < best_dist {
                best_dist = distance;
                best_hit = Some(world_hit);
            }
        }
    }

    // Резервная плоскость Y = 0.
    if best_hit.is_none() {
        let sea_y = -(cam_cell.y as f32) * chunk_size;

        if let Some(distance) = ray.intersect_plane(
            Vec3::Y * sea_y,
            InfinitePlane3d::new(Vec3::Y),
        ) {
            if distance >= 0.0 && distance < 50_000.0 {
                best_hit = Some(ray.get_point(distance));
            }
        }
    }

    if let Some(hit_pos) = best_hit {
        interaction.cursor_3d =
            Some(cam_origin + hit_pos.as_dvec3());
    }
}

