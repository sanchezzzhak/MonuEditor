pub mod clouds;

pub use self::clouds::{MonuCloudSettings, MonuCloudsPlugin};
use bevy::prelude::*;

#[derive(Component, Reflect, Debug, Clone, Copy, Default)]
#[reflect(Component)]
pub struct SunLight;

#[derive(Component, Reflect, Debug, Clone, Copy, Default)]
#[reflect(Component)]
pub struct MoonLight;

/// Камеры, для которых работает погодная система Monu.
#[derive(Component, Reflect, Debug, Clone, Copy)]
#[reflect(Component)]
pub struct WeatherCamera;

/// Независимые подсистемы погоды.
#[derive(Resource, Reflect, Debug, Clone)]
#[reflect(Resource)]
pub struct MonuWeatherSettings {
    pub clouds: bool,
    pub fog: bool,
    pub wind: bool,
    pub rain: bool,
    pub snow: bool,
    pub lightning: bool,
}

impl Default for MonuWeatherSettings {
    fn default() -> Self {
        Self {
            clouds: true,
            fog: false,
            wind: true,
            rain: false,
            snow: false,
            lightning: false,
        }
    }
}

pub struct MonuWeatherPlugin;

impl Plugin for MonuWeatherPlugin {
    fn build(&self, app: &mut App) {
        app.register_type::<WeatherCamera>()
            .register_type::<MonuWeatherSettings>()
            .register_type::<SunLight>()
            .register_type::<MoonLight>()
            .init_resource::<MonuWeatherSettings>()
            .add_plugins(MonuCloudsPlugin);
    }
}
