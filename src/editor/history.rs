
use bevy::prelude::*;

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
        app.init_resource::<EditorSelection>()
            .add_systems(Update, handle_gizmo_hotkeys);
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
