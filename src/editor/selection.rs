
use bevy::camera::primitives::Aabb;
use bevy::input::mouse::AccumulatedMouseScroll;
use bevy::picking::mesh_picking::ray_cast::{
    MeshRayCast, MeshRayCastSettings, RayCastVisibility,
};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use big_space::prelude::CellCoord;

use crate::engine::scene::SceneDirtyState;
use crate::engine::core::world::{LevelObject, ManuallyHidden};
use crate::engine::settings::LevelSettings;
use crate::engine::terrain::TerrainChunk;
use crate::editor::camera::FlyCamera;
use crate::editor::gizmos::EditorGizmos;
use crate::editor::history::EditorHistory;
use crate::editor::viewport::{ActiveViewportTool, ViewportInteraction};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GizmoMode {
    #[default]
    Select,
    Translate,
    Rotate,
    Scale,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GizmoAxis {
    #[default]
    None,
    X,
    Y,
    Z,
    All,
}

#[derive(Debug, Clone)]
pub(crate) struct ActiveDrag {
    pub axis: GizmoAxis,
    pub start_hit_world: Vec3,
    pub initial_states: Vec<(Entity, Vec3, Quat, Vec3)>,
}

#[derive(Resource, Debug, Clone, Default)]
pub struct EditorSelection {
    pub entities: Vec<Entity>,
    pub primary: Option<Entity>,
    pub gizmo_mode: GizmoMode,
    pub box_select: Option<(Vec2, Vec2)>,
    pub(crate) active_drag: Option<ActiveDrag>,
}

impl EditorSelection {
    pub fn is_selected(&self, entity: Entity) -> bool {
        self.entities.contains(&entity)
    }

    pub fn select_single(&mut self, entity: Entity) {
        self.entities.clear();
        self.entities.push(entity);
        self.primary = Some(entity);
    }

    pub fn toggle_select(&mut self, entity: Entity) {
        if let Some(index) = self.entities.iter().position(|&e| e == entity) {
            self.entities.remove(index);

            if self.primary == Some(entity) {
                self.primary = self.entities.last().copied();
            }
        } else {
            self.entities.push(entity);
            self.primary = Some(entity);
        }
    }

    pub fn clear(&mut self) {
        self.entities.clear();
        self.primary = None;
        self.active_drag = None;
        self.box_select = None;
    }

    pub fn is_dragging(&self) -> bool {
        self.active_drag.is_some() || self.box_select.is_some()
    }
}

pub struct EditorSelectionPlugin;

impl Plugin for EditorSelectionPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<EditorSelection>().add_systems(
            Update,
            (
                handle_gizmo_hotkeys,
                update_viewport_selection_and_gizmo,
                cleanup_despawned_selection,
            ),
        );
    }
}

fn cleanup_despawned_selection(
    mut selection: ResMut<EditorSelection>,
    valid_q: Query<(), With<LevelObject>>,
) {
    selection.entities.retain(|&entity| valid_q.contains(entity));

    if let Some(primary) = selection.primary {
        if !valid_q.contains(primary) {
            selection.primary = selection.entities.last().copied();
        }
    }
}

fn handle_gizmo_hotkeys(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut selection: ResMut<EditorSelection>,
) {
    if mouse.pressed(MouseButton::Right) || selection.is_dragging() {
        return;
    }

    if keys.just_pressed(KeyCode::KeyQ) {
        selection.gizmo_mode = GizmoMode::Select;
    } else if keys.just_pressed(KeyCode::KeyW) {
        selection.gizmo_mode = GizmoMode::Translate;
    } else if keys.just_pressed(KeyCode::KeyE) {
        selection.gizmo_mode = GizmoMode::Rotate;
    } else if keys.just_pressed(KeyCode::KeyR) {
        selection.gizmo_mode = GizmoMode::Scale;
    } else if keys.just_pressed(KeyCode::Escape) {
        selection.clear();
    }
}

fn update_viewport_selection_and_gizmo(
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    scroll: Res<AccumulatedMouseScroll>,
    interaction: Res<ViewportInteraction>,
    settings: Res<LevelSettings>,
    mut history: ResMut<EditorHistory>,
    mut selection: ResMut<EditorSelection>,
    window_q: Query<&Window, With<PrimaryWindow>>,
    cam_q: Query<(&Camera, &GlobalTransform), With<FlyCamera>>,
    mut objects_q: Query<
    (
        Entity,
        &mut Transform,
        &GlobalTransform,
        Option<&mut CellCoord>,
        Option<&Aabb>,
    ),
    (
        With<LevelObject>,
        Without<TerrainChunk>,
        Without<ManuallyHidden>,
    ),
    >,
    mut ray_cast: MeshRayCast,
    mut gizmos: Gizmos<EditorGizmos>,
    mut dirty_state: ResMut<SceneDirtyState>,
) {
    let Ok(window) = window_q.single() else {
        return;
    };

    let Ok((camera, cam_gtf)) = cam_q.single() else {
        return;
    };

    // Подсветка выделенных объектов.
    for &entity in &selection.entities {
        if let Ok((_, _, global_tf, _, aabb_opt)) = objects_q.get(entity) {
            let color = if selection.primary == Some(entity) {
                Color::srgb(1.0, 0.65, 0.1)
            } else {
                Color::srgb(0.25, 0.85, 1.0)
            };

            let (scale, rotation, translation) =
                global_tf.to_scale_rotation_translation();

            let (center, half_extents) = if let Some(aabb) = aabb_opt {
                (
                    Vec3::from(aabb.center),
                    Vec3::from(aabb.half_extents),
                )
            } else {
                (Vec3::ZERO, Vec3::splat(0.5))
            };

            let box_transform = Transform {
                translation: translation + rotation * (center * scale),
                rotation,
                scale: half_extents * 2.0 * scale * 1.02,
            };

            gizmos.cube(box_transform, color);
        }
    }

    let pivot_render = selection
        .primary
        .and_then(|entity| objects_q.get(entity).ok())
        .map(|(_, _, global_tf, _, _)| global_tf.translation());

    let cursor_pos = window.cursor_position();

    let cursor_ray =
        cursor_pos.and_then(|pos| camera.viewport_to_world(cam_gtf, pos).ok());

    // Рисование и выбор осей гизмо.
    let mut hovered_axis = GizmoAxis::None;

    if selection.gizmo_mode != GizmoMode::Select {
        if let Some(pivot) = pivot_render {
            let camera_distance = cam_gtf.translation().distance(pivot).max(1.0);
            let gizmo_scale = camera_distance * 0.14;

            if let Some(ray) = cursor_ray {
                hovered_axis =
                    pick_gizmo_axis(ray, pivot, gizmo_scale, selection.gizmo_mode);
            }

            let active_axis = selection
                .active_drag
                .as_ref()
                .map(|drag| drag.axis)
                .unwrap_or(hovered_axis);

            draw_transform_gizmo(
                &mut gizmos,
                pivot,
                gizmo_scale,
                selection.gizmo_mode,
                active_axis,
            );

            // Вращение колёсиком мыши.
            if selection.gizmo_mode == GizmoMode::Rotate
                && hovered_axis != GizmoAxis::None
                && scroll.delta.y.abs() > 0.0
                && !interaction.pointer_over_ui
            {
                let before =
                    snapshot_selected_transforms(&selection.entities, &objects_q);

                history.begin_transforms("Rotate Objects", before);

                let axis = axis_vector(hovered_axis);
                let angle = (scroll.delta.y * 5.0).to_radians();
                let rotation_delta = Quat::from_axis_angle(axis, angle);

                for &entity in &selection.entities {
                    if let Ok((_, mut transform, _, _, _)) =
                        objects_q.get_mut(entity)
                    {
                        transform.rotation = rotation_delta * transform.rotation;
                    }
                }

                let after =
                    snapshot_selected_transforms(&selection.entities, &objects_q);

                if history.commit_transforms(after) {
                    dirty_state.mark_dirty();
                }
            }
        }
    }

    // Активное перетаскивание гизмо.
    if let Some(drag) = selection.active_drag.clone() {
        if !mouse.pressed(MouseButton::Left) {
            selection.active_drag = None;

            let after =
                snapshot_selected_transforms(&selection.entities, &objects_q);

            if history.commit_transforms(after) {
                dirty_state.mark_dirty();
            }

            return;
        }

        if let (Some(ray), Some(pivot)) = (cursor_ray, pivot_render) {
            apply_gizmo_drag(
                ray,
                pivot,
                &drag,
                selection.gizmo_mode,
                &settings,
                &mut objects_q,
            );
        }

        return;
    }

    // Рамочное выделение.
    if let Some((start_pos, _)) = selection.box_select {
        if let Some(current_pos) = cursor_pos {
            selection.box_select = Some((start_pos, current_pos));
        }

        if !mouse.pressed(MouseButton::Left) {
            if let Some((p0, p1)) = selection.box_select.take() {
                let min = p0.min(p1);
                let max = p0.max(p1);

                if (max - min).length() > 6.0 {
                    let multi = is_multi_select(&keys);

                    if !multi {
                        selection.clear();
                    }

                    let mut selected = Vec::new();

                    for (entity, _, global_tf, _, _) in &objects_q {
                        if let Ok(screen_pos) =
                            camera.world_to_viewport(cam_gtf, global_tf.translation())
                        {
                            if screen_pos.x >= min.x
                                && screen_pos.x <= max.x
                                && screen_pos.y >= min.y
                                && screen_pos.y <= max.y
                            {
                                selected.push(entity);
                            }
                        }
                    }

                    for entity in selected {
                        if !selection.is_selected(entity) {
                            selection.entities.push(entity);
                        }
                        selection.primary = Some(entity);
                    }
                }
            }
        }

        return;
    }

    if !interaction.is_tool_active(
        ActiveViewportTool::SelectAndTransform,
        &mouse,
    ) {
        return;
    }

    if !mouse.just_pressed(MouseButton::Left) {
        return;
    }

    // Начало перетаскивания оси.
    if hovered_axis != GizmoAxis::None {
        if let (Some(ray), Some(pivot)) = (cursor_ray, pivot_render) {
            if let Some(hit) =
                project_ray_onto_axis_plane(ray, pivot, hovered_axis)
            {
                let before =
                    snapshot_selected_transforms(&selection.entities, &objects_q);

                history.begin_transforms("Transform Objects", before);

                let mut initial_states =
                    Vec::with_capacity(selection.entities.len());

                for &entity in &selection.entities {
                    if let Ok((_, transform, _, _, _)) =
                        objects_q.get(entity)
                    {
                        initial_states.push((
                            entity,
                            transform.translation,
                            transform.rotation,
                            transform.scale,
                        ));
                    }
                }

                selection.active_drag = Some(ActiveDrag {
                    axis: hovered_axis,
                    start_hit_world: hit,
                    initial_states,
                });
            }
        }

        return;
    }

    // Выбор объекта или начало рамочного выделения.
    if let Some(ray) = cursor_ray {
        let filter = |entity: Entity| objects_q.contains(entity);

        let cast_settings = MeshRayCastSettings::default()
            .with_filter(&filter)
            .with_visibility(RayCastVisibility::VisibleInView);

        let hits = ray_cast.cast_ray(ray, &cast_settings);
        let multi = is_multi_select(&keys);

        if let Some((hit_entity, _)) = hits.first() {
            if multi {
                selection.toggle_select(*hit_entity);
            } else {
                selection.select_single(*hit_entity);
            }
        } else {
            if !multi {
                selection.clear();
            }

            if let Some(pos) = cursor_pos {
                selection.box_select = Some((pos, pos));
            }
        }
    }
}

fn is_multi_select(keys: &ButtonInput<KeyCode>) -> bool {
    keys.pressed(KeyCode::ShiftLeft)
    || keys.pressed(KeyCode::ShiftRight)
    || keys.pressed(KeyCode::ControlLeft)
    || keys.pressed(KeyCode::ControlRight)
}

fn axis_vector(axis: GizmoAxis) -> Vec3 {
    match axis {
        GizmoAxis::X => Vec3::X,
        GizmoAxis::Y => Vec3::Y,
        GizmoAxis::Z => Vec3::Z,
        GizmoAxis::All | GizmoAxis::None => Vec3::Y,
    }
}

fn draw_transform_gizmo(
    gizmos: &mut Gizmos<EditorGizmos>,
    pivot: Vec3,
    scale: f32,
    mode: GizmoMode,
    highlight: GizmoAxis,
) {
    let color_x = if highlight == GizmoAxis::X {
        Color::srgb(1.0, 0.9, 0.2)
    } else {
        Color::srgb(0.95, 0.22, 0.22)
    };

    let color_y = if highlight == GizmoAxis::Y {
        Color::srgb(1.0, 0.9, 0.2)
    } else {
        Color::srgb(0.22, 0.95, 0.30)
    };

    let color_z = if highlight == GizmoAxis::Z {
        Color::srgb(1.0, 0.9, 0.2)
    } else {
        Color::srgb(0.25, 0.50, 1.0)
    };

    match mode {
        GizmoMode::Select => {}

        GizmoMode::Translate | GizmoMode::Scale => {
            gizmos.arrow(pivot, pivot + Vec3::X * scale, color_x);
            gizmos.arrow(pivot, pivot + Vec3::Y * scale, color_y);
            gizmos.arrow(pivot, pivot + Vec3::Z * scale, color_z);

            if mode == GizmoMode::Scale {
                let center_color = if highlight == GizmoAxis::All {
                    Color::srgb(1.0, 0.9, 0.2)
                } else {
                    Color::WHITE
                };

                gizmos.cube(
                    Transform::from_translation(pivot)
                    .with_scale(Vec3::splat(scale * 0.16)),
                    center_color,
                );
            }
        }

        GizmoMode::Rotate => {
            gizmos.circle(
                Isometry3d::new(
                    pivot,
                    Quat::from_rotation_y(std::f32::consts::FRAC_PI_2),
                ),
                scale * 0.85,
                color_x,
            );

            gizmos.circle(
                Isometry3d::new(
                    pivot,
                    Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
                ),
                scale * 0.85,
                color_y,
            );

            gizmos.circle(
                Isometry3d::new(pivot, Quat::IDENTITY),
                scale * 0.85,
                color_z,
            );
        }
    }
}

fn pick_gizmo_axis(
    ray: Ray3d,
    pivot: Vec3,
    scale: f32,
    mode: GizmoMode,
) -> GizmoAxis {
    let threshold = scale * 0.14;

    if mode == GizmoMode::Scale
        && ray_point_distance(ray, pivot) <= scale * 0.18
    {
        return GizmoAxis::All;
    }

    let mut best = (threshold, GizmoAxis::None);

    for (axis, direction) in [
        (GizmoAxis::X, Vec3::X),
        (GizmoAxis::Y, Vec3::Y),
        (GizmoAxis::Z, Vec3::Z),
    ] {
        let distance = match mode {
            GizmoMode::Select => f32::MAX,

            GizmoMode::Translate | GizmoMode::Scale => {
                ray_segment_distance(ray, pivot, pivot + direction * scale)
            }

            GizmoMode::Rotate => {
                ray_circle_distance(ray, pivot, direction, scale * 0.85)
            }
        };

        if distance < best.0 {
            best = (distance, axis);
        }
    }

    best.1
}

fn project_ray_onto_axis_plane(
    ray: Ray3d,
    pivot: Vec3,
    axis: GizmoAxis,
) -> Option<Vec3> {
    let normal = match axis {
        GizmoAxis::X => Vec3::Z,
        GizmoAxis::Y => Vec3::Z,
        GizmoAxis::Z => Vec3::Y,
        GizmoAxis::All | GizmoAxis::None => -*ray.direction,
    };

    let distance = ray.intersect_plane(
        pivot,
        InfinitePlane3d::new(normal),
    )?;

    Some(ray.get_point(distance))
}

fn apply_gizmo_drag(
    ray: Ray3d,
    pivot: Vec3,
    drag: &ActiveDrag,
    mode: GizmoMode,
    settings: &LevelSettings,
    objects_q: &mut Query<
    (
        Entity,
        &mut Transform,
        &GlobalTransform,
        Option<&mut CellCoord>,
        Option<&Aabb>,
    ),
    (
        With<LevelObject>,
        Without<TerrainChunk>,
        Without<ManuallyHidden>,
    ),
    >,
) {
    let Some(current_hit) =
        project_ray_onto_axis_plane(ray, pivot, drag.axis)
        else {
            return;
        };

    let delta = current_hit - drag.start_hit_world;
    let axis = axis_vector(drag.axis);

    let half_cell = settings.space.cell_edge_length * 0.5;
    let cell_size = settings.space.cell_edge_length;

    for &(entity, initial_pos, initial_rot, initial_scale) in
        &drag.initial_states
        {
            let Ok((_, mut transform, _, cell_opt, _)) =
                objects_q.get_mut(entity)
                else {
                    continue;
                };

            match mode {
                GizmoMode::Translate => {
                    let offset = axis * delta.dot(axis);
                    let mut new_local = initial_pos + offset;

                    if let Some(mut cell) = cell_opt {
                        while new_local.x > half_cell {
                            new_local.x -= cell_size;
                            cell.x += 1;
                        }

                        while new_local.x < -half_cell {
                            new_local.x += cell_size;
                            cell.x -= 1;
                        }

                        while new_local.z > half_cell {
                            new_local.z -= cell_size;
                            cell.z += 1;
                        }

                        while new_local.z < -half_cell {
                            new_local.z += cell_size;
                            cell.z -= 1;
                        }
                    }

                    transform.translation = new_local;
                }

                GizmoMode::Rotate => {
                    let angle = delta.dot(axis) * 0.05;
                    let rotation_delta = Quat::from_axis_angle(axis, angle);

                    transform.rotation = rotation_delta * initial_rot;
                }

                GizmoMode::Scale => {
                    if drag.axis == GizmoAxis::All {
                        let factor = (1.0 + delta.y * 0.05).max(0.05);
                        transform.scale = initial_scale * factor;
                    } else {
                        let amount = delta.dot(axis) * 0.1;

                        transform.scale =
                            (initial_scale + axis * amount).max(Vec3::splat(0.05));
                    }
                }

                GizmoMode::Select => {}
            }
        }
}

fn ray_point_distance(ray: Ray3d, point: Vec3) -> f32 {
    let offset = point - ray.origin;
    let distance = offset.dot(*ray.direction).max(0.0);

    (ray.origin + *ray.direction * distance).distance(point)
}

fn ray_segment_distance(ray: Ray3d, a: Vec3, b: Vec3) -> f32 {
    let u = *ray.direction;
    let v = b - a;
    let w = ray.origin - a;

    let a_dot = u.dot(u);
    let b_dot = u.dot(v);
    let c_dot = v.dot(v);
    let d_dot = u.dot(w);
    let e_dot = v.dot(w);

    let denominator = a_dot * c_dot - b_dot * b_dot;

    let (sc, tc) = if denominator < 1e-6 {
        (
            0.0,
            (e_dot / c_dot.max(1e-6)).clamp(0.0, 1.0),
        )
    } else {
        let sc =
            ((b_dot * e_dot - c_dot * d_dot) / denominator).max(0.0);

        let tc =
            ((a_dot * e_dot - b_dot * d_dot) / denominator)
            .clamp(0.0, 1.0);

        (sc, tc)
    };

    (ray.origin + u * sc).distance(a + v * tc)
}

fn ray_circle_distance(
    ray: Ray3d,
    center: Vec3,
    normal: Vec3,
    radius: f32,
) -> f32 {
    let Some(distance) =
        ray.intersect_plane(center, InfinitePlane3d::new(normal))
        else {
            return f32::MAX;
        };

    let hit = ray.get_point(distance);
    (hit.distance(center) - radius).abs()
}

fn snapshot_selected_transforms(
    entities: &[Entity],
    objects_q: &Query<
    (
        Entity,
        &mut Transform,
        &GlobalTransform,
        Option<&mut CellCoord>,
        Option<&Aabb>,
    ),
    (
        With<LevelObject>,
        Without<TerrainChunk>,
        Without<ManuallyHidden>,
    ),
    >,
) -> Vec<(Entity, Option<CellCoord>, Transform)> {
    entities
    .iter()
    .filter_map(|&entity| {
        objects_q.get(entity).ok().map(
            |(_, transform, _, cell_opt, _)| {
                (
                    entity,
                    cell_opt.as_deref().copied(),
                    *transform,
                )
            },
        )
    })
    .collect()
}
