use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

pub type NodeId = u32;
pub type PinId = u32;

/// A diagnostic produced while validating a material graph.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphDiagnostic {
    pub severity: GraphDiagnosticSeverity,
    pub code: GraphDiagnosticCode,
    pub message: String,
    pub node_id: Option<NodeId>,
    pub pin_id: Option<PinId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraphDiagnosticSeverity {
    Warning,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraphDiagnosticCode {
    DuplicateNodeId,
    DuplicatePinId,
    MissingOutput,
    MultipleOutputs,
    MissingNode,
    MissingPin,
    InvalidPinDirection,
    PinOwnerMismatch,
    IncompatiblePinTypes,
    DuplicateLink,
    InputAlreadyConnected,
    CycleDetected,
    InvalidParameterRange,
    InvalidNumericValue,
}

impl GraphDiagnostic {
    fn error(code: GraphDiagnosticCode, message: impl Into<String>, node_id: Option<NodeId>, pin_id: Option<PinId>) -> Self {
        Self { severity: GraphDiagnosticSeverity::Error, code, message: message.into(), node_id, pin_id }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GraphConnectionError {
    MissingNode(NodeId),
    MissingOutputPin { node: NodeId, index: usize },
    MissingInputPin { node: NodeId, index: usize },
    IncompatibleTypes { from: PinValueType, to: PinValueType },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GraphConnectError {
    MissingSourceNode,
    MissingTargetNode,
    MissingSourcePin,
    MissingTargetPin,
    SourcePinIsInput,
    TargetPinIsOutput,
    IncompatibleTypes { source: PinValueType, target: PinValueType },
    CycleDetected,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Reflect)]
pub enum PinValueType {
    Float,
    Vec2,
    Vec3,
    Vec4,
    TextureSlot,
}

impl PinValueType {
    pub const fn can_connect_to(self, target: Self) -> bool {
        match (self, target) {
            (Self::Float, Self::Float)
                | (Self::Vec2, Self::Vec2)
                | (Self::Vec3, Self::Vec3)
                | (Self::Vec4, Self::Vec4)
                | (Self::TextureSlot, Self::TextureSlot)
                | (Self::Float, Self::Vec2)
                | (Self::Float, Self::Vec3)
                | (Self::Vec3, Self::Float) => true,
            _ => false,
        }
    }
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Reflect)]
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


impl MaterialGraphAsset {
    pub fn try_connect(
        &mut self,
        from_node: NodeId,
        from_pin: PinId,
        to_node: NodeId,
        to_pin: PinId,
    ) -> Result<(), GraphConnectError> {
        let source = self
            .nodes
            .iter()
            .find(|node| node.id == from_node)
            .ok_or(GraphConnectError::MissingSourceNode)?;

        let source_pin = source
            .outputs
            .iter()
            .find(|pin| pin.id == from_pin)
            .ok_or(GraphConnectError::MissingSourcePin)?;

        if source_pin.is_output == false {
            return Err(GraphConnectError::SourcePinIsInput);
        }

        let source_type = source_pin.value_type;

        let target = self
            .nodes
            .iter()
            .find(|node| node.id == to_node)
            .ok_or(GraphConnectError::MissingTargetNode)?;

        let target_pin = target
            .inputs
            .iter()
            .find(|pin| pin.id == to_pin)
            .ok_or(GraphConnectError::MissingTargetPin)?;

        if target_pin.is_output {
            return Err(GraphConnectError::TargetPinIsOutput);
        }

        let target_type = target_pin.value_type;

        if !source_type.can_connect_to(target_type) {
            return Err(GraphConnectError::IncompatibleTypes {
                source: source_type,
                target: target_type,
            });
        }

        // Проверяем, не создаст ли новое соединение цикл.
        // При этом исключаем старое соединение с тем же входным пином,
        // поскольку оно будет заменено ниже.

        let mut pending = vec![to_node];
        let mut visited = std::collections::HashSet::new();

        let mut creates_cycle = from_node == to_node;

        while let Some(node_id) = pending.pop() {
            if node_id == from_node {
                creates_cycle = true;
                break;
            }

            if !visited.insert(node_id) {
                continue;
            }

            for link in &self.links {
                if link.to_pin != to_pin && link.from_node == node_id {
                    pending.push(link.to_node);
                }
            }
        }

        if creates_cycle {
            return Err(GraphConnectError::CycleDetected);
        }

        // Один вход — одно соединение.
        self.links.retain(|link| link.to_pin != to_pin);

        self.links.push(MaterialLink {
            from_node,
            from_pin,
            to_node,
            to_pin,
        });

        Ok(())
    }


    /// Validate graph structure before compilation or saving.
    /// This is deliberately non-mutating so the editor can display all diagnostics.
    pub fn validate(&self) -> Vec<GraphDiagnostic> {
        use GraphDiagnosticCode as Code;
        let mut diagnostics = Vec::new();
        let mut node_ids = std::collections::HashSet::new();
        let mut pin_owners: HashMap<PinId, (NodeId, bool, PinValueType)> = HashMap::new();
        let mut output_count = 0usize;

        for node in &self.nodes {
            if !node_ids.insert(node.id) {
                diagnostics.push(GraphDiagnostic::error(Code::DuplicateNodeId, format!("Duplicate node id {}", node.id), Some(node.id), None));
            }
            if matches!(node.kind, MaterialNodeKind::Output) { output_count += 1; }
            for (pins, is_output) in [(&node.inputs, false), (&node.outputs, true)] {
                for pin in pins {
                    if pin.is_output != is_output {
                        diagnostics.push(GraphDiagnostic::error(Code::InvalidPinDirection, format!("Pin '{}' has an incorrect direction", pin.name), Some(node.id), Some(pin.id)));
                    }
                    if pin_owners.insert(pin.id, (node.id, is_output, pin.value_type)).is_some() {
                        diagnostics.push(GraphDiagnostic::error(Code::DuplicatePinId, format!("Duplicate pin id {}", pin.id), Some(node.id), Some(pin.id)));
                    }
                }
            }
            match &node.kind {
                MaterialNodeKind::ScalarParam { name, min, max, default } => {
                    if !min.is_finite() || !max.is_finite() || !default.is_finite() {
                        diagnostics.push(GraphDiagnostic::error(Code::InvalidNumericValue, format!("Scalar parameter '{name}' contains a non-finite value"), Some(node.id), None));
                    } else if min > max || default < min || default > max {
                        diagnostics.push(GraphDiagnostic::error(Code::InvalidParameterRange, format!("Scalar parameter '{name}' has an invalid range/default"), Some(node.id), None));
                    }
                }
                MaterialNodeKind::ConstFloat(value) if !value.is_finite() => diagnostics.push(GraphDiagnostic::error(Code::InvalidNumericValue, "Float constant is not finite", Some(node.id), None)),
                MaterialNodeKind::ConstVec3(value) if value.iter().any(|v| !v.is_finite()) => diagnostics.push(GraphDiagnostic::error(Code::InvalidNumericValue, "Vector constant contains a non-finite value", Some(node.id), None)),
                MaterialNodeKind::HeightMask { min_h, max_h } if !min_h.is_finite() || !max_h.is_finite() || min_h >= max_h => diagnostics.push(GraphDiagnostic::error(Code::InvalidParameterRange, "HeightMask requires finite min_h < max_h", Some(node.id), None)),
                MaterialNodeKind::Smoothstep { edge0, edge1 } if !edge0.is_finite() || !edge1.is_finite() || edge0 >= edge1 => diagnostics.push(GraphDiagnostic::error(Code::InvalidParameterRange, "Smoothstep requires finite edge0 < edge1", Some(node.id), None)),
                _ => {}
            }
        }

        match output_count {
            0 => diagnostics.push(GraphDiagnostic::error(Code::MissingOutput, "Material graph has no Output node", None, None)),
            1 => {}
            _ => diagnostics.push(GraphDiagnostic::error(Code::MultipleOutputs, "Material graph must contain exactly one Output node", None, None)),
        }

        let mut seen_links = std::collections::HashSet::new();
        let mut connected_inputs = std::collections::HashSet::new();
        let mut adjacency: HashMap<NodeId, Vec<NodeId>> = HashMap::new();
        for link in &self.links {
            if !seen_links.insert((link.from_pin, link.to_pin)) {
                diagnostics.push(GraphDiagnostic::error(Code::DuplicateLink, "Duplicate material link", Some(link.to_node), Some(link.to_pin)));
            }
            let Some(from_node) = self.nodes.iter().find(|node| node.id == link.from_node) else {
                diagnostics.push(GraphDiagnostic::error(Code::MissingNode, format!("Source node {} does not exist", link.from_node), Some(link.from_node), Some(link.from_pin)));
                continue;
            };
            let Some(to_node) = self.nodes.iter().find(|node| node.id == link.to_node) else {
                diagnostics.push(GraphDiagnostic::error(Code::MissingNode, format!("Target node {} does not exist", link.to_node), Some(link.to_node), Some(link.to_pin)));
                continue;
            };
            let Some(&(owner, is_output, from_type)) = pin_owners.get(&link.from_pin) else {
                diagnostics.push(GraphDiagnostic::error(Code::MissingPin, format!("Source pin {} does not exist", link.from_pin), Some(link.from_node), Some(link.from_pin)));
                continue;
            };
            if owner != from_node.id {
                diagnostics.push(GraphDiagnostic::error(Code::PinOwnerMismatch, "Source pin does not belong to source node", Some(link.from_node), Some(link.from_pin)));
                continue;
            }
            if !is_output {
                diagnostics.push(GraphDiagnostic::error(Code::InvalidPinDirection, "A link must start at an output pin", Some(link.from_node), Some(link.from_pin)));
                continue;
            }
            let Some(&(owner, is_output, to_type)) = pin_owners.get(&link.to_pin) else {
                diagnostics.push(GraphDiagnostic::error(Code::MissingPin, format!("Target pin {} does not exist", link.to_pin), Some(link.to_node), Some(link.to_pin)));
                continue;
            };
            if owner != to_node.id {
                diagnostics.push(GraphDiagnostic::error(Code::PinOwnerMismatch, "Target pin does not belong to target node", Some(link.to_node), Some(link.to_pin)));
                continue;
            }
            if is_output {
                diagnostics.push(GraphDiagnostic::error(Code::InvalidPinDirection, "A link must end at an input pin", Some(link.to_node), Some(link.to_pin)));
                continue;
            }
            if !connected_inputs.insert(link.to_pin) {
                diagnostics.push(GraphDiagnostic::error(Code::InputAlreadyConnected, "Input pin has more than one incoming link", Some(link.to_node), Some(link.to_pin)));
            }
            let compatible = from_type == to_type
                || matches!((from_type, to_type), (PinValueType::Float, PinValueType::Vec2 | PinValueType::Vec3) | (PinValueType::Vec3, PinValueType::Float));
            if !compatible {
                diagnostics.push(GraphDiagnostic::error(Code::IncompatiblePinTypes, format!("Cannot connect {from_type:?} to {to_type:?}"), Some(link.to_node), Some(link.to_pin)));
            }
            adjacency.entry(link.from_node).or_default().push(link.to_node);
        }

        // Detect cycles across the whole graph, including disconnected subgraphs.
        fn visit(node: NodeId, adjacency: &HashMap<NodeId, Vec<NodeId>>, temporary: &mut std::collections::HashSet<NodeId>, permanent: &mut std::collections::HashSet<NodeId>) -> bool {
            if permanent.contains(&node) { return false; }
            if !temporary.insert(node) { return true; }
            if adjacency.get(&node).is_some_and(|next| next.iter().any(|&child| visit(child, adjacency, temporary, permanent))) { return true; }
            temporary.remove(&node);
            permanent.insert(node);
            false
        }
        let mut temporary = std::collections::HashSet::new();
        let mut permanent = std::collections::HashSet::new();
        if self.nodes.iter().any(|node| visit(node.id, &adjacency, &mut temporary, &mut permanent)) {
            diagnostics.push(GraphDiagnostic::error(Code::CycleDetected, "Material graph contains a cycle", None, None));
        }

        diagnostics
    }

    pub fn is_valid(&self) -> bool {
        !self.validate().iter().any(|d| d.severity == GraphDiagnosticSeverity::Error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_presets_are_structurally_valid() {
        assert!(MaterialGraphAsset::preset_default_pbr().is_valid());
        assert!(MaterialGraphAsset::preset_openworld_triplanar().is_valid());
    }

    #[test]
    fn validation_reports_missing_output() {
        let graph = MaterialGraphAsset {
            name: "NoOutput".into(),
            nodes: Vec::new(),
            links: Vec::new(),
            next_id: 1,
        };
        assert!(graph.validate().iter().any(|d| d.code == GraphDiagnosticCode::MissingOutput));
    }

    #[test]
    fn validation_reports_incompatible_link_types() {
        let mut graph = MaterialGraphAsset::empty("BadLink");
        let output = graph.nodes[0].id;
        let uv = graph.add_node([0.0, 0.0], MaterialNodeKind::UvCoord);
        // Output Metallic is Float; UV is Vec2 and has no implicit conversion.
        let from_pin = graph.nodes.iter().find(|node| node.id == uv).unwrap().outputs[0].id;
        let to_pin = graph.nodes.iter().find(|node| node.id == output).unwrap().inputs[2].id;
        graph.links.push(MaterialLink { from_node: uv, from_pin, to_node: output, to_pin });
        assert!(graph.validate().iter().any(|d| d.code == GraphDiagnosticCode::IncompatiblePinTypes));
    }

    #[test]
    fn checked_connection_rejects_incompatible_types() {
        let mut graph = MaterialGraphAsset::empty("CheckedConnection");
        let output = graph.nodes[0].id;
        let uv = graph.add_node([0.0, 0.0], MaterialNodeKind::UvCoord);

        assert!(matches!(
            graph.try_connect_by_index(uv, 0, output, 2),
            Err(GraphConnectError::IncompatibleTypes { .. })
        ));

        assert!(graph.links.is_empty());
    }

    #[test]
    fn validation_reports_cycles() {
        let mut graph = MaterialGraphAsset::empty("Cycle");

        let a = graph.add_node([0.0, 0.0], MaterialNodeKind::Add);
        let b = graph.add_node([100.0, 0.0], MaterialNodeKind::Add);

        let node_a = graph.nodes.iter().find(|node| node.id == a).unwrap();
        let node_b = graph.nodes.iter().find(|node| node.id == b).unwrap();

        let a_output = node_a.outputs[0].id;
        let a_input = node_a.inputs[0].id;

        let b_output = node_b.outputs[0].id;
        let b_input = node_b.inputs[0].id;

        // Намеренно создаём цикл напрямую:
        // обычный try_connect должен такие соединения отклонять.
        graph.links.push(MaterialLink {
            from_node: a,
            from_pin: a_output,
            to_node: b,
            to_pin: b_input,
        });

        graph.links.push(MaterialLink {
            from_node: b,
            from_pin: b_output,
            to_node: a,
            to_pin: a_input,
        });

        assert!(
            graph
            .validate()
            .iter()
            .any(|d| d.code == GraphDiagnosticCode::CycleDetected)
        );
    }
}

#[cfg(test)]
mod serialization_tests {
    use super::*;

    #[test]
    fn material_graph_ron_roundtrip() {
        // Создаём граф.
        let mut graph = MaterialGraphAsset::empty("TestMaterial");

        let output = graph.nodes[0].id;

        let roughness = graph.add_node(
            [120.0, 210.0],
            MaterialNodeKind::ScalarParam {
                name: "Roughness".into(),
                default: 0.75,
                min: 0.05,
                max: 1.0,
            },
        );

        // Создаём соединение.
        graph.connect(roughness, 0, output, 1);

        // Запоминаем исходное содержимое.
        let original = serde_json::to_value(&graph).unwrap();

        // Сохраняем в RON.
        let serialized = ron::to_string(&graph).unwrap();

        // Загружаем обратно.
        let restored: MaterialGraphAsset =
            ron::from_str(&serialized).unwrap();

        // Сравниваем содержимое.
        let restored_value =
            serde_json::to_value(&restored).unwrap();

        assert_eq!(original, restored_value);
    }

    #[test]
    fn material_graph_json_roundtrip() {
        let graph = MaterialGraphAsset::preset_default_pbr();

        let serialized = serde_json::to_string_pretty(&graph).unwrap();

        let restored: MaterialGraphAsset =
            serde_json::from_str(&serialized).unwrap();

        assert_eq!(
            serde_json::to_value(&graph).unwrap(),
            serde_json::to_value(&restored).unwrap()
        );
    }
}
