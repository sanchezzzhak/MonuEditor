pub mod compiler;
pub mod graph;
pub mod presets;
pub mod runtime;
pub mod storage;
pub mod instance_validation;
pub mod registry;
pub mod paint;
pub mod ir;
pub mod wgsl;

pub use registry::{
    GraphInUse,
    GraphRenameInstance,
    GraphRenamePlan,
    MaterialAssetRegistry,
    MissingParentGraph,
};

pub use graph::*;
pub use runtime::{CompiledMaterialCache, GraphMaterial, UniversalMaterialPlugin};
