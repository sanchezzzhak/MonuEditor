use super::PlantElementId;
use crate::engine::assets::AssetId;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Редактируемый исходник растения.
///
/// Идентификатор самого Plant Asset хранится в общем Asset Registry
/// (sidecar .meta.ron). Идентификаторы элементов внутри структуры
/// независимы от AssetId.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlantAsset {
    pub name: String,

    #[serde(default)]
    pub species_id: Option<String>,

    #[serde(default)]
    pub stems: Vec<Stem>,

    #[serde(default)]
    pub generation: GenerationParameters,

    #[serde(default)]
    pub graph_bindings: Vec<GraphBinding>,

    /// Ручные изменения хранятся отдельно от параметров генерации.
    #[serde(default)]
    pub manual_overrides: Vec<ManualOverride>,
}

impl PlantAsset {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            species_id: None,
            stems: Vec::new(),
            generation: GenerationParameters::default(),
            graph_bindings: Vec::new(),
            manual_overrides: Vec::new(),
        }
    }
}

/// Основной ствол. У одного растения может быть несколько Stem.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stem {
    pub id: PlantElementId,
    pub root_node_id: PlantElementId,

    #[serde(default)]
    pub nodes: Vec<PlantNode>,

    #[serde(default)]
    pub branches: Vec<Branch>,

    #[serde(default)]
    pub radius_profile: Vec<RadiusPoint>,

    #[serde(default = "default_up")]
    pub growth_direction: [f32; 3],

    #[serde(default)]
    pub length: f32,

    #[serde(default)]
    pub generation: GenerationParameters,

    #[serde(default)]
    pub state: PlantElementState,
}

impl Stem {
    pub fn new() -> Self {
        let root = PlantNode::new([0.0, 0.0, 0.0], default_up());
        Self {
            id: PlantElementId::new(),
            root_node_id: root.id,
            nodes: vec![root],
            branches: Vec::new(),
            radius_profile: Vec::new(),
            growth_direction: default_up(),
            length: 0.0,
            generation: GenerationParameters::default(),
            state: PlantElementState::default(),
        }
    }
}

impl Default for Stem {
    fn default() -> Self {
        Self::new()
    }
}

/// Ветвь любого порядка. Дочерние ветви образуют иерархию.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Branch {
    pub id: PlantElementId,

    /// Родительская ветвь; None означает, что ветвь прикреплена к Stem.
    #[serde(default)]
    pub parent_branch_id: Option<PlantElementId>,

    /// Узел родительского элемента, к которому прикреплена ветвь.
    pub attachment_node_id: PlantElementId,

    #[serde(default)]
    pub nodes: Vec<PlantNode>,

    #[serde(default)]
    pub children: Vec<Branch>,

    #[serde(default)]
    pub radius_profile: Vec<RadiusPoint>,

    #[serde(default = "default_up")]
    pub growth_direction: [f32; 3],

    #[serde(default)]
    pub length: f32,

    #[serde(default)]
    pub branch_angle: f32,

    #[serde(default)]
    pub generation: GenerationParameters,

    #[serde(default)]
    pub state: PlantElementState,
}

impl Branch {
    pub fn new(attachment_node_id: PlantElementId) -> Self {
        Self {
            id: PlantElementId::new(),
            parent_branch_id: None,
            attachment_node_id,
            nodes: Vec::new(),
            children: Vec::new(),
            radius_profile: Vec::new(),
            growth_direction: default_up(),
            length: 0.0,
            branch_angle: 0.0,
            generation: GenerationParameters::default(),
            state: PlantElementState::default(),
        }
    }
}

/// Структурный узел — точка на стволе или ветви, а не нода графа.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlantNode {
    pub id: PlantElementId,
    pub position: [f32; 3],

    #[serde(default = "default_up")]
    pub direction: [f32; 3],

    #[serde(default = "default_up")]
    pub tangent: [f32; 3],

    #[serde(default)]
    pub radius: f32,

    #[serde(default)]
    pub parent_node_id: Option<PlantElementId>,

    /// Ветви, прикреплённые к этому узлу.
    #[serde(default)]
    pub attached_branch_ids: Vec<PlantElementId>,
}

impl PlantNode {
    pub fn new(position: [f32; 3], direction: [f32; 3]) -> Self {
        Self {
            id: PlantElementId::new(),
            position,
            direction,
            tangent: direction,
            radius: 0.0,
            parent_node_id: None,
            attached_branch_ids: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RadiusPoint {
    /// Нормализованное положение вдоль элемента: 0.0..=1.0.
    pub t: f32,
    pub radius: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GenerationParameters {
    /// Seed влияет на генерацию, но не меняет уже сохранённые ручные данные.
    pub seed: u64,

    /// Биологический возраст как параметр генерации, не реальное время.
    pub age: f32,

    /// Расширяемые параметры встроенных и пользовательских генераторов.
    #[serde(default)]
    pub values: BTreeMap<String, f32>,
}

impl Default for GenerationParameters {
    fn default() -> Self {
        Self {
            seed: 1,
            age: 1.0,
            values: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LifeState {
    Alive,
    Dead,
}

impl Default for LifeState {
    fn default() -> Self {
        Self::Alive
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StructuralState {
    Intact,
    Damaged,
    Broken,
}

impl Default for StructuralState {
    fn default() -> Self {
        Self::Intact
    }
}

/// Биологическое состояние отделено от механической целостности.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct PlantElementState {
    pub life: LifeState,
    pub structure: StructuralState,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GraphBinding {
    pub graph_asset_id: AssetId,
    pub scope: GraphScope,

    /// Порядок выполнения среди графов одного уровня.
    #[serde(default)]
    pub order: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum GraphScope {
    Plant,
    Element {
        element_id: PlantElementId,
    },
    Batch {
        selector: BatchSelector,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct BatchSelector {
    #[serde(default)]
    pub element_kind: Option<PlantElementKind>,

    /// Порядок ветвления; None означает любой порядок.
    #[serde(default)]
    pub branch_order: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlantElementKind {
    Stem,
    Branch,
    Node,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ManualOverride {
    pub target_id: PlantElementId,
    pub operation: ManualEditOperation,
}

/// Дельты ручного редактирования. Они не смешиваются с параметрами графа.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ManualEditOperation {
    SetNodePosition { position: [f32; 3] },
    SetNodeRadius { radius: f32 },
    SetElementLength { length: f32 },
    SetGrowthDirection { direction: [f32; 3] },
    SuppressGeneratedElement,
}

fn default_up() -> [f32; 3] {
    [0.0, 1.0, 0.0]
}
