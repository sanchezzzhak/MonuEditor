
// Monu — игровой движок и инструменты разработки.

// Чистый runtime. Доступен всегда.
pub mod engine;

// Редактор подключается только при включённой feature "editor".
#[cfg(feature = "editor")]
pub mod editor;

// Версия всего пакета Monu.
pub const MONU_VERSION: &str = env!("CARGO_PKG_VERSION");

// Удобный публичный API runtime.
pub use engine::{MonuApp, MonuRuntimePlugin};

