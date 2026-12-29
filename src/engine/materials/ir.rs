
use std::path::PathBuf;
use std::collections::{BTreeSet, HashMap};

use super::graph::{
    LayerBlendMode,
    LayerMaskSource,
    MaskCombineMode,
    MaterialDomain,
    MaterialLayerStack,
    MaterialLayerTextures,
    LayerStackDiagnostic,
    GraphDiagnostic,
    GraphDiagnosticSeverity,
    MaterialGraphAsset,
    MaterialNodeKind,
    NodeId,
    PinId,
    PinValueType,
};

/// Версия внутреннего формата Material IR.
pub const MATERIAL_IR_VERSION: u32 = 2;

pub type IrLayerId = u32;

/// Промежуточное представление текстуры.
#[derive(Debug, Clone, PartialEq)]
pub struct IrTexture {
    pub label: String,
    pub path: Option<PathBuf>,
    pub fallback_tint: [f32; 3],
}

/// Набор текстур слоя.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct IrLayerTextures {
    pub base_color: Option<IrTexture>,
    pub normal: Option<IrTexture>,
    pub roughness: Option<IrTexture>,
    pub metallic: Option<IrTexture>,
    pub ao: Option<IrTexture>,
    pub emissive: Option<IrTexture>,
    pub height: Option<IrTexture>,
}

/// Источник маски в IR.
#[derive(Debug, Clone, PartialEq)]
pub enum IrMaskSource {
    Height { min: f32, max: f32 },
    Slope { min: f32, max: f32 },
    Moisture { min: f32, max: f32 },
    Biome { tag: String },
    Paint { texture: Option<PathBuf> },
}

/// Способ объединения масок.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IrMaskCombineMode {
    Multiply,
    Add,
    Min,
    Max,
}

/// Кривая преобразования маски.
#[derive(Debug, Clone, PartialEq)]
pub struct IrMaskCurve {
    pub points: Vec<[f32; 2]>,
}

/// Маска слоя в промежуточном представлении.
#[derive(Debug, Clone, PartialEq)]
pub struct IrLayerMask {
    pub source: IrMaskSource,
    pub strength: f32,
    pub contrast: f32,
    pub inverted: bool,
    pub combine_mode: IrMaskCombineMode,
    pub curve: IrMaskCurve,
}

/// Промежуточное представление одного слоя.
#[derive(Debug, Clone, PartialEq)]
pub struct MaterialLayerIR {
    pub id: IrLayerId,
    pub name: String,
    pub auto_layer: bool,
    pub blend_mode: LayerBlendMode,
    pub uv_scale: [f32; 2],
    pub triplanar: bool,
    pub triplanar_sharpness: f32,

    pub macro_variation: bool,
    pub macro_uv_scale: f32,
    pub macro_distance: f32,

    pub textures: IrLayerTextures,
    pub masks: Vec<IrLayerMask>,
}

impl MaterialLayerIR {
    pub fn parameter_key(&self) -> String {
        format!("layer_{:08x}", self.id)
    }

    pub fn parameter_key_for(&self, parameter: &str) -> String {
        format!("{}.{}", self.parameter_key(), parameter)
    }
}

impl MaterialLayerIR {
    pub fn new(
        id: IrLayerId,
        name: String,
        auto_layer: bool,
        blend_mode: LayerBlendMode,
        uv_scale: [f32; 2],
        triplanar: bool,
        triplanar_sharpness: f32,
        macro_variation: bool,
        macro_uv_scale: f32,
        macro_distance: f32,
        textures: IrLayerTextures,
        masks: Vec<IrLayerMask>
    ) -> Self {
        Self {
            id,
            name,
            blend_mode,
            uv_scale,
            triplanar,
            triplanar_sharpness,
            macro_variation,
            macro_uv_scale,
            macro_distance,
            textures,
            masks,
            auto_layer
        }
    }
}

/// Промежуточное представление материала.
///
/// Содержит только активные слои.
/// Редакторские настройки кисти и Paintable сюда не попадают.
#[derive(Debug, Clone, PartialEq)]
pub struct MaterialIR {
    pub version: u32,
    pub name: String,
    pub layers: Vec<MaterialLayerIR>,
}

impl MaterialIR {
    /// Создаёт IR из проверенного Layer Stack.
    pub fn from_layer_stack(
        name: impl Into<String>,
        stack: &MaterialLayerStack,
    ) -> Result<Self, Vec<LayerStackDiagnostic>> {
        let diagnostics = stack.validate();

        if !diagnostics.is_empty() {
            return Err(diagnostics);
        }

        let layers = stack.layers
            .iter()
            .filter(|layer| layer.enabled)
            .map(|layer| MaterialLayerIR {
                id: layer.id,
                name: layer.name.clone(),
                auto_layer: layer.auto_layer,
                blend_mode: layer.blend_mode,
                uv_scale: layer.uv_scale,
                triplanar: layer.triplanar,
                triplanar_sharpness: layer.triplanar_sharpness,

                // Параметры Macro Variation принадлежат слою.
                macro_variation: layer.macro_variation,
                macro_uv_scale: layer.macro_uv_scale,
                macro_distance: layer.macro_distance,

                textures: IrLayerTextures::from(&layer.textures),
                masks: layer.masks.iter()
                .map(|mask| IrLayerMask {
                    source: match &mask.source {
                        LayerMaskSource::Height { min, max } =>
                            IrMaskSource::Height { min: *min, max: *max },
                        LayerMaskSource::Slope { min, max } =>
                            IrMaskSource::Slope { min: *min, max: *max },
                        LayerMaskSource::Moisture { min, max } =>
                            IrMaskSource::Moisture { min: *min, max: *max },
                        LayerMaskSource::Biome { tag } =>
                            IrMaskSource::Biome { tag: tag.clone() },
                        LayerMaskSource::Paint { texture } =>
                            IrMaskSource::Paint { texture: texture.clone() },
                    },
                    strength: mask.strength,
                    contrast: mask.contrast,
                    inverted: mask.inverted,
                    combine_mode: match mask.combine_mode {
                        MaskCombineMode::Multiply => IrMaskCombineMode::Multiply,
                        MaskCombineMode::Add => IrMaskCombineMode::Add,
                        MaskCombineMode::Min => IrMaskCombineMode::Min,
                        MaskCombineMode::Max => IrMaskCombineMode::Max,
                    },
                    curve: IrMaskCurve {
                        points: mask.curve.points.clone(),
                    },
                })
                .collect(),
            })
            .collect();

        Ok(Self {
            version: MATERIAL_IR_VERSION,
            name: name.into(),
            layers,
        })
    }
}


impl From<&MaterialLayerTextures> for IrLayerTextures {
    fn from(textures: &MaterialLayerTextures) -> Self {
        fn convert(
            slot: &Option<super::graph::LayerTextureSlot>,
        ) -> Option<IrTexture> {
            slot.as_ref().map(|texture| IrTexture {
                label: texture.label.clone(),
                path: texture.path.clone(),
                fallback_tint: texture.fallback_tint,
            })
        }

        Self {
            base_color: convert(&textures.base_color),
            normal: convert(&textures.normal),
            roughness: convert(&textures.roughness),
            metallic: convert(&textures.metallic),
            ao: convert(&textures.ao),
            emissive: convert(&textures.emissive),
            height: convert(&textures.height),
        }
    }
}


/// Тип значения в Material Graph IR.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IrValueType {
    Float,
    Vec2,
    Vec3,
    Vec4,
    TextureSlot,
    MaterialAttributes,
}

impl From<PinValueType> for IrValueType {
    fn from(value: PinValueType) -> Self {
        match value {
            PinValueType::Float => Self::Float,
            PinValueType::Vec2 => Self::Vec2,
            PinValueType::Vec3 => Self::Vec3,
            PinValueType::Vec4 => Self::Vec4,
            PinValueType::TextureSlot => Self::TextureSlot,
            PinValueType::MaterialAttributes => Self::MaterialAttributes,
        }
    }
}

/// Ссылка на результат другого узла.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct IrValueRef {
    pub node_id: NodeId,
    pub pin_id: PinId,
}

/// Привязка входного пина к результату другого узла.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IrInputBinding {
    pub pin_id: PinId,
    pub value_type: IrValueType,
    pub source: Option<IrValueRef>,
}

/// Выходной пин инструкции.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IrOutput {
    pub pin_id: PinId,
    pub value_type: IrValueType,
}

/// Операция Material Graph.
#[derive(Debug, Clone, PartialEq)]
pub enum IrInstructionKind {
    Output,

    ConstFloat(f32),
    ConstVec3([f32; 3]),

    ScalarParam {
        name: String,
        default: f32,
        min: f32,
        max: f32,
    },

    VectorParam {
        name: String,
        default: [f32; 3],
    },

    TextureSlotParam {
        name: String,
    },

    WorldPosition,
    WorldNormal,
    UvCoord,
    VertexColor,

    Texture2DSample {
        uv_scale: f32,
    },

    TriplanarSample {
        sharpness: f32,
    },

    Add,
    Multiply,
    Lerp,

    Smoothstep {
        edge0: f32,
        edge1: f32,
    },

    SlopeMask,

    HeightMask {
        min_h: f32,
        max_h: f32,
    },

    MakeMaterialAttributes,
    BreakMaterialAttributes,

    LayerBlend,

    LayerMask {
        layer_name: String,
    },

    WorldGrid {
        cell_size: f32,
        line_width: f32,
        base_color: [f32; 3],
        line_color: [f32; 3],
    },
}

/// Одна инструкция Material IR.
#[derive(Debug, Clone, PartialEq)]
pub struct IrInstruction {
    pub node_id: NodeId,
    pub kind: IrInstructionKind,
    pub inputs: Vec<IrInputBinding>,
    pub outputs: Vec<IrOutput>,
}

/// Промежуточное представление нодового графа.
#[derive(Debug, Clone, PartialEq)]
pub struct MaterialGraphIR {
    pub version: u32,
    pub name: String,
    pub output_node: NodeId,
    pub instructions: Vec<IrInstruction>,

    /// Общий стек слоёв графа, преобразованный в IR.
    pub layer_stack: MaterialIR,
    pub domain: MaterialDomain,
}

/// Результат оптимизации Material Graph IR.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct IrOptimizationStats {
    /// Количество выражений, заменённых константами.
    pub constants_folded: usize,
    /// Количество удалённых неиспользуемых инструкций.
    pub instructions_removed: usize,
}


impl MaterialGraphIR {
    /// Компилирует валидированный граф в последовательность IR-инструкций.
    ///
    /// Инструкции располагаются в топологическом порядке:
    /// зависимости всегда находятся раньше использующих их узлов.
    pub fn from_graph(
        graph: &MaterialGraphAsset,
    ) -> Result<Self, Vec<GraphDiagnostic>> {
        // Проверяем Layer Stack в соответствии с доменом материала.
        let stack_diagnostics = match graph.domain {
            MaterialDomain::Surface => graph.layer_stack.validate(),
            MaterialDomain::Terrain => graph.layer_stack.validate_terrain(),
        };

        if !stack_diagnostics.is_empty() {
            return Err(
                stack_diagnostics
                .into_iter()
                .map(|diagnostic| GraphDiagnostic {
                    severity: GraphDiagnosticSeverity::Error,
                    code: super::graph::GraphDiagnosticCode::InvalidNodeSchema,
                    message: diagnostic.message,
                    node_id: None,
                    pin_id: None,
                })
                .collect(),
            );
        }

        // Преобразуем Layer Stack в IR.
        let layer_stack = MaterialIR::from_layer_stack(
            graph.name.clone(),
            &graph.layer_stack,
        )
            .map_err(|diagnostics| {
                diagnostics
                .into_iter()
                .map(|diagnostic| GraphDiagnostic {
                    severity: GraphDiagnosticSeverity::Error,
                    code: super::graph::GraphDiagnosticCode::InvalidNodeSchema,
                    message: diagnostic.message,
                    node_id: None,
                    pin_id: None,
                })
                .collect::<Vec<_>>()
            })?;

        // Проверяем основной нодовый граф.
        let diagnostics = graph.validate();

        if diagnostics.iter().any(|diagnostic| {
            diagnostic.severity == GraphDiagnosticSeverity::Error
        }) {
            return Err(diagnostics);
        }

        // Строим граф зависимостей.
        let mut indegree: HashMap<NodeId, usize> = graph.nodes
            .iter()
            .map(|node| (node.id, 0))
            .collect();

        let mut adjacency: HashMap<NodeId, Vec<NodeId>> = HashMap::new();

        for link in &graph.links {
            *indegree.get_mut(&link.to_node).unwrap() += 1;

            adjacency
                .entry(link.from_node)
                .or_default()
                .push(link.to_node);
        }

        // Стабильная топологическая сортировка по NodeId.
        let mut ready = BTreeSet::new();

        for (&node_id, &degree) in &indegree {
            if degree == 0 {
                ready.insert(node_id);
            }
        }

        let nodes_by_id: HashMap<NodeId, _> = graph.nodes
            .iter()
            .map(|node| (node.id, node))
            .collect();

        let mut ordered_nodes = Vec::with_capacity(graph.nodes.len());

        while let Some(node_id) = ready.pop_first() {
            ordered_nodes.push(node_id);

            if let Some(dependents) = adjacency.get(&node_id) {
                for &dependent in dependents {
                    let degree = indegree.get_mut(&dependent).unwrap();
                    *degree -= 1;

                    if *degree == 0 {
                        ready.insert(dependent);
                    }
                }
            }
        }

        // Защита от циклических зависимостей.
        if ordered_nodes.len() != graph.nodes.len() {
            return Err(diagnostics);
        }

        // Создаём IR-инструкции в топологическом порядке.
        let mut instructions = Vec::with_capacity(ordered_nodes.len());

        for node_id in ordered_nodes {
            let node = nodes_by_id[&node_id];

            let kind = match &node.kind {
                MaterialNodeKind::Output =>
                    IrInstructionKind::Output,

                MaterialNodeKind::ConstFloat(value) =>
                    IrInstructionKind::ConstFloat(*value),

                MaterialNodeKind::ConstVec3(value) =>
                    IrInstructionKind::ConstVec3(*value),

                MaterialNodeKind::ScalarParam {
                    name,
                    default,
                    min,
                    max,
                } => IrInstructionKind::ScalarParam {
                    name: name.clone(),
                    default: *default,
                    min: *min,
                    max: *max,
                },

                MaterialNodeKind::VectorParam { name, default } =>
                    IrInstructionKind::VectorParam {
                        name: name.clone(),
                        default: *default,
                    },

                MaterialNodeKind::TextureSlotParam { name } =>
                    IrInstructionKind::TextureSlotParam {
                        name: name.clone(),
                    },

                MaterialNodeKind::WorldPosition =>
                    IrInstructionKind::WorldPosition,

                MaterialNodeKind::WorldNormal =>
                    IrInstructionKind::WorldNormal,

                MaterialNodeKind::UvCoord =>
                    IrInstructionKind::UvCoord,

                MaterialNodeKind::VertexColor =>
                    IrInstructionKind::VertexColor,

                MaterialNodeKind::Texture2DSample { uv_scale } =>
                    IrInstructionKind::Texture2DSample {
                        uv_scale: *uv_scale,
                    },

                MaterialNodeKind::TriplanarSample { sharpness } =>
                    IrInstructionKind::TriplanarSample {
                        sharpness: *sharpness,
                    },

                MaterialNodeKind::Add =>
                    IrInstructionKind::Add,

                MaterialNodeKind::Multiply =>
                    IrInstructionKind::Multiply,

                MaterialNodeKind::Lerp =>
                    IrInstructionKind::Lerp,

                MaterialNodeKind::Smoothstep { edge0, edge1 } =>
                    IrInstructionKind::Smoothstep {
                        edge0: *edge0,
                        edge1: *edge1,
                    },

                MaterialNodeKind::SlopeMask =>
                    IrInstructionKind::SlopeMask,

                MaterialNodeKind::HeightMask { min_h, max_h } =>
                    IrInstructionKind::HeightMask {
                        min_h: *min_h,
                        max_h: *max_h,
                    },

                MaterialNodeKind::MakeMaterialAttributes =>
                    IrInstructionKind::MakeMaterialAttributes,

                MaterialNodeKind::BreakMaterialAttributes =>
                    IrInstructionKind::BreakMaterialAttributes,

                MaterialNodeKind::LayerBlend =>
                    IrInstructionKind::LayerBlend,

                MaterialNodeKind::LayerMask { layer_name } =>
                    IrInstructionKind::LayerMask {
                        layer_name: layer_name.clone(),
                    },

                MaterialNodeKind::WorldGrid {
                    cell_size,
                    line_width,
                    base_color,
                    line_color,
                } => IrInstructionKind::WorldGrid {
                    cell_size: *cell_size,
                    line_width: *line_width,
                    base_color: *base_color,
                    line_color: *line_color,
                },
            };

            // Сохраняем связи входных пинов.
            let inputs = node.inputs
                .iter()
                .map(|pin| {
                    let source = graph.links
                        .iter()
                        .find(|link| {
                            link.to_node == node_id
                            && link.to_pin == pin.id
                        })
                        .map(|link| IrValueRef {
                            node_id: link.from_node,
                            pin_id: link.from_pin,
                        });

                    IrInputBinding {
                        pin_id: pin.id,
                        value_type: pin.value_type.into(),
                        source,
                    }
                })
                .collect();

            // Сохраняем выходные пины.
            let outputs = node.outputs
                .iter()
                .map(|pin| IrOutput {
                    pin_id: pin.id,
                    value_type: pin.value_type.into(),
                })
                .collect();

            instructions.push(IrInstruction {
                node_id,
                kind,
                inputs,
                outputs,
            });
        }

        let output_node = graph.nodes
            .iter()
            .find(|node| matches!(node.kind, MaterialNodeKind::Output))
            .expect("Validated graph must contain Output")
            .id;

        Ok(Self {
            version: MATERIAL_IR_VERSION,
            name: graph.name.clone(),
            domain: graph.domain,
            output_node,
            instructions,
            layer_stack,
        })
    }

    /// Оптимизирует IR, не изменяя исходный Material Graph.
    ///
    /// Порядок:
    /// 1. Сворачивает поддерживаемые константные Float-выражения.
    /// 2. Удаляет инструкции, не влияющие на Output.

    pub fn optimize(&mut self) -> IrOptimizationStats {
        let mut stats = IrOptimizationStats::default();

        let mut float_constants: HashMap<IrValueRef, f32> = HashMap::new();
        let mut vec3_constants: HashMap<IrValueRef, [f32; 3]> = HashMap::new();
        // MaterialAttributes не сворачивается в константу на этом этапе:
        // MakeMaterialAttributes и BreakMaterialAttributes сохраняются как
        // типизированные инструкции для последующего WESL codegen.
        // Их зависимости учитываются общей процедурой удаления неиспользуемых
        // инструкций ниже — через IrInputBinding::source.
        for instruction in &mut self.instructions {
            // Свёртка скалярных выражений.
            let folded_float = match &instruction.kind {
                IrInstructionKind::Add => {
                    let a = float_input(instruction, 0, &float_constants);
                    let b = float_input(instruction, 1, &float_constants);
                    a.zip(b).map(|(a, b)| a + b)
                }

                IrInstructionKind::Multiply => {
                    let a = float_input(instruction, 0, &float_constants);
                    let b = float_input(instruction, 1, &float_constants);
                    a.zip(b).map(|(a, b)| a * b)
                }

                IrInstructionKind::Lerp => {
                    let a = float_input(instruction, 0, &float_constants);
                    let b = float_input(instruction, 1, &float_constants);
                    let t = float_input(instruction, 2, &float_constants);

                    a.zip(b)
                    .zip(t)
                    .map(|((a, b), t)| a + (b - a) * t)
                }

                IrInstructionKind::Smoothstep { edge0, edge1 } => {
                    let edge0 = *edge0;
                    let edge1 = *edge1;

                    float_input(instruction, 0, &float_constants)
                    .filter(|_| edge0 < edge1)
                    .map(|value| {
                        let t = ((value - edge0) / (edge1 - edge0))
                            .clamp(0.0, 1.0);

                        t * t * (3.0 - 2.0 * t)
                    })
                }

                _ => None,
            };

            if let Some(value) = folded_float.filter(|value| value.is_finite()) {
                if instruction.outputs.first().is_some_and(|output| {
                    output.value_type == IrValueType::Float
                }) {
                    instruction.kind = IrInstructionKind::ConstFloat(value);
                    instruction.inputs.clear();
                    stats.constants_folded += 1;
                }
            }

            // Свёртка векторных выражений Vec3.
            let folded_vec3 = match &instruction.kind {
                IrInstructionKind::Add => {
                    let a = vec3_input(instruction, 0, &vec3_constants);
                    let b = vec3_input(instruction, 1, &vec3_constants);

                    a.zip(b).map(|(a, b)| [
                        a[0] + b[0],
                        a[1] + b[1],
                        a[2] + b[2],
                    ])
                }

                IrInstructionKind::Multiply => {
                    let a = vec3_input(instruction, 0, &vec3_constants);
                    let b = vec3_input(instruction, 1, &vec3_constants);

                    a.zip(b).map(|(a, b)| [
                        a[0] * b[0],
                        a[1] * b[1],
                        a[2] * b[2],
                    ])
                }

                _ => None,
            };

            if let Some(value) = folded_vec3.filter(|value| {
                value.iter().all(|component| component.is_finite())
            }) {
                if instruction.outputs.first().is_some_and(|output| {
                    output.value_type == IrValueType::Vec3
                }) {
                    instruction.kind = IrInstructionKind::ConstVec3(value);
                    instruction.inputs.clear();
                    stats.constants_folded += 1;
                }
            }

            // Регистрируем Float-константы.
            if let IrInstructionKind::ConstFloat(value) = &instruction.kind {
                if let Some(output) = instruction.outputs.first() {
                    if output.value_type == IrValueType::Float {
                        float_constants.insert(
                            IrValueRef {
                                node_id: instruction.node_id,
                                pin_id: output.pin_id,
                            },
                            *value,
                        );
                    }
                }
            }

            // Регистрируем Vec3-константы.
            if let IrInstructionKind::ConstVec3(value) = &instruction.kind {
                if let Some(output) = instruction.outputs.first() {
                    if output.value_type == IrValueType::Vec3 {
                        vec3_constants.insert(
                            IrValueRef {
                                node_id: instruction.node_id,
                                pin_id: output.pin_id,
                            },
                            *value,
                        );
                    }
                }
            }
        }

        // Удаляем инструкции, не влияющие на Output.
        let output_node = self.instructions
            .iter()
            .find(|instruction| {
                matches!(&instruction.kind, IrInstructionKind::Output)
            })
            .map(|instruction| instruction.node_id);

        if let Some(output_node) = output_node {
            let mut required = BTreeSet::new();
            let mut pending = vec![output_node];

            while let Some(node_id) = pending.pop() {
                if !required.insert(node_id) {
                    continue;
                }

                if let Some(instruction) = self.instructions
                    .iter()
                    .find(|instruction| instruction.node_id == node_id)
                {
                    for input in &instruction.inputs {
                        if let Some(source) = input.source {
                            pending.push(source.node_id);
                        }
                    }
                }
            }

            let before = self.instructions.len();

            self.instructions.retain(|instruction| {
                required.contains(&instruction.node_id)
            });

            stats.instructions_removed = before - self.instructions.len();
        }

        stats
    }

}

/// Возвращает значение входа, если он подключён к известной Float-константе.
fn float_input(
    instruction: &IrInstruction,
    input_index: usize,
    constants: &HashMap<IrValueRef, f32>,
) -> Option<f32> {
    let input = instruction.inputs.get(input_index)?;

    if input.value_type != IrValueType::Float {
        return None;
    }

    let source = input.source?;
    constants.get(&source).copied()
}


/// Возвращает значение входа, если он подключён к известной Vec3-константе.
fn vec3_input(
    instruction: &IrInstruction,
    input_index: usize,
    constants: &HashMap<IrValueRef, [f32; 3]>,
) -> Option<[f32; 3]> {
    let input = instruction.inputs.get(input_index)?;

    if input.value_type != IrValueType::Vec3 {
        return None;
    }

    let source = input.source?;
    constants.get(&source).copied()
}
