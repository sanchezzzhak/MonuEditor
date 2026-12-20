
use bevy::prelude::Resource;
use crate::engine::assets::AssetId;
use crate::engine::prefab::PrefabDocument;

/// Состояние самостоятельного Prefab Workspace.
#[derive(Resource, Default, Clone)]
pub struct PrefabWorkspaceState {
    /// Открытый документ и его Asset ID.
    pub opened: Option<(AssetId, PrefabDocument)>,

    /// Выбранный объект документа.
    pub selected_local_id: Option<u32>,

    /// Снимок документа на момент последнего сохранения.
    pub saved_snapshot: String,
}
