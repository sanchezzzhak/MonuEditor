
use bevy::prelude::Resource;

/// Состояние изменений сохраняемой ECS-сцены.
#[derive(Resource, Debug, Default, Clone, Copy)]
pub struct SceneDirtyState {
    revision: u64,
    saved_revision: u64,
}

impl SceneDirtyState {
    /// Есть ли несохранённые изменения.
    pub fn is_dirty(&self) -> bool {
        self.revision != self.saved_revision
    }

    /// Текущая версия сцены.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Версия последнего сохранения.
    pub fn saved_revision(&self) -> u64 {
        self.saved_revision
    }

    /// Отмечает сцену изменённой.
    pub fn mark_dirty(&mut self) {
        self.revision = self.revision.saturating_add(1);
    }

    /// Отмечает текущую версию сохранённой.
    pub fn mark_saved(&mut self) {
        self.saved_revision = self.revision;
    }

    /// Сбрасывает состояние после загрузки или создания сцены.
    pub fn reset(&mut self) {
        self.revision = 0;
        self.saved_revision = 0;
    }
}

/// Явно отмечает сцену изменённой.
pub fn mark_scene_dirty(world: &mut bevy::prelude::World) {
    world
        .resource_mut::<SceneDirtyState>()
        .mark_dirty();
}

/// Проверяет, есть ли несохранённые изменения.
pub fn is_scene_dirty(world: &bevy::prelude::World) -> bool {
    world
    .resource::<SceneDirtyState>()
    .is_dirty()
}

