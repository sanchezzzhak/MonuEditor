use bevy::math::DVec3;
use bevy::picking::mesh_picking::ray_cast::{
    MeshRayCast, MeshRayCastSettings, RayCastVisibility,
};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use monu_engine::camera::FlyCamera;
use monu_engine::gizmos::EditorGizmos;
use monu_engine::interaction::{
    ActiveViewportTool,
    ViewportInteraction,
};
use monu_engine::settings::LevelSettings;
use monu_engine::terrain::{TerrainChunk, TerrainHeightmap};
use monu_engine::world::{LevelObject, ManuallyHidden};
use monu_engine::CellCoord;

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

/// Единый контроллер активного инструмента, блокировок UI и 3D-курсора (как в Blender)
#[derive(Resource, Debug, Clone, Default)]
pub struct ViewportInteraction {
    pub active_tool: ActiveViewportTool,
    pub pointer_over_ui: bool,
    /// Мировая координата точки спавна новых объектов (3D Cursor)
    pub cursor_3d: Option<DVec3>,
}

impl ViewportInteraction {
    /// Возвращает true, только если выбран указанный инструмент, курсор над 3D-сценой и не зажата ПКМ полёта
    #[inline]
    pub fn is_tool_active(&self, tool: ActiveViewportTool, mouse: &ButtonInput<MouseButton>) -> bool {
        self.active_tool == tool && !self.pointer_over_ui && !mouse.pressed(MouseButton::Right)
    }

    /// Возвращает точку для спавна нового объекта: либо 3D-курсор, либо точку перед камерой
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

pub struct ViewportInteractionPlugin;

impl Plugin for ViewportInteractionPlugin {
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
    cam_q: Query<(&Camera, &GlobalTransform, &CellCoord), With<FlyCamera>>,
    chunks_q: Query<(&TerrainHeightmap, &GlobalTransform), Without<ManuallyHidden>>,
    objects_q: Query<(), (With<LevelObject>, Without<TerrainChunk>, Without<ManuallyHidden>)>,
    mut ray_cast: MeshRayCast,
    mut gizmos: Gizmos<EditorGizmos>,
) {
    let Ok(window) = window_q.single() else { return };
    let Ok((camera, cam_gtf, cam_cell)) = cam_q.single() else { return };

    let chunk_size = settings.space.cell_edge_length;
    let cam_origin = DVec3::new(
        cam_cell.x as f64 * chunk_size as f64,
        cam_cell.y as f64 * chunk_size as f64,
        cam_cell.z as f64 * chunk_size as f64,
    );

    // Отрисовка 3D-курсора (прицел Blender), если он установлен
    if let Some(cursor_wp) = interaction.cursor_3d {
        let render_pos = (cursor_wp - cam_origin).as_vec3();
        let dist = cam_gtf.translation().distance(render_pos).max(2.0);
        let r = (dist * 0.035).clamp(0.4, 8.0);

        // Красно-белый прицел 3D-курсора
        gizmos.linestrip(
            [render_pos - Vec3::X * r * 1.4, render_pos + Vec3::X * r * 1.4],
            Color::srgb(1.0, 0.25, 0.25),
        );
        gizmos.linestrip(
            [render_pos - Vec3::Y * r * 1.4, render_pos + Vec3::Y * r * 1.4],
            Color::srgb(0.25, 1.0, 0.35),
        );
        gizmos.linestrip(
            [render_pos - Vec3::Z * r * 1.4, render_pos + Vec3::Z * r * 1.4],
            Color::srgb(0.3, 0.6, 1.0),
        );
        gizmos.circle(
            Isometry3d::new(render_pos, Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
            r,
            Color::WHITE,
        );
    }

    if interaction.pointer_over_ui {
        return;
    }

    // Сброс 3D-курсора по Shift + C (как в Blender)
    let shift = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
    if shift && keys.just_pressed(KeyCode::KeyC) {
        interaction.cursor_3d = None;
        return;
    }

    // Установка 3D-курсора: Shift + ПКМ (в любом режиме) ИЛИ ЛКМ в режиме Place3DCursor
    let place_by_shortcut = shift && mouse.just_pressed(MouseButton::Right);
    let place_by_tool =
        interaction.active_tool == ActiveViewportTool::Place3DCursor && mouse.just_pressed(MouseButton::Left);

    if place_by_shortcut || place_by_tool {
        let Some(cursor_pos) = window.cursor_position() else { return };
        let Ok(ray) = camera.viewport_to_world(cam_gtf, cursor_pos) else { return };

        let mut best_hit: Option<Vec3> = None;
        let mut best_dist = f32::MAX;

        // Рейкаст по объектам сцены (скалам, кубам, пещерам)
        let filter = |entity: Entity| objects_q.contains(entity);
        let cast_settings = MeshRayCastSettings::default()
            .with_filter(&filter)
            .with_visibility(RayCastVisibility::VisibleInView);
        if let Some((_, hit)) = ray_cast.cast_ray(ray, &cast_settings).first() {
            best_dist = ray.origin.distance(hit.point);
            best_hit = Some(hit.point);
        }

        // Рейкаст по рельефу ландшафта
        for (hm, chunk_gtf) in &chunks_q {
            let cpos = chunk_gtf.translation();
            if let Some(local_hit) = hm.raycast_local(ray.origin - cpos, *ray.direction) {
                let world_hit = local_hit + cpos;
                let d = ray.origin.distance(world_hit);
                if d < best_dist {
                    best_dist = d;
                    best_hit = Some(world_hit);
                }
            }
        }

        // Фоллбэк: плоскость Y = 0
        if best_hit.is_none() {
            let sea_y = -(cam_cell.y as f32) * chunk_size;
            if let Some(t) = ray.intersect_plane(Vec3::Y * sea_y, InfinitePlane3d::new(Vec3::Y)) {
                if t >= 0.0 && t < 50_000.0 {
                    best_hit = Some(ray.get_point(t));
                }
            }
        }

        if let Some(hit_pos) = best_hit {
            interaction.cursor_3d = Some(cam_origin + hit_pos.as_dvec3());
        }
    }
}
