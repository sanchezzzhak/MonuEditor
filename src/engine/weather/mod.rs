//! Monu Weather: атмосферно-погодная подсистема движка.
//!
//! Monu owns the public integration point. The current rendering/simulation
//! backend is isolated behind this module so it can be extended or replaced
//! without leaking backend types throughout the engine.
pub mod clouds;

pub use clouds::{MonuCloudSettings, MonuCloudsPlugin};

use bevy::prelude::*;

pub use bevy_weather::prelude::{
    Climate, GroundConditions, MoonLight, ProceduralWeather, Quality,
    SunLight, Weather, WeatherCamera, WeatherConfig, WeatherPreset, WeatherTime, Wind,
};

/// Installs the weather and sky runtime for Monu.
///
/// The backend is configured here rather than from editor code, keeping the
/// same weather stack available in both Editor and Game modes.
pub struct MonuWeatherPlugin;

impl Plugin for MonuWeatherPlugin {
    fn build(&self, app: &mut App) {
        let mut config = WeatherConfig::default();
        config.quality = Quality::Potato;
        app
        .add_plugins(bevy_weather::WeatherPlugin {
            config,
            ..default()
        })
        .add_plugins(MonuCloudsPlugin);
    }
}
