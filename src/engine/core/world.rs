
// Мир и базовые компоненты сцены.
// Модуль не должен зависеть от редактора.

use bevy::prelude::*;

/// Корневая сущность пространственной сетки мира.
#[derive(Component, Debug, Default)]
pub struct WorldGridRoot;

/// Сущность, относительно которой выполняется потоковая загрузка мира.
#[derive(Component, Debug, Default)]
pub struct WorldStreamFocus;

/// Объект скрыт вручную.
#[derive(Component, Reflect, Debug, Default)]
#[reflect(Component)]
pub struct ManuallyHidden;

/// Плагин базовых систем мира.
pub struct WorldPlugin;

impl Plugin for WorldPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SceneState>();

        Self::register_types(app);
    }
}

/// Текущее состояние загруженной сцены.
#[derive(Resource, Default)]
pub struct SceneState {
    pub loaded: bool,
    pub name: Option<String>,
}

/// Объект принадлежит уровню.
#[derive(Component, Reflect, Debug, Default)]
#[reflect(Component)]
pub struct LevelObject;

/// Статическая геометрия.
#[derive(Component, Reflect, Debug, Default)]
#[reflect(Component)]
pub struct Static;

/// Динамический объект.
#[derive(Component, Reflect, Debug, Default)]
#[reflect(Component)]
pub struct Dynamic;

impl WorldPlugin {
    /// Регистрирует типы движка для сериализации и инспекции.
    pub fn register_types(app: &mut App) {
        app.register_type::<LevelObject>()
            .register_type::<Static>()
            .register_type::<Dynamic>()
            .register_type::<ManuallyHidden>();
    }
}
