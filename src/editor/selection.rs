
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
    /// Координаты рамки выделения: начало и текущая позиция.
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

