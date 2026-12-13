use bevy::prelude::*;

use monu_engine::terrain::TerrainId;
use monu_engine::terrain::TerrainRoot;

/// Выбранный в редакторе ландшафт.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct ActiveTerrain {
    pub id: Option<TerrainId>,
}

impl ActiveTerrain {
    pub fn select(&mut self, id: TerrainId) {
        self.id = Some(id);
    }

    pub fn clear(&mut self) {
        self.id = None;
    }

    pub fn is_active(&self, id: TerrainId) -> bool {
        self.id == Some(id)
    }
}

/// Обновляет выбранный Terrain после замены набора ландшафтов.
/// При создании нового Terrain текущий выбор сохраняется.
pub fn sync_active_terrain(
    mut active: ResMut<ActiveTerrain>,
    roots: Query<(Entity, &TerrainRoot)>,
    mut previous_roots: Local<Vec<Entity>>,
) {
    let current_roots: Vec<Entity> =
        roots.iter().map(|(entity, _)| entity).collect();

    // Если прежний корень исчез, значит уровень был заменён
    // либо удалён ландшафт.
    let roots_removed = previous_roots
        .iter()
        .any(|entity| !current_roots.contains(entity));

    if roots_removed {
        active.id = roots
            .iter()
            .map(|(_, root)| root.id)
            .min_by_key(|id| id.0);
    }

    *previous_roots = current_roots;
}
