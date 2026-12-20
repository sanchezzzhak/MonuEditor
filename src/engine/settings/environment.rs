use bevy::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Reflect, Default)]
pub enum FogFalloffMode {
    Linear,
    #[default]
    Exponential,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Reflect, Default)]
pub enum MsaaQuality {
    #[default]
    Off,
    Sample2,
    Sample4,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraphicsPreset {
    Low,
    Medium,
    High,
}

#[derive(Debug, Clone, Serialize, Deserialize, Reflect)]
#[serde(default)]
pub struct EnvironmentSettings {
    pub sun_illuminance: f32,
    pub sun_yaw_deg: f32,
    pub sun_pitch_deg: f32,
    pub sky_color: [f32; 3],
    pub ambient_brightness: f32,
    pub fog_enabled: bool,
    pub fog_mode: FogFalloffMode,
    pub fog_color: [f32; 3],
    pub fog_start: f32,
    pub fog_end: f32,
    pub fog_density: f32,
    pub gravity: f32,
    pub msaa: MsaaQuality,
    pub shadows_enabled: bool,
    pub bloom_intensity: f32,
    pub ssao_enabled: bool,
}

impl Default for EnvironmentSettings {
    fn default() -> Self {
        Self {
            sun_illuminance: 22_000.0,
            sun_yaw_deg: -45.0,
            sun_pitch_deg: -38.0,
            sky_color: [0.53, 0.71, 0.92],
            ambient_brightness: 320.0,
            fog_enabled: true,
            fog_mode: FogFalloffMode::Linear,
            fog_color: [0.68, 0.76, 0.86],
            fog_start: 150.0,
            fog_end: 2000.0,
            fog_density: 0.00045,
            gravity: -9.81,
            msaa: MsaaQuality::Off,
            shadows_enabled: true,
            bloom_intensity: 0.0,
            ssao_enabled: false,
        }
    }
}

impl EnvironmentSettings {
    pub fn fog_linear_color(&self) -> Color {
        Color::linear_rgb(self.fog_color[0], self.fog_color[1], self.fog_color[2])
    }

    pub fn apply_preset(&mut self, preset: GraphicsPreset) {
        match preset {
            GraphicsPreset::Low => {
                self.msaa = MsaaQuality::Off;
                self.shadows_enabled = false;
                self.bloom_intensity = 0.0;
                self.ssao_enabled = false;
                self.fog_mode = FogFalloffMode::Linear;
            }
            GraphicsPreset::Medium => {
                self.msaa = MsaaQuality::Off;
                self.shadows_enabled = true;
                self.bloom_intensity = 0.10;
                self.ssao_enabled = false;
                self.fog_mode = FogFalloffMode::Exponential;
            }
            GraphicsPreset::High => {
                self.msaa = MsaaQuality::Sample4;
                self.shadows_enabled = true;
                self.bloom_intensity = 0.14;
                self.ssao_enabled = true;
                self.fog_mode = FogFalloffMode::Exponential;
            }
        }
    }
}

