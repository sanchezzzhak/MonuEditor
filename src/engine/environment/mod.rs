pub mod api;
pub mod lighting;
pub mod wind;
pub mod clouds;
pub mod sky;

pub use api::MonuEnvironmentApi;
use bevy::math::DVec3;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Component, Reflect, Debug, Clone, Copy, Default)]
#[reflect(Component)]
pub struct SunLight;

#[derive(Component, Reflect, Debug, Clone, Copy, Default)]
#[reflect(Component)]
pub struct MoonLight;

#[derive(Component, Reflect, Debug, Clone, Copy, Default)]
#[reflect(Component)]
pub struct EnvironmentCamera;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Reflect, Default)]
pub enum SkyRenderMode {
    #[default]
    CustomArtistic,
    BevyAtmosphere,
    Hybrid,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, Reflect)]
#[serde(default)]
pub struct FeatureToggle {
    pub enabled: bool,
    pub quality: f32,
}

impl FeatureToggle {
    pub const fn new(enabled: bool, quality: f32) -> Self {
        Self { enabled, quality }
    }
}

impl Default for FeatureToggle {
    fn default() -> Self {
        Self {
            enabled: true,
            quality: 0.5,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Reflect)]
#[serde(default)]
pub struct EnvironmentFeatures {
    pub sky: FeatureToggle,
    pub lighting: FeatureToggle,
    pub clouds: FeatureToggle,
    pub fog: FeatureToggle,
    pub wind: FeatureToggle,
    pub weather_fx: FeatureToggle,
}

impl Default for EnvironmentFeatures {
    fn default() -> Self {
        Self {
            sky: FeatureToggle::new(true, 0.7),
            lighting: FeatureToggle::new(true, 0.7),
            clouds: FeatureToggle::new(true, 0.5),
            fog: FeatureToggle::new(true, 0.5),
            wind: FeatureToggle::new(true, 0.5),
            weather_fx: FeatureToggle::new(true, 0.5),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Reflect, Default)]
pub enum CloudHeightProfile {
    #[default]
    AutoMixed,
    Cumulus,
    Cumulonimbus,
    Stratus,
}

#[derive(Debug, Clone, Serialize, Deserialize, Reflect)]
#[serde(default)]
pub struct CloudLayerSettings {
    pub seed: u32,
    pub height_profile: CloudHeightProfile,
    pub max_distance: f32,
    pub sky_fog_influence: f32,
    pub region_scale: f32,
    pub gap_streaks: f32,
    pub gap_contrast: f32,
    pub coverage: f32,
    pub density: f32,
    pub cloud_type: f32,
    pub edge_softness: f32,
    pub grain_scale: f32,
    pub grain_opacity: f32,
    pub aerial_haze: f32,
    pub altitude: f32,
    pub thickness: f32,
    pub shape_scale: f32,
    pub detail_scale: f32,
    pub detail_strength: f32,
    pub curl_speed: f32,
    pub extinction: f32,
    pub scattering: f32,
    pub silver_lining: f32,
    pub multi_scatter: f32,
    pub cirrus_coverage: f32,
}


impl Default for CloudLayerSettings {
    fn default() -> Self {
        Self {
            seed: 42,
            height_profile: CloudHeightProfile::AutoMixed,
            max_distance: 45_000.0,
            sky_fog_influence: 0.85,
            region_scale: 0.16,
            gap_streaks: 0.45,
            gap_contrast: 0.60,
            coverage: 0.48,
            density: 0.70,
            cloud_type: 0.55,
            edge_softness: 0.45,
            grain_scale: 2.2,
            grain_opacity: 0.55,
            aerial_haze: 0.50,
            altitude: 1800.0,
            thickness: 2500.0,
            shape_scale: 0.00035,
            detail_scale: 0.0045,
            detail_strength: 0.45,
            curl_speed: 0.35,
            extinction: 0.8,
            scattering: 0.75,
            silver_lining: 0.65,
            multi_scatter: 0.5,
            cirrus_coverage: 0.25,
        }
    }
}

#[derive(Resource, Reflect, Serialize, Deserialize, Debug, Clone)]
#[reflect(Resource)]
#[serde(default)]
pub struct MonuEnvironmentSettings {
    pub features: EnvironmentFeatures,
    pub sky_mode: SkyRenderMode,

    pub time_of_day: f32,
    pub time_speed: f32,
    pub sun_azimuth_deg: f32,
    pub latitude_deg: f32,
    pub moon_phase: f32,
    pub starfield_intensity: f32,

    pub max_sun_illuminance: f32,
    pub max_moon_illuminance: f32,
    pub ambient_day_brightness: f32,
    pub ambient_night_brightness: f32,
    pub sky_zenith_tint: [f32; 3],
    pub sky_horizon_tint: [f32; 3],

    pub wind_direction_deg: f32,
    pub wind_speed: f32,
    pub wind_gust_strength: f32,
    pub wind_gust_frequency: f32,

    pub fog_density: f32,
    pub fog_height_falloff: f32,
    pub fog_start_distance: f32,
    pub god_rays_intensity: f32,

    pub clouds: CloudLayerSettings,

    pub rain_intensity: f32,
    pub snow_intensity: f32,
    pub lightning_frequency: f32,
    pub surface_wetness: f32,
    pub snow_coverage: f32,
}

impl Default for MonuEnvironmentSettings {
    fn default() -> Self {
        Self {
            features: EnvironmentFeatures::default(),
            sky_mode: SkyRenderMode::CustomArtistic,

            time_of_day: 10.5,
            time_speed: 0.0,
            sun_azimuth_deg: -45.0,
            latitude_deg: 48.0,
            moon_phase: 0.5,
            starfield_intensity: 0.85,

            max_sun_illuminance: 32_000.0,
            max_moon_illuminance: 350.0,
            ambient_day_brightness: 450.0,
            ambient_night_brightness: 65.0,
            sky_zenith_tint: [0.22, 0.48, 0.88],
            sky_horizon_tint: [0.68, 0.80, 0.94],

            wind_direction_deg: 0.0,
            wind_speed: 12.0,
            wind_gust_strength: 0.35,
            wind_gust_frequency: 0.15,

            fog_density: 0.00025,
            fog_height_falloff: 0.0015,
            fog_start_distance: 250.0,
            god_rays_intensity: 0.45,

            clouds: CloudLayerSettings::default(),

            rain_intensity: 0.0,
            snow_intensity: 0.0,
            lightning_frequency: 0.0,
            surface_wetness: 0.0,
            snow_coverage: 0.0,
        }
    }
}

#[derive(Resource, Debug, Clone)]
pub struct MonuEnvironmentRuntime {
    pub sun_direction: Vec3,
    pub moon_direction: Vec3,
    pub sun_color: LinearRgba,
    pub moon_color: LinearRgba,
    pub current_sun_illuminance: f32,
    pub current_moon_illuminance: f32,
    pub current_fog_color: LinearRgba,
    pub is_night: bool,

    pub current_wind_vec: Vec3,
    pub wind_offset_meters: DVec3,

    pub lightning_flash: f32,
    pub lightning_world_pos: DVec3,
    pub(crate) lightning_cooldown: f32,
    pub(crate) lightning_timer: f32,
    pub(crate) pending_lightning_pos: Option<DVec3>,

    pub(crate) active_transition: Option<WeatherTransition>,
}

impl Default for MonuEnvironmentRuntime {
    fn default() -> Self {
        Self {
            sun_direction: Vec3::new(0.4, 0.8, 0.4).normalize(),
            moon_direction: Vec3::new(-0.4, -0.8, -0.4).normalize(),
            sun_color: LinearRgba::rgb(1.0, 0.96, 0.90),
            moon_color: LinearRgba::rgb(0.45, 0.58, 0.85),
            current_sun_illuminance: 25_000.0,
            current_moon_illuminance: 0.0,
            current_fog_color: LinearRgba::rgb(0.68, 0.78, 0.90),
            is_night: false,
            current_wind_vec: Vec3::new(12.0, 0.0, 0.0),
            wind_offset_meters: DVec3::ZERO,
            lightning_flash: 0.0,
            lightning_world_pos: DVec3::ZERO,
            lightning_cooldown: 4.0,
            lightning_timer: 0.0,
            pending_lightning_pos: None,
            active_transition: None,
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct WeatherTransition {
    pub from: MonuEnvironmentSettings,
    pub to: MonuEnvironmentSettings,
    pub elapsed: f32,
    pub duration: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WeatherPreset {
    ClearDay,
    GoldenHour,
    Overcast,
    Thunderstorm,
    MoonlitNight,
    Blizzard,
}

impl WeatherPreset {
    pub fn label(self) -> &'static str {
        match self {
            Self::ClearDay => "☀ Ясный день",
            Self::GoldenHour => "🌅 Золотой час",
            Self::Overcast => "☁ Пасмурно",
            Self::Thunderstorm => "⛈ Гроза",
            Self::MoonlitNight => "🌙 Лунная ночь",
            Self::Blizzard => "❄ Метель",
        }
    }

    pub fn apply_to(self, s: &mut MonuEnvironmentSettings) {
        match self {
            WeatherPreset::ClearDay => {
                s.clouds.coverage = 0.28;
                s.clouds.density = 0.55;
                s.clouds.cirrus_coverage = 0.2;
                s.fog_density = 0.00015;
                s.wind_speed = 8.0;
                s.rain_intensity = 0.0;
                s.snow_intensity = 0.0;
                s.lightning_frequency = 0.0;
                s.surface_wetness = 0.0;
            }
            WeatherPreset::GoldenHour => {
                s.time_of_day = 18.6;
                s.clouds.coverage = 0.48;
                s.clouds.density = 0.65;
                s.clouds.silver_lining = 0.95;
                s.fog_density = 0.00028;
                s.god_rays_intensity = 0.85;
                s.wind_speed = 10.0;
                s.rain_intensity = 0.0;
                s.lightning_frequency = 0.0;
            }
            WeatherPreset::Overcast => {
                s.clouds.coverage = 0.78;
                s.clouds.density = 0.85;
                s.fog_density = 0.00055;
                s.wind_speed = 16.0;
                s.rain_intensity = 0.15;
                s.lightning_frequency = 0.0;
                s.surface_wetness = 0.45;
            }
            WeatherPreset::Thunderstorm => {
                s.clouds.coverage = 0.92;
                s.clouds.density = 1.15;
                s.clouds.thickness = 3400.0;
                s.fog_density = 0.00095;
                s.wind_speed = 28.0;
                s.wind_gust_strength = 0.75;
                s.rain_intensity = 0.95;
                s.snow_intensity = 0.0;
                s.lightning_frequency = 0.35;
                s.surface_wetness = 1.0;
            }
            WeatherPreset::MoonlitNight => {
                s.time_of_day = 1.5;
                s.moon_phase = 0.5;
                s.starfield_intensity = 1.0;
                s.clouds.coverage = 0.35;
                s.clouds.silver_lining = 0.85;
                s.fog_density = 0.00022;
                s.rain_intensity = 0.0;
                s.lightning_frequency = 0.0;
            }
            WeatherPreset::Blizzard => {
                s.clouds.coverage = 0.88;
                s.clouds.density = 0.95;
                s.fog_density = 0.0014;
                s.wind_speed = 32.0;
                s.wind_gust_strength = 0.85;
                s.rain_intensity = 0.0;
                s.snow_intensity = 1.0;
                s.lightning_frequency = 0.0;
                s.snow_coverage = 0.95;
            }
        }
    }
}

pub struct MonuEnvironmentPlugin;

impl Plugin for MonuEnvironmentPlugin {
    fn build(&self, app: &mut App) {
        app.register_type::<SunLight>()
            .register_type::<MoonLight>()
            .register_type::<EnvironmentCamera>()
            .register_type::<MonuEnvironmentSettings>()
            .init_resource::<MonuEnvironmentSettings>()
            .init_resource::<MonuEnvironmentRuntime>()
            .add_plugins((clouds::MonuCloudsPlugin, sky::MonuSkyPlugin))
            .add_systems(
                Update,
                (
                    lighting::ensure_environment_lights,
                    api::update_weather_transitions,
                    wind::update_wind_and_lightning,
                    lighting::update_lighting_and_atmosphere,
                )
                .chain(),
            );
    }
}


