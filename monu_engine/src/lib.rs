//! # Monu Engine

pub mod app;
pub mod history;
pub mod project;
pub mod camera;
pub mod commands;
pub mod ecs;
pub mod settings;
pub mod tasks;
pub mod terrain;
pub mod vulkan_ctx;
pub mod world;
pub mod generators;
pub mod obj_loader;
pub mod materials;
pub mod assets;
pub mod prefab;

pub use app::{AppConfig, MonuApp};
pub use big_space::prelude::CellCoord;

pub const ENGINE_VERSION: &str = env!("CARGO_PKG_VERSION");
