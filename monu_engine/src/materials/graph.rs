use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

pub type NodeId = u32;
pub type PinId = u32;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Reflect)]
pub enum PinValueType {
    Float,
    Vec2,
    Vec3,
    Vec4,
    TextureSlot,
}

#[derive(Debug, Clone, Serialize, Deserialize, Reflect)]
pub struct NodePin {
    pub id: PinId,
    pub name: String,
    pub value_type: PinValueType,
    pub is_output: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Reflect)]
pub struct MaterialLink {
    pub from_node: NodeId,
    pub from_pin: PinId,
    pub to_node: NodeId,
    pub to_pin: PinId,
}

#[derive(Debug, Clone, Serialize, Deserialize, Reflect)]
pub enum MaterialNodeKind {
    /// Финальный выход шейдера (BaseColor, Roughness, Metallic, Emissive)
    Output,
    /// Константы
    ConstFloat(f32),
    ConstVec3([f32; 3]),
    /// Именованные параметры (доступны для точечной настройки в MaterialInstance / Details)
    ScalarParam { name: String, default: f32, min: f32, max: f32 },
    VectorParam { name: String, default: [f32; 3] },
    TextureSlotParam { name: String, slot_index: u32 },
    /// Входные данные геометрии
    WorldPosition,
    WorldNormal,
    UvCoord,
    VertexColor,
    /// Выборка текстур
    Texture2DSample { uv_scale: f32 },
    TriplanarSample { sharpness: f32 },
    /// Математика и маски OpenWorld
    Add,
    Multiply,
    Lerp,
    Smoothstep { edge0: f32, edge1: f32 },
    SlopeMask,
    HeightMask { min_h: f32, max_h: f32 },
    /// Смешивание двух слоёв по маске (можно соединять цепочкой на N слоёв)
    LayerBlend,
    LayerMask { layer_index: u32 },
}

#[derive(Debug, Clone, Serialize, Deserialize, Reflect)]
pub struct MaterialNode {
    pub id: NodeId,
    pub title: String,
    pub pos: [f32; 2],
    pub kind: MaterialNodeKind,
    pub inputs: Vec<NodePin>,
    pub outputs: Vec<NodePin>,
}

/// Ассет базового материала (нодовый граф -> компилируется в WGSL шейдер)
#[derive(Debug, Clone, Serialize, Deserialize, Reflect)]
pub struct MaterialGraphAsset {
    pub name: String,
    pub nodes: Vec<MaterialNode>,
    pub links: Vec<MaterialLink>,
    pub next_id: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Reflect)]
pub struct LayerTextureSlot {
    pub label: String,
    pub path: Option<PathBuf>,
    pub fallback_tint: [f32; 3],
}

/// Инстанс материала: ссылается на граф и переопределяет параметры без перекомпиляции шейдера
#[derive(Debug, Clone, Serialize, Deserialize, Reflect)]
pub struct MaterialInstanceAsset {
    pub name: String,
    pub parent_graph: String,
    pub scalar_overrides: HashMap<String, f32>,
    pub vector_overrides: HashMap<String, [f32; 3]>,
    pub textures: Vec<LayerTextureSlot>,
}

/// Компонент на любой сущности сцены (чанк, скала, пещера, меш), задающий её материал
#[derive(Component, Debug, Clone, Serialize, Deserialize, Reflect)]
#[reflect(Component)]
pub struct AssignedMaterial {
    pub instance_name: String,
}

/// Реестр всех графов и инстансов материалов проекта
#[derive(Resource, Debug, Clone, Default)]
pub struct MaterialLibrary {
    pub graphs: HashMap<String, MaterialGraphAsset>,
    pub instances: HashMap<String, MaterialInstanceAsset>,
    pub active_graph_name: String,
    pub dirty_graphs: Vec<String>,
    pub dirty_instances: Vec<String>,
}
