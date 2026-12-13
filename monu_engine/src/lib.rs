//! # Monu Engine — Independent Runtime Core

pub mod app;
pub mod assets;
pub mod ecs;
pub mod materials;
pub mod obj_loader;
pub mod scene;
pub mod settings;
pub mod tasks;
pub mod terrain;
pub mod vulkan_ctx;
pub mod world;

pub use app::{MonuApp, MonuRuntimePlugin};
pub use big_space::prelude::CellCoord;

pub const ENGINE_VERSION: &str = env!("CARGO_PKG_VERSION");

