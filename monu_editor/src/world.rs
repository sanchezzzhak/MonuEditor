//! Сущности и маркеры, существующие только во время работы редактора.

use bevy::prelude::*;

/// Временная сущность редактора, не сохраняемая как объект игрового уровня.
#[derive(Component, Debug, Default)]
pub struct TransientEditorEntity;
