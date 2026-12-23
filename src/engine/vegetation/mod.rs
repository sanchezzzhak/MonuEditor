//! Vegetation Core: исходные данные растений и их сохранение.
//!
//! Здесь хранится биологическая структура. Геометрия, редакторские панели,
//! генераторы и Runtime Baking будут подключаться отдельными подсистемами.

mod id;
mod model;
pub mod storage;

pub use id::PlantElementId;
pub use model::{
    BatchSelector, Branch, GenerationParameters, GraphBinding, GraphScope,
    LifeState, ManualEditOperation, ManualOverride, PlantAsset,
    PlantElementKind, PlantElementState, PlantNode, RadiusPoint,
    Stem, StructuralState,
};
