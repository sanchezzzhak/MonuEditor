//! # Monu Engine
//!
//! Игровой движок на базе Bevy ECS с поддержкой больших миров (`big_space`) и инструментария редактора.
//!
//! ## Архитектура
//!
//! ### Ядро и конфигурация
//! - [`app`] — фабрика приложений и общая конфигурация запуска (для редактора и игры).
//! - [`ecs`] — утилиты и вспомогательные расширения над Bevy ECS.
//! - [`settings`] — настройки уровня, параметров мирового пространства и конфигурации сцены.
//! - [`tasks`] — менеджмент и отслеживание прогресса асинхронных фоновых задач.
//!
//! ### Мир и рендеринг
//! - [`world`] — компоненты, ресурсы и плагины управления игровым миром и сценой.
//! - [`terrain`] — генерация, хранение и отрисовка ландшафта.
//! - [`vulkan_ctx`] — низкоуровневый контекст и интеграция с графическим API Vulkan.
//!
//! ### Инструменты редактора и взаимодействие
//! - [`camera`] — контроллер камеры редактора (управление WASD + мышь).
//! - [`commands`] — очередь команд редактора (Undo/Redo, действия над сценой и камерой).
//! - [`selection`] — система выделения объектов в сцене.
//! - [`gizmos`] — визуальные манипуляторы и отладочная отрисовка.

pub mod app;
pub mod history;
pub mod project;
pub mod camera;
pub mod commands;
pub mod ecs;
pub mod gizmos;
pub mod selection;
pub mod settings;
pub mod tasks;
pub mod terrain;
pub mod vulkan_ctx;
pub mod world;
pub mod generators;
pub mod interaction;
pub mod obj_loader;
pub mod materials;
pub mod assets;
pub mod prefab;
pub mod vegetation;
pub mod weather;
pub mod environment;

pub use app::{AppConfig, MonuApp};
pub use big_space::prelude::CellCoord;

pub const ENGINE_VERSION: &str = env!("CARGO_PKG_VERSION");
