
/// Инструменты импорта Terrain для редактора.
///
/// Реализация загрузки изображений находится в общем runtime-модуле,
/// чтобы редактор и игра использовали один формат данных.
pub use crate::engine::terrain::importer::{
    BrushStamp,
    GrayscaleGrid,
    TerrainImportProgress,
};
