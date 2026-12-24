pub mod material;

use bevy::prelude::*;
use serde::{Deserialize, Serialize};


pub use material::MonuCloudMaterial;

/// Собственные настройки облачного рендерера Monu.
/// Не зависят от bevy_weather.
#[derive(Resource, Reflect, Serialize, Deserialize, Debug, Clone)]
#[reflect(Resource)]
#[serde(default)]
pub struct MonuCloudSettings {
    pub enabled: bool,

    // Общая форма облачного слоя
    pub coverage: f32,
    pub density: f32,
    pub altitude: f32,
    pub thickness: f32,

    // Движение
    pub wind_direction: [f32; 2],
    pub wind_speed: f32,

    // Процедурная детализация
    pub shape_scale: f32,
    pub detail_scale: f32,
    pub detail_strength: f32,

    // Оптические свойства
    pub extinction: f32,
    pub scattering: f32,

    // Производительность
    pub render_scale: f32,
    pub max_steps: u32,
    pub light_steps: u32,
}

impl Default for MonuCloudSettings {
    fn default() -> Self {
        Self {
            enabled: true,

            coverage: 0.45,
            density: 0.65,
            altitude: 1800.0,
            thickness: 2500.0,

            wind_direction: [1.0, 0.0],
            wind_speed: 12.0,

            shape_scale: 0.00035,
            detail_scale: 0.003,
            detail_strength: 0.35,

            extinction: 0.8,
            scattering: 0.7,

            render_scale: 0.5,
            max_steps: 96,
            light_steps: 6,
        }
    }
}

pub struct MonuCloudsPlugin;

impl Plugin for MonuCloudsPlugin {
    fn build(&self, app: &mut App) {
        app.register_type::<MonuCloudSettings>()
            .init_resource::<MonuCloudSettings>();
        app.add_plugins(
            MaterialPlugin::<MonuCloudMaterial>::default()
        );
    }
}
