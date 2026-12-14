pub mod document;
pub mod dynamic;
pub mod lifecycle;
pub mod session;
pub mod dirty;

pub use dirty::{
    is_scene_dirty,
    mark_scene_dirty,
    SceneDirtyState,
};
pub use session::ProjectSession;
pub use dynamic::{
    clear_scene_objects,
    load_dynamic_scene_into_world,
    replace_dynamic_scene_in_world,
    save_dynamic_scene,
    serialize_scene_world,
    spawn_dynamic_scene,
};
pub use lifecycle::{
    append_active_scene,
    close_active_scene,
    create_and_switch_world,
    load_active_scene,
    save_active_scene,
    switch_active_world,
};
pub use document::{
    SceneDocument,
    SceneObjectData,
    SCENE_FORMAT_VERSION,
};
use bevy::ecs::query::QueryFilter;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static NEXT_OBJECT_ID: AtomicU64 = AtomicU64::new(1);

/// Метка сущности, которая принадлежит сохраняемой сцене.
#[derive(Component, Reflect, Debug, Default)]
#[reflect(Component)]
pub struct SceneObject;

/// Постоянный идентификатор объекта сцены.
#[derive(Component, Reflect, Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[reflect(Component)]
pub struct SceneObjectId(pub u128);

impl SceneObjectId {
    fn generate() -> Self {
        let time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();

        let sequence =
            NEXT_OBJECT_ID.fetch_add(1, Ordering::Relaxed) as u128;

        Self((time << 32) ^ sequence)
    }
}

impl Serialize for SceneObjectId {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
        where
        S: serde::Serializer,
        {
            serializer.serialize_str(&format!("{:032x}", self.0))
        }
}

impl<'de> Deserialize<'de> for SceneObjectId {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
        where
        D: serde::Deserializer<'de>,
        {
            let value = String::deserialize(deserializer)?;

            u128::from_str_radix(value.trim_start_matches("0x"), 16)
            .map(Self)
            .map_err(serde::de::Error::custom)
        }
}

/// Реестр объектов активного ECS World.
///
/// Один SceneObjectId может соответствовать только одной Entity.
/// При обнаружении дубликатов entity() не возвращает неоднозначный результат.
#[derive(Resource, Debug, Default)]
pub struct SceneObjectRegistry {
    by_id: HashMap<SceneObjectId, Vec<Entity>>,
}

impl SceneObjectRegistry {
    /// Возвращает Entity, если ID уникален.
    pub fn entity(&self, id: SceneObjectId) -> Option<Entity> {
        let entities = self.by_id.get(&id)?;

        if entities.len() == 1 {
            entities.first().copied()
        } else {
            None
        }
    }

    /// Возвращает все Entity с указанным ID.
    pub fn entities(&self, id: SceneObjectId) -> &[Entity] {
        self.by_id
        .get(&id)
        .map(Vec::as_slice)
        .unwrap_or(&[])
    }

    pub fn contains(&self, id: SceneObjectId) -> bool {
        self.by_id.contains_key(&id)
    }

    pub fn len(&self) -> usize {
        self.by_id.len()
    }

    pub fn is_empty(&self) -> bool {
        self.by_id.is_empty()
    }

    /// Возвращает ID, которые встречаются более одного раза.
    pub fn duplicate_ids(&self) -> Vec<SceneObjectId> {
        self.by_id
        .iter()
        .filter_map(|(id, entities)| {
            (entities.len() > 1).then_some(*id)
        })
        .collect()
    }

    fn rebuild<F: QueryFilter>(
        &mut self,
        objects: &Query<(Entity, &SceneObjectId), F>,
    ) {
        self.by_id.clear();

        for (entity, id) in objects.iter() {
            self.by_id
                .entry(*id)
                .or_default()
                .push(entity);
        }
    }
}

/// Базовая система идентичности объектов сцены.
pub struct SceneIdentityPlugin;

impl Plugin for SceneIdentityPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SceneObjectRegistry>()
            .init_resource::<SceneDirtyState>()
            .register_type::<SceneObject>()
            .register_type::<SceneObjectId>()
            .register_type::<Transform>()
            .register_type::<Name>()
            .add_systems(
                Update,
                (
                    assign_missing_scene_ids,
                    rebuild_scene_registry,
                )
                .chain(),
            );
    }
}

/// Назначает постоянные ID новым объектам.
/// Назначает ID только объектам сохраняемой сцены.
fn assign_missing_scene_ids(
    mut commands: Commands,
    objects: Query<
    (Entity, Option<&SceneObjectId>),
    With<SceneObject>,
    >,
) {
    for (entity, id) in objects.iter() {
        if id.is_none() {
            commands
                .entity(entity)
                .insert(SceneObjectId::generate());
        }
    }
}

/// Обновляет реестр только объектами сохраняемой сцены.
fn rebuild_scene_registry(
    mut registry: ResMut<SceneObjectRegistry>,
    objects: Query<
    (Entity, &SceneObjectId),
    With<SceneObject>,
    >,
) {
    registry.rebuild(&objects);
}
