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
    /// Антиалиасинговая сетка в мировых координатах.
    WorldGrid {
        cell_size: f32,
        line_width: f32,
        base_color: [f32; 3],
        line_color: [f32; 3],
    },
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

/// Максимальное количество слоёв в одном материале.
pub const MAX_MATERIAL_LAYERS: usize = 32;

pub type MaterialLayerId = u32;

/// Режим смешивания слоёв.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Reflect)]
pub enum LayerBlendMode {
    Normal,
    Add,
    Multiply,
    Height,
}

/// Источник маски слоя.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Reflect)]
pub enum LayerMaskSource {
    Height {
        min: f32,
        max: f32,
    },
    Slope {
        min: f32,
        max: f32,
    },
    Moisture {
        min: f32,
        max: f32,
    },
    Paint {
        texture: Option<PathBuf>,
    },
}


/// Способ объединения текущей маски с предыдущим результатом.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, Reflect)]
pub enum MaskCombineMode {
    /// Пересечение масок: A * B.
    #[default]
    Multiply,
    /// Сложение с ограничением результата до 1.
    Add,
    /// Минимум двух масок.
    Min,
    /// Максимум двух масок.
    Max,
}

/// Настройки маски слоя.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Reflect)]
pub struct LayerMask {
    pub source: LayerMaskSource,
    pub strength: f32,
    pub contrast: f32,
    pub inverted: bool,

    #[serde(default)]
    pub combine_mode: MaskCombineMode,
    #[serde(default)]
    pub curve: MaskCurve,
}

impl LayerMask {
    /// Вычисляет значение маски в диапазоне 0..=1.
    pub fn evaluate(&self, inputs: LayerMaskInputs) -> f32 {
        let value = match &self.source {
            LayerMaskSource::Height { min, max } => {
                smoothstep(*min, *max, inputs.height)
            }
            LayerMaskSource::Slope { min, max } => {
                smoothstep(*min, *max, inputs.slope)
            }
            LayerMaskSource::Moisture { min, max } => {
                smoothstep(*min, *max, inputs.moisture)
            }
            LayerMaskSource::Paint { .. } => {
                if inputs.paint.is_finite() {
                    inputs.paint.clamp(0.0, 1.0)
                } else {
                    0.0
                }
            }
        };


        if !self.strength.is_finite()
            || !(0.0..=1.0).contains(&self.strength)
            || !self.contrast.is_finite()
            || self.contrast <= 0.0
        {
            return 0.0;
        }

        // Кривая
        let mut result = self.curve.evaluate(value);
        // Инверт
        if self.inverted {
            result = 1.0 - result;
        }
        // Контраст задаётся как степень значения маски.
        result = result.powf(self.contrast);
        // Strength = 0 полностью отключает влияние маски.
        result = 1.0 + (result - 1.0) * self.strength;

        result.clamp(0.0, 1.0)
    }
}

/// Плавное нормализованное преобразование диапазона в 0..=1.
fn smoothstep(min: f32, max: f32, value: f32) -> f32 {
    if !min.is_finite()
        || !max.is_finite()
        || !value.is_finite()
        || min >= max
    {
        return 0.0;
    }

    let t = ((value - min) / (max - min)).clamp(0.0, 1.0);

    t * t * (3.0 - 2.0 * t)
}

/// Значения, поступающие в систему масок от Terrain или Mesh.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct LayerMaskInputs {
    pub height: f32,
    pub slope: f32,
    pub moisture: f32,

    /// Значение ручной маски в диапазоне 0..=1.
    pub paint: f32,
}


/// Операция, выполняемая кистью над маской.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Reflect)]
pub enum PaintBlendMode {
    /// Увеличивает значение маски.
    Add,
    /// Уменьшает значение маски.
    Subtract,
    /// Заменяет значение маски значением кисти.
    Replace,
}

/// Настройки кисти для рисования масок.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Reflect)]
pub struct PaintBrushSettings {
    /// Радиус кисти относительно короткой стороны текстуры.
    /// Диапазон: (0.0, 1.0].
    pub radius: f32,

    /// Жёсткость края: 0.0 — мягкий, 1.0 — жёсткий.
    pub hardness: f32,

    /// Общая непрозрачность кисти.
    pub opacity: f32,

    /// Интенсивность нанесения за один проход.
    pub flow: f32,

    /// Расстояние между отпечатками кисти относительно радиуса.
    pub spacing: f32,

    pub mode: PaintBlendMode,
}

impl Default for PaintBrushSettings {
    fn default() -> Self {
        Self {
            radius: 0.02,
            hardness: 0.8,
            opacity: 1.0,
            flow: 1.0,
            spacing: 0.15,
            mode: PaintBlendMode::Add,
        }
    }
}

impl PaintBrushSettings {
    pub fn is_valid(&self) -> bool {
        self.radius.is_finite()
        && self.radius > 0.0
        && self.radius <= 1.0
        && self.hardness.is_finite()
        && (0.0..=1.0).contains(&self.hardness)
        && self.opacity.is_finite()
        && (0.0..=1.0).contains(&self.opacity)
        && self.flow.is_finite()
        && (0.0..=1.0).contains(&self.flow)
        && self.spacing.is_finite()
        && self.spacing > 0.0
        && self.spacing <= 1.0
    }
}

/// Одна точка траектории кисти.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Reflect)]
pub struct PaintStrokePoint {
    /// Координаты UV в диапазоне 0..=1.
    pub uv: [f32; 2],

    /// Нажим пера или мыши в диапазоне 0..=1.
    pub pressure: f32,
}

impl PaintStrokePoint {
    pub fn is_valid(&self) -> bool {
        self.uv.iter().all(|v| v.is_finite() && (0.0..=1.0).contains(v))
        && self.pressure.is_finite()
        && (0.0..=1.0).contains(&self.pressure)
    }
}

/// Один законченный мазок кисти.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Reflect)]
pub struct PaintStroke {
    pub settings: PaintBrushSettings,
    pub points: Vec<PaintStrokePoint>,
}

impl PaintStroke {
    pub fn is_valid(&self) -> bool {
        self.settings.is_valid()
        && !self.points.is_empty()
        && self.points.iter().all(PaintStrokePoint::is_valid)
    }
}

/// Текстурные каналы слоя.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, Reflect)]
pub struct MaterialLayerTextures {
    pub base_color: Option<LayerTextureSlot>,
    pub normal: Option<LayerTextureSlot>,
    pub roughness: Option<LayerTextureSlot>,
    pub metallic: Option<LayerTextureSlot>,
    pub ao: Option<LayerTextureSlot>,
    pub emissive: Option<LayerTextureSlot>,
}

/// Отдельный слой материала.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Reflect)]
pub struct MaterialLayer {
    pub id: MaterialLayerId,
    pub name: String,

    /// Включён ли слой при вычислении материала.
    pub enabled: bool,

    /// Разрешено ли рисование маски вручную.
    pub paintable: bool,

    pub blend_mode: LayerBlendMode,

    /// Масштаб UV по двум осям.
    pub uv_scale: [f32; 2],

    pub triplanar: bool,
    pub triplanar_sharpness: f32,

    pub textures: MaterialLayerTextures,
    pub masks: Vec<LayerMask>,
}

impl MaterialLayer {
    /// Вычисляет итоговый вес всех масок слоя.
    ///
    /// Если масок нет, слой полностью влияет на материал.
    pub fn evaluate_mask(&self, inputs: LayerMaskInputs) -> f32 {
        let mut result: Option<f32> = None;

        for mask in &self.masks {
            let value = mask.evaluate(inputs);

            result = Some(match result {
                None => value,
                Some(previous) => {
                    let combined = match mask.combine_mode {
                        MaskCombineMode::Multiply => previous * value,
                        MaskCombineMode::Add => previous + value,
                        MaskCombineMode::Min => previous.min(value),
                        MaskCombineMode::Max => previous.max(value),
                    };

                    combined.clamp(0.0, 1.0)
                }
            });
        }

        result.unwrap_or(1.0)
    }
}

/// Набор слоёв одного материала.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, Reflect)]
pub struct MaterialLayerStack {
    pub layers: Vec<MaterialLayer>,
    pub next_id: MaterialLayerId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MaterialLayerStackError {
    CapacityReached,
    EmptyName,
    IdSpaceExhausted,
    LayerNotFound(MaterialLayerId),
    IndexOutOfBounds {
        index: usize,
        len: usize,
    },
}

impl MaterialLayerStack {
    /// Проверяет структуру и параметры всех слоёв.
    pub fn validate(&self) -> Vec<LayerStackDiagnostic> {
        use LayerStackDiagnosticCode as Code;

        let mut diagnostics = Vec::new();
        let mut layer_ids = std::collections::HashSet::new();

        if self.layers.len() > MAX_MATERIAL_LAYERS {
            diagnostics.push(LayerStackDiagnostic {
                code: Code::TooManyLayers,
                message: format!(
                    "Material layer stack contains {} layers; maximum is {}",
                    self.layers.len(),
                    MAX_MATERIAL_LAYERS
                ),
                layer_id: None,
            });
        }

        for layer in &self.layers {
            let id = Some(layer.id);

            if !layer_ids.insert(layer.id) {
                diagnostics.push(LayerStackDiagnostic {
                    code: Code::DuplicateLayerId,
                    message: format!("Duplicate material layer ID {}", layer.id),
                    layer_id: id,
                });
            }

            if layer.name.trim().is_empty() {
                diagnostics.push(LayerStackDiagnostic {
                    code: Code::EmptyLayerName,
                    message: "Material layer name cannot be empty".into(),
                    layer_id: id,
                });
            }

            if layer.uv_scale.iter().any(|value| !value.is_finite()) {
                diagnostics.push(LayerStackDiagnostic {
                    code: Code::InvalidUvScale,
                    message: "Layer UV scale contains a non-finite value".into(),
                    layer_id: id,
                });
            }

            if !layer.triplanar_sharpness.is_finite()
                || layer.triplanar_sharpness <= 0.0
            {
                diagnostics.push(LayerStackDiagnostic {
                    code: Code::InvalidTriplanarSharpness,
                    message: "Triplanar sharpness must be finite and greater than zero".into(),
                    layer_id: id,
                });
            }

            // Проверяем все текстурные каналы.
            let texture_slots = [
                layer.textures.base_color.as_ref(),
                layer.textures.normal.as_ref(),
                layer.textures.roughness.as_ref(),
                layer.textures.metallic.as_ref(),
                layer.textures.ao.as_ref(),
                layer.textures.emissive.as_ref(),
            ];

            for slot in texture_slots.into_iter().flatten() {
                if slot.fallback_tint.iter().any(|value| !value.is_finite()) {
                    diagnostics.push(LayerStackDiagnostic {
                        code: Code::InvalidTextureTint,
                        message: format!(
                            "Texture slot '{}' contains a non-finite fallback tint",
                            slot.label
                        ),
                        layer_id: id,
                    });
                }
            }

            for mask in &layer.masks {
                if !mask.strength.is_finite()
                    || !(0.0..=1.0).contains(&mask.strength)
                {
                    diagnostics.push(LayerStackDiagnostic {
                        code: Code::InvalidMaskStrength,
                        message: "Mask strength must be between 0 and 1".into(),
                        layer_id: id,
                    });
                }

                if !mask.contrast.is_finite() || mask.contrast <= 0.0 {
                    diagnostics.push(LayerStackDiagnostic {
                        code: Code::InvalidMaskContrast,
                        message: "Mask contrast must be finite and greater than zero".into(),
                        layer_id: id,
                    });
                }

                let range = match &mask.source {
                    LayerMaskSource::Height { min, max }
                        | LayerMaskSource::Slope { min, max }
                        | LayerMaskSource::Moisture { min, max } => {
                            Some((*min, *max))
                        }
                    LayerMaskSource::Paint { .. } => None,
                };

                if let Some((min, max)) = range {
                    if !min.is_finite() || !max.is_finite() || min >= max {
                        diagnostics.push(LayerStackDiagnostic {
                            code: Code::InvalidMaskRange,
                            message: "Mask requires finite min < max".into(),
                            layer_id: id,
                        });
                    }
                }

                if !mask.curve.is_valid() {
                    diagnostics.push(LayerStackDiagnostic {
                        code: LayerStackDiagnosticCode::InvalidMaskCurve,
                        message: "Mask curve must have valid, strictly ordered points from x=0 to x=1"
                        .to_string(),
                        layer_id: Some(layer.id),
                    });
                }                
            }
        }

        diagnostics
    }

    pub fn is_valid(&self) -> bool {
        self.validate().is_empty()
    }

    /// Создаёт слой с настройками по умолчанию.
    pub fn add_layer(
        &mut self,
        name: impl Into<String>,
    ) -> Result<MaterialLayerId, MaterialLayerStackError> {
        if self.layers.len() >= MAX_MATERIAL_LAYERS {
            return Err(MaterialLayerStackError::CapacityReached);
        }

        let name = name.into();

        if name.trim().is_empty() {
            return Err(MaterialLayerStackError::EmptyName);
        }

        let start_id = self.next_id;
        let mut candidate = start_id;

        // Ищем свободный ID, учитывая уже существующие слои.
        loop {
            let id_exists = self.layers.iter().any(|layer| layer.id == candidate);

            if !id_exists {
                break;
            }

            candidate = candidate.wrapping_add(1);

            if candidate == start_id {
                return Err(MaterialLayerStackError::IdSpaceExhausted);
            }
        }

        self.next_id = candidate.wrapping_add(1);

        self.layers.push(MaterialLayer {
            id: candidate,
            name,
            enabled: true,
            paintable: false,
            blend_mode: LayerBlendMode::Normal,
            uv_scale: [1.0, 1.0],
            triplanar: false,
            triplanar_sharpness: 1.0,
            textures: MaterialLayerTextures::default(),
            masks: Vec::new(),
        });

        Ok(candidate)
    }

    /// Удаляет слой по ID и возвращает его.
    pub fn remove_layer(
        &mut self,
        id: MaterialLayerId,
    ) -> Result<MaterialLayer, MaterialLayerStackError> {
        let index = self.layers
            .iter()
            .position(|layer| layer.id == id)
            .ok_or(MaterialLayerStackError::LayerNotFound(id))?;

        Ok(self.layers.remove(index))
    }

    /// Перемещает слой на новую позицию.
    /// Индексы начинаются с нуля.
    pub fn move_layer(
        &mut self,
        id: MaterialLayerId,
        new_index: usize,
    ) -> Result<(), MaterialLayerStackError> {
        let old_index = self.layers
            .iter()
            .position(|layer| layer.id == id)
            .ok_or(MaterialLayerStackError::LayerNotFound(id))?;

        if new_index >= self.layers.len() {
            return Err(MaterialLayerStackError::IndexOutOfBounds {
                index: new_index,
                len: self.layers.len(),
            });
        }

        if old_index == new_index {
            return Ok(());
        }

        let layer = self.layers.remove(old_index);
        self.layers.insert(new_index, layer);

        Ok(())
    }

    /// Получает неизменяемую ссылку на слой.
    pub fn get_layer(&self, id: MaterialLayerId) -> Option<&MaterialLayer> {
        self.layers.iter().find(|layer| layer.id == id)
    }

    /// Получает изменяемую ссылку на слой.
    pub fn get_layer_mut(
        &mut self,
        id: MaterialLayerId,
    ) -> Option<&mut MaterialLayer> {
        self.layers.iter_mut().find(|layer| layer.id == id)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Reflect)]
pub struct MaskCurve {
    /// Контрольные точки: [вход, выход], обе координаты в диапазоне 0..=1.
    pub points: Vec<[f32; 2]>,
}

impl Default for MaskCurve {
    fn default() -> Self {
        Self {
            points: vec![
                [0.0, 0.0],
                [1.0, 1.0],
            ],
        }
    }
}

impl MaskCurve {
    pub fn evaluate(&self, value: f32) -> f32 {
        if !value.is_finite() || self.points.len() < 2 {
            return 0.0;
        }

        let x = value.clamp(0.0, 1.0);

        if x <= self.points[0][0] {
            return self.points[0][1].clamp(0.0, 1.0);
        }

        for pair in self.points.windows(2) {
            let a = pair[0];
            let b = pair[1];

            if x <= b[0] {
                let width = b[0] - a[0];

                if width <= f32::EPSILON {
                    return b[1].clamp(0.0, 1.0);
                }

                let t = (x - a[0]) / width;
                let result = a[1] + (b[1] - a[1]) * t;

                return result.clamp(0.0, 1.0);
            }
        }

        self.points
        .last()
        .map(|point| point[1].clamp(0.0, 1.0))
        .unwrap_or(0.0)
    }

    pub fn is_valid(&self) -> bool {
        if self.points.len() < 2 {
            return false;
        }

        if self.points[0][0] != 0.0
            || self.points.last().map(|point| point[0]) != Some(1.0)
        {
            return false;
        }

        let mut previous_x = -1.0_f32;

        for [x, y] in &self.points {
            if !x.is_finite()
                || !y.is_finite()
                || !(0.0..=1.0).contains(x)
                || !(0.0..=1.0).contains(y)
                || *x <= previous_x
            {
                return false;
            }

            previous_x = *x;
        }

        true
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayerStackDiagnosticCode {
    TooManyLayers,
    DuplicateLayerId,
    EmptyLayerName,
    InvalidUvScale,
    InvalidTriplanarSharpness,
    InvalidMaskRange,
    InvalidMaskStrength,
    InvalidMaskContrast,
    InvalidTextureTint,
    InvalidMaskCurve,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayerStackDiagnostic {
    pub code: LayerStackDiagnosticCode,
    pub message: String,
    pub layer_id: Option<MaterialLayerId>,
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

    pub fn expected_node_schema(
        kind: &MaterialNodeKind,
    ) -> (&'static [PinValueType], &'static [PinValueType]) {
        use PinValueType::*;

        match kind {
            MaterialNodeKind::Output => (
                &[Vec3, Float, Float, Vec3],
                &[],
            ),
            MaterialNodeKind::ConstFloat(_) => (&[], &[Float]),
            MaterialNodeKind::ConstVec3(_) => (&[], &[Vec3]),
            MaterialNodeKind::ScalarParam { .. } => (&[], &[Float]),
            MaterialNodeKind::VectorParam { .. } => (&[], &[Vec3]),
            MaterialNodeKind::TextureSlotParam { .. } => (&[], &[TextureSlot]),
            MaterialNodeKind::WorldPosition => (&[], &[Vec3]),
            MaterialNodeKind::WorldNormal => (&[], &[Vec3]),
            MaterialNodeKind::UvCoord => (&[], &[Vec2]),
            MaterialNodeKind::VertexColor => (&[], &[Vec3]),
            MaterialNodeKind::WorldGrid { .. } => (&[], &[Vec3]),
            MaterialNodeKind::Texture2DSample { .. } => (
                &[TextureSlot, Vec2],
                &[Vec3],
            ),
            MaterialNodeKind::TriplanarSample { .. } => (
                &[TextureSlot, Float],
                &[Vec3],
            ),
            MaterialNodeKind::Add | MaterialNodeKind::Multiply => (
                &[Vec3, Vec3],
                &[Vec3],
            ),
            MaterialNodeKind::Lerp | MaterialNodeKind::LayerBlend => (
                &[Vec3, Vec3, Float],
                &[Vec3],
            ),
            MaterialNodeKind::Smoothstep { .. } => (&[Float], &[Float]),
            MaterialNodeKind::SlopeMask => (&[], &[Float]),
            MaterialNodeKind::HeightMask { .. } => (&[], &[Float]),
            MaterialNodeKind::LayerMask { .. } => (&[], &[Float]),
        }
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
                diagnostics.push(
                    GraphDiagnostic::error(
                        Code::DuplicateNodeId,
                        format!("Duplicate node id {}", node.id), Some(node.id),
                        None
                    )
                );
            }

            if matches!(node.kind, MaterialNodeKind::Output) { output_count += 1; }
            for (pins, is_output) in [(&node.inputs, false), (&node.outputs, true)] {
                for pin in pins {
                    if pin.is_output != is_output {
                        diagnostics.push(
                            GraphDiagnostic::error(
                                Code::InvalidPinDirection,
                                format!("Pin '{}' has an incorrect direction", pin.name),
                                Some(node.id), Some(pin.id)
                            )
                        );
                    }
                    if pin_owners.insert(pin.id, (node.id, is_output, pin.value_type)).is_some() {
                        diagnostics.push(
                            GraphDiagnostic::error(
                                Code::DuplicatePinId,
                                format!("Duplicate pin id {}", pin.id), Some(node.id),
                                Some(pin.id)
                            )
                        );
                    }
                }
            }

            let (expected_inputs, expected_outputs) =
                Self.expected_node_schema(&node.kind);

            let inputs_match = node.inputs.len() == expected_inputs.len()
                && node.inputs.iter()
                .zip(expected_inputs.iter())
                .all(|(pin, expected)| pin.value_type == *expected);

            let outputs_match = node.outputs.len() == expected_outputs.len()
                && node.outputs.iter()
                .zip(expected_outputs.iter())
                .all(|(pin, expected)| pin.value_type == *expected);

            if !inputs_match || !outputs_match {
                diagnostics.push(GraphDiagnostic::error(
                    Code::InvalidNodeSchema,
                    format!(
                        "Node '{}' has an invalid pin schema for {:?}",
                        node.title,
                        node.kind
                    ),
                    Some(node.id),
                    None,
                ));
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

#[cfg(test)]
mod layer_stack_tests {
    use super::*;

    fn test_layer(id: MaterialLayerId, name: &str) -> MaterialLayer {
        MaterialLayer {
            id,
            name: name.into(),
            enabled: true,
            paintable: false,
            blend_mode: LayerBlendMode::Normal,
            uv_scale: [1.0, 1.0],
            triplanar: false,
            triplanar_sharpness: 1.0,
            textures: MaterialLayerTextures::default(),
            masks: Vec::new(),
        }
    }

    #[test]
    fn empty_layer_stack_is_valid() {
        let stack = MaterialLayerStack::default();
        assert!(stack.is_valid());
    }

    #[test]
    fn layer_stack_rejects_more_than_32_layers() {
        let mut stack = MaterialLayerStack::default();

        for id in 0..=MAX_MATERIAL_LAYERS as u32 {
            stack.layers.push(test_layer(id, &format!("Layer {id}")));
        }

        assert!(stack.validate().iter().any(|diagnostic| {
            diagnostic.code == LayerStackDiagnosticCode::TooManyLayers
        }));
    }

    #[test]
    fn layer_stack_rejects_duplicate_ids() {
        let mut stack = MaterialLayerStack::default();
        stack.layers.push(test_layer(1, "Grass"));
        stack.layers.push(test_layer(1, "Rock"));

        assert!(stack.validate().iter().any(|diagnostic| {
            diagnostic.code == LayerStackDiagnosticCode::DuplicateLayerId
        }));
    }

    #[test]
    fn layer_stack_rejects_empty_names() {
        let mut stack = MaterialLayerStack::default();
        stack.layers.push(test_layer(1, "  "));

        assert!(stack.validate().iter().any(|diagnostic| {
            diagnostic.code == LayerStackDiagnosticCode::EmptyLayerName
        }));
    }

    #[test]
    fn layer_stack_rejects_invalid_mask_range() {
        let mut layer = test_layer(1, "Rock");

        layer.masks.push(LayerMask {
            source: LayerMaskSource::Height {
                min: 100.0,
                max: 10.0,
            },
            strength: 1.0,
            contrast: 1.0,
            inverted: false,
            combine_mode: MaskCombineMode::Multiply,
            curve: MaskCurve::default(),
        });

        let mut stack = MaterialLayerStack::default();
        stack.layers.push(layer);

        assert!(stack.validate().iter().any(|diagnostic| {
            diagnostic.code == LayerStackDiagnosticCode::InvalidMaskRange
        }));
    }

    #[test]
    fn layer_stack_rejects_invalid_numeric_values() {
        let mut layer = test_layer(1, "Grass");
        layer.uv_scale = [f32::NAN, 1.0];
        layer.triplanar_sharpness = 0.0;

        let mut stack = MaterialLayerStack::default();
        stack.layers.push(layer);

        let diagnostics = stack.validate();

        assert!(diagnostics.iter().any(|d| {
            d.code == LayerStackDiagnosticCode::InvalidUvScale
        }));

        assert!(diagnostics.iter().any(|d| {
            d.code == LayerStackDiagnosticCode::InvalidTriplanarSharpness
        }));
    }

    #[test]
    fn add_layer_assigns_unique_ids() {
        let mut stack = MaterialLayerStack::default();

        let first = stack.add_layer("Grass").unwrap();
        let second = stack.add_layer("Rock").unwrap();

        assert_ne!(first, second);
        assert_eq!(stack.layers.len(), 2);
    }

    #[test]
    fn add_layer_rejects_capacity_overflow() {
        let mut stack = MaterialLayerStack::default();

        for i in 0..MAX_MATERIAL_LAYERS {
            stack.add_layer(format!("Layer {i}")).unwrap();
        }

        assert_eq!(
            stack.add_layer("Extra"),
            Err(MaterialLayerStackError::CapacityReached)
        );
    }

    #[test]
    fn remove_layer_removes_correct_layer() {
        let mut stack = MaterialLayerStack::default();

        let grass = stack.add_layer("Grass").unwrap();
        let rock = stack.add_layer("Rock").unwrap();

        let removed = stack.remove_layer(grass).unwrap();

        assert_eq!(removed.name, "Grass");
        assert!(stack.get_layer(grass).is_none());
        assert!(stack.get_layer(rock).is_some());
    }

    #[test]
    fn move_layer_changes_order() {
        let mut stack = MaterialLayerStack::default();

        let grass = stack.add_layer("Grass").unwrap();
        let rock = stack.add_layer("Rock").unwrap();
        let snow = stack.add_layer("Snow").unwrap();

        stack.move_layer(snow, 0).unwrap();

        assert_eq!(stack.layers[0].id, snow);
        assert_eq!(stack.layers[1].id, grass);
        assert_eq!(stack.layers[2].id, rock);
    }

    #[test]
    fn layer_api_rejects_invalid_operations() {
        let mut stack = MaterialLayerStack::default();

        assert_eq!(
            stack.add_layer("  "),
            Err(MaterialLayerStackError::EmptyName)
        );

        assert_eq!(
            stack.remove_layer(999),
            Err(MaterialLayerStackError::LayerNotFound(999))
        );

        assert_eq!(
            stack.move_layer(999, 0),
            Err(MaterialLayerStackError::LayerNotFound(999))
        );
    }

    #[test]
    fn layer_ids_remain_unique_after_removal() {
        let mut stack = MaterialLayerStack::default();

        let first = stack.add_layer("Grass").unwrap();
        let second = stack.add_layer("Rock").unwrap();

        stack.remove_layer(first).unwrap();

        let third = stack.add_layer("Snow").unwrap();

        assert_ne!(first, second);
        assert_ne!(second, third);
        assert_ne!(first, third);
    }


    fn test_mask(
        source: LayerMaskSource,
        combine_mode: MaskCombineMode,
    ) -> LayerMask {
        LayerMask {
            source,
            strength: 1.0,
            contrast: 1.0,
            inverted: false,
            combine_mode,
            curve: MaskCurve::default(),
        }
    }

    #[test]
    fn height_mask_evaluates_range() {
        let mask = test_mask(
            LayerMaskSource::Height {
                min: 0.0,
                max: 10.0,
            },
            MaskCombineMode::Multiply,
        );

        let value = mask.evaluate(LayerMaskInputs {
            height: 5.0,
            ..Default::default()
        });

        assert!((value - 0.5).abs() < 0.0001);
    }

    #[test]
    fn paint_mask_uses_paint_input() {
        let mask = test_mask(
            LayerMaskSource::Paint { texture: None },
            MaskCombineMode::Multiply,
        );

        let value = mask.evaluate(LayerMaskInputs {
            paint: 0.75,
            ..Default::default()
        });

        assert!((value - 0.75).abs() < 0.0001);
    }

    #[test]
    fn mask_strength_zero_disables_influence() {
        let mut mask = test_mask(
            LayerMaskSource::Paint { texture: None },
            MaskCombineMode::Multiply,
        );

        mask.strength = 0.0;

        assert_eq!(
            mask.evaluate(LayerMaskInputs {
                paint: 0.0,
                ..Default::default()
            }),
            1.0
        );
    }

    #[test]
    fn inverted_mask_reverses_result() {
        let mut mask = test_mask(
            LayerMaskSource::Paint { texture: None },
            MaskCombineMode::Multiply,
        );

        mask.inverted = true;

        assert_eq!(
            mask.evaluate(LayerMaskInputs {
                paint: 0.25,
                ..Default::default()
            }),
            0.75
        );
    }

    #[test]
    fn layer_masks_combine_using_multiply() {
        let mut layer = test_layer(1, "Grass");

        layer.masks.push(test_mask(
            LayerMaskSource::Height {
                min: 0.0,
                max: 10.0,
            },
            MaskCombineMode::Multiply,
        ));

        layer.masks.push(test_mask(
            LayerMaskSource::Paint { texture: None },
            MaskCombineMode::Multiply,
        ));

        let result = layer.evaluate_mask(LayerMaskInputs {
            height: 5.0,
            paint: 0.8,
            ..Default::default()
        });

        assert!((result - 0.4).abs() < 0.0001);
    }

    #[test]
    fn layer_masks_combine_using_add() {
        let mut layer = test_layer(1, "Grass");

        layer.masks.push(test_mask(
            LayerMaskSource::Height {
                min: 0.0,
                max: 10.0,
            },
            MaskCombineMode::Multiply,
        ));

        layer.masks.push(test_mask(
            LayerMaskSource::Paint { texture: None },
            MaskCombineMode::Add,
        ));

        let result = layer.evaluate_mask(LayerMaskInputs {
            height: 5.0,
            paint: 0.8,
            ..Default::default()
        });

        assert_eq!(result, 1.0);
    }

    #[test]
    fn layer_without_masks_has_full_weight() {
        let layer = test_layer(1, "Grass");

        assert_eq!(
            layer.evaluate_mask(LayerMaskInputs::default()),
            1.0
        );
    }

    #[test]
    fn test_mask_curve_default_is_identity() {
        let curve = MaskCurve::default();

        assert!(curve.is_valid());
        assert_eq!(curve.evaluate(0.0), 0.0);
        assert_eq!(curve.evaluate(0.5), 0.5);
        assert_eq!(curve.evaluate(1.0), 1.0);
    }

    #[test]
    fn test_mask_curve_custom_points() {
        let curve = MaskCurve {
            points: vec![
                [0.0, 0.0],
                [0.25, 0.8],
                [1.0, 1.0],
            ],
        };

        assert!(curve.is_valid());
        assert!((curve.evaluate(0.125) - 0.4).abs() < 0.001);
    }

    #[test]
    fn test_mask_curve_rejects_invalid_points() {
        let curve = MaskCurve {
            points: vec![
                [0.0, 0.0],
                [0.7, 0.5],
                [0.5, 0.8],
                [1.0, 1.0],
            ],
        };

        assert!(!curve.is_valid());
    }

    #[test]
    fn test_mask_curve_rejects_missing_endpoints() {
        let curve = MaskCurve {
            points: vec![
                [0.1, 0.0],
                [1.0, 1.0],
            ],
        };

        assert!(!curve.is_valid());
    }
    #[test]
    fn mask_curve_is_applied_before_inversion() {
        let mut mask = test_mask(
            LayerMaskSource::Paint { texture: None },
            MaskCombineMode::Multiply,
        );

        mask.curve = MaskCurve {
            points: vec![
                [0.0, 0.0],
                [0.25, 0.8],
                [1.0, 1.0],
            ],
        };

        mask.inverted = true;

        let result = mask.evaluate(LayerMaskInputs {
            paint: 0.25,
            ..Default::default()
        });

        assert!((result - 0.2).abs() < 0.001);
    }


    #[test]
    fn paint_brush_default_is_valid() {
        assert!(PaintBrushSettings::default().is_valid());
    }

    #[test]
    fn paint_brush_rejects_invalid_radius() {
        let mut settings = PaintBrushSettings::default();
        settings.radius = 0.0;

        assert!(!settings.is_valid());

        settings.radius = f32::NAN;
        assert!(!settings.is_valid());
    }

    #[test]
    fn paint_brush_rejects_invalid_spacing() {
        let mut settings = PaintBrushSettings::default();
        settings.spacing = 0.0;

        assert!(!settings.is_valid());
    }

    #[test]
    fn paint_stroke_accepts_valid_points() {
        let stroke = PaintStroke {
            settings: PaintBrushSettings::default(),
            points: vec![
                PaintStrokePoint {
                    uv: [0.2, 0.3],
                    pressure: 1.0,
                },
                PaintStrokePoint {
                    uv: [0.4, 0.5],
                    pressure: 0.7,
                },
            ],
        };

        assert!(stroke.is_valid());
    }

    #[test]
    fn paint_stroke_rejects_invalid_uv() {
        let stroke = PaintStroke {
            settings: PaintBrushSettings::default(),
            points: vec![
                PaintStrokePoint {
                    uv: [1.5, 0.5],
                    pressure: 1.0,
                },
            ],
        };

        assert!(!stroke.is_valid());
    }

    #[test]
    fn paint_stroke_rejects_empty_points() {
        let stroke = PaintStroke {
            settings: PaintBrushSettings::default(),
            points: Vec::new(),
        };

        assert!(!stroke.is_valid());
    }


}
