
use std::path::PathBuf;

use super::graph::{
    LayerBlendMode,
    LayerMaskSource,
    MaskCombineMode,
    MaterialLayerStack,
    MaterialLayerTextures,
    LayerStackDiagnostic,
};

/// Версия внутреннего формата Material IR.
pub const MATERIAL_IR_VERSION: u32 = 1;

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
}

/// Источник маски в IR.
#[derive(Debug, Clone, PartialEq)]
pub enum IrMaskSource {
    Height { min: f32, max: f32 },
    Slope { min: f32, max: f32 },
    Moisture { min: f32, max: f32 },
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
    pub blend_mode: LayerBlendMode,
    pub uv_scale: [f32; 2],
    pub triplanar: bool,
    pub triplanar_sharpness: f32,
    pub textures: IrLayerTextures,
    pub masks: Vec<IrLayerMask>,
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
                blend_mode: layer.blend_mode,
                uv_scale: layer.uv_scale,
                triplanar: layer.triplanar,
                triplanar_sharpness: layer.triplanar_sharpness,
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
                        LayerMaskSource::Paint { texture } =>
                            IrMaskSource::Paint {
                                texture: texture.clone(),
                            },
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
        }
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::materials::graph::MaterialLayerStack;

    #[test]
    fn material_ir_builds_from_empty_stack() {
        let stack = MaterialLayerStack::default();

        let ir = MaterialIR::from_layer_stack("Test", &stack)
            .expect("IR should build");

        assert_eq!(ir.version, MATERIAL_IR_VERSION);
        assert_eq!(ir.name, "Test");
        assert!(ir.layers.is_empty());
    }

    #[test]
    fn material_ir_excludes_disabled_layers() {
        let mut stack = MaterialLayerStack::default();

        let first = stack.add_layer("Grass").unwrap();
        let second = stack.add_layer("Rock").unwrap();

        stack.get_layer_mut(second).unwrap().enabled = false;

        let ir = MaterialIR::from_layer_stack("Terrain", &stack)
            .expect("IR should build");

        assert_eq!(ir.layers.len(), 1);
        assert_eq!(ir.layers[0].id, first);
        assert_eq!(ir.layers[0].name, "Grass");
    }

    #[test]
    fn material_ir_rejects_invalid_stack() {
        let mut stack = MaterialLayerStack::default();

        stack.add_layer("Grass").unwrap();
        stack.get_layer_mut(0).unwrap().uv_scale = [f32::NAN, 1.0];

        let result = MaterialIR::from_layer_stack("Terrain", &stack);

        assert!(result.is_err());
    }
}

