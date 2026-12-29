// src/engine/materials/compiler.rs

use super::graph::{
    GraphDiagnostic,
    GraphDiagnosticSeverity,
    MaterialDomain,
    MaterialGraphAsset,
};
use super::ir::{
    IrInstruction,
    IrInstructionKind,
    IrOptimizationStats,
    IrValueRef,
    IrValueType,
    MaterialGraphIR,
};
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write;

const MAX_SCALAR_PARAMETERS: usize = 32;
const MAX_VECTOR_PARAMETERS: usize = 16;
const MAX_TEXTURE_PARAMETERS: usize = 32;

#[derive(Debug, Clone)]
pub struct CompiledGraph {
    /// Самостоятельный WESL-код одного Master Material.
    pub wesl_source: String,
    pub optimization_stats: IrOptimizationStats,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MaterialCompileError {
    InvalidGraph {
        diagnostics: Vec<GraphDiagnostic>,
    },
    TooManyScalarParameters {
        count: usize,
        capacity: usize,
    },
    TooManyVectorParameters {
        count: usize,
        capacity: usize,
    },
    TooManyTextureParameters {
        count: usize,
        capacity: usize,
    },
    MissingOutput,
    UnsupportedInstruction {
        node_id: u32,
        instruction: String,
    },
}

#[derive(Default)]
struct ParameterSlots {
    scalars: BTreeMap<String, usize>,
    vectors: BTreeMap<String, usize>,
    textures: BTreeMap<String, usize>,
}

impl ParameterSlots {
    fn collect(ir: &MaterialGraphIR) -> Result<Self, MaterialCompileError> {
        let mut result = Self::default();

        for instruction in &ir.instructions {
            match &instruction.kind {
                IrInstructionKind::ScalarParam { name, .. } => {
                    if !result.scalars.contains_key(name) {
                        let index = result.scalars.len();
                        if index >= MAX_SCALAR_PARAMETERS {
                            return Err(MaterialCompileError::TooManyScalarParameters {
                                count: index + 1,
                                capacity: MAX_SCALAR_PARAMETERS,
                            });
                        }
                        result.scalars.insert(name.clone(), index);
                    }
                }
                IrInstructionKind::VectorParam { name, .. } => {
                    if !result.vectors.contains_key(name) {
                        let index = result.vectors.len();
                        if index >= MAX_VECTOR_PARAMETERS {
                            return Err(MaterialCompileError::TooManyVectorParameters {
                                count: index + 1,
                                capacity: MAX_VECTOR_PARAMETERS,
                            });
                        }
                        result.vectors.insert(name.clone(), index);
                    }
                }
                IrInstructionKind::TextureSlotParam { name } => {
                    if !result.textures.contains_key(name) {
                        let index = result.textures.len();
                        if index >= MAX_TEXTURE_PARAMETERS {
                            return Err(MaterialCompileError::TooManyTextureParameters {
                                count: index + 1,
                                capacity: MAX_TEXTURE_PARAMETERS,
                            });
                        }
                        result.textures.insert(name.clone(), index);
                    }
                }
                _ => {}
            }
        }

        Ok(result)
    }
}

#[derive(Default)]
struct FunctionBody {
    source: String,
    values: HashMap<IrValueRef, String>,
}

impl FunctionBody {
    fn input(
        &self,
        instruction: &IrInstruction,
        index: usize,
        fallback: &str,
    ) -> String {
        instruction
        .inputs
        .get(index)
        .and_then(|input| input.source)
        .and_then(|source| self.values.get(&source))
        .cloned()
        .unwrap_or_else(|| fallback.to_owned())
    }

    fn output_name(node_id: u32, pin_id: u32) -> String {
        format!("n{node_id}_p{pin_id}")
    }

    fn bind_output(
        &mut self,
        instruction: &IrInstruction,
        expression: &str,
        value_type: IrValueType,
    ) {
        for output in &instruction.outputs {
            if output.value_type != value_type {
                continue;
            }

            let name = Self::output_name(instruction.node_id, output.pin_id);
            let _ = writeln!(
                self.source,
                "    let {name} = {expression};"
            );

            self.values.insert(
                IrValueRef {
                    node_id: instruction.node_id,
                    pin_id: output.pin_id,
                },
                name,
            );
        }
    }

    fn bind_attributes_field(
        &mut self,
        instruction: &IrInstruction,
        expression: &str,
        field: &str,
        value_type: IrValueType,
    ) {
        for output in &instruction.outputs {
            if output.value_type != value_type {
                continue;
            }

            let name = Self::output_name(instruction.node_id, output.pin_id);
            let _ = writeln!(
                self.source,
                "    let {name} = ({expression}).{field};"
            );

            self.values.insert(
                IrValueRef {
                    node_id: instruction.node_id,
                    pin_id: output.pin_id,
                },
                name,
            );
        }
    }
}

struct WeslCodegen<'a> {
    ir: &'a MaterialGraphIR,
    slots: ParameterSlots,
}

impl<'a> WeslCodegen<'a> {
    fn new(ir: &'a MaterialGraphIR) -> Result<Self, MaterialCompileError> {
        Ok(Self {
            ir,
            slots: ParameterSlots::collect(ir)?,
        })
    }

    fn generate(&self) -> Result<String, MaterialCompileError> {
        let mut source = String::new();

        source.push_str(MATERIAL_IO_SOURCE);
        source.push_str(MATERIAL_ATTRIBUTES_SOURCE);
        source.push_str(INSTANCE_PARAMS_SOURCE);
        source.push_str(TEXTURE_BINDINGS_SOURCE);
        source.push_str(ATTRIBUTE_BLEND_SOURCE);

        source.push_str(&self.generate_vertex_function()?);
        source.push_str(&self.generate_fragment_function()?);

        match self.ir.domain {
            MaterialDomain::Terrain => {
                source.push_str(&self.generate_terrain_function());
            }
            MaterialDomain::Surface => {
                source.push_str(&self.generate_surface_function());
            }
        }

        source.push_str(MATERIAL_ENTRY_POINTS_SOURCE);

        Ok(source)
    }

    fn generate_vertex_function(&self) -> Result<String, MaterialCompileError> {
        let mut body = FunctionBody::default();

        for instruction in &self.ir.instructions {
            if matches!(instruction.kind, IrInstructionKind::Output) {
                continue;
            }

            if !self.is_vertex_instruction(instruction) {
                continue;
            }

            self.emit_instruction(instruction, &mut body)?;
        }

        let wpo = self.output_input(6, &body, "vec3<f32>(0.0)");

        let mut source = String::new();
        source.push_str(
            "\nfn evaluate_vertex_wpo(input: VertexOutput) -> vec3<f32> {\n",
        );
        source.push_str(&body.source);
        let _ = writeln!(source, "    return {wpo};");
        source.push_str("}\n");

        Ok(source)
    }

    fn generate_surface_function(&self) -> String {
        let mut source = String::new();

        source.push_str(
            "\nfn evaluate_surface_layers(input: VertexOutput) -> MaterialAttributes {\n",
        );
        source.push_str("    var result = default_material_attributes();\n");

        for (index, layer) in self.ir.layer_stack.layers.iter().enumerate() {
            let _ = writeln!(
                source,
                "    var layer_uv_{index} = input.uv * vec2<f32>({:.8}, {:.8});",
                layer.uv_scale[0],
                layer.uv_scale[1],
            );

            if layer.macro_variation {
                let _ = writeln!(
                    source,
                    "    let macro_blend_{index} = smoothstep({:.8}, {:.8}, length(input.world_position.xyz));",
                    layer.macro_distance,
                    layer.macro_distance * 1.5,
                );

                let _ = writeln!(
                    source,
                    "    layer_uv_{index} = mix(layer_uv_{index}, input.world_position.xz * {:.8}, macro_blend_{index});",
                    layer.macro_uv_scale,
                );
            }

            let _ = writeln!(
                source,
                "    let layer_attributes_{index} = sample_layer_attributes(layer_uv_{index}, {index}u);"
            );

            let blend = match layer.blend_mode {
                super::graph::LayerBlendMode::Normal => {
                    format!(
                        "blend_material_attributes(result, layer_attributes_{index}, 1.0)"
                    )
                }
                super::graph::LayerBlendMode::Height => {
                    format!(
                        "blend_material_attributes_height(result, layer_attributes_{index}, 1.0)"
                    )
                }
                super::graph::LayerBlendMode::Add => {
                    format!(
                        "blend_material_attributes_add(result, layer_attributes_{index}, 1.0)"
                    )
                }
                super::graph::LayerBlendMode::Multiply => {
                    format!(
                        "blend_material_attributes_multiply(result, layer_attributes_{index}, 1.0)"
                    )
                }
            };

            let _ = writeln!(source, "    result = {blend};");
        }

        source.push_str("    return result;\n}\n");

        source
    }

    fn generate_fragment_function(&self) -> Result<String, MaterialCompileError> {
        let mut body = FunctionBody::default();

        for instruction in &self.ir.instructions {
            if matches!(instruction.kind, IrInstructionKind::Output) {
                continue;
            }

            // WPO-only инструкции не должны попадать во fragment,
            // если они не являются зависимостями PBR-выходов.
            self.emit_instruction(instruction, &mut body)?;
        }

        let output = self.output_instruction()?;

        let attributes = if self.output_has_input(output, 7) {
            self.output_input(
                7,
                &body,
                "default_material_attributes()",
            )
        } else {
            match self.ir.domain {
                MaterialDomain::Terrain => {
                    "evaluate_terrain_layers(input)".to_owned()
                }
                MaterialDomain::Surface => {
                    "evaluate_surface_layers(input)".to_owned()
                }
            }
        };

        let base_color = self.output_input(
            0,
            &body,
            "vec3<f32>(0.7, 0.7, 0.7)",
        );
        let roughness = self.output_input(1, &body, "0.85");
        let metallic = self.output_input(2, &body, "0.0");
        let emissive = self.output_input(3, &body, "vec3<f32>(0.0)");
        let normal = self.output_input(4, &body, "vec3<f32>(0.0, 0.0, 1.0)");
        let ao = self.output_input(5, &body, "1.0");

        let mut source = String::new();
        source.push_str(
            "\nfn evaluate_fragment(input: VertexOutput) -> MaterialAttributes {\n",
        );
        source.push_str(&body.source);

        let _ = writeln!(
            source,
            "    var result = {attributes};"
        );

        // Отдельные Output pins имеют приоритет над полями
        // MaterialAttributes, если они подключены.
        if self.output_has_input(output, 0) {
            let _ = writeln!(source, "    result.base_color = {base_color};");
        }
        if self.output_has_input(output, 1) {
            let _ = writeln!(source, "    result.roughness = {roughness};");
        }
        if self.output_has_input(output, 2) {
            let _ = writeln!(source, "    result.metallic = {metallic};");
        }
        if self.output_has_input(output, 3) {
            let _ = writeln!(source, "    result.emissive = {emissive};");
        }
        if self.output_has_input(output, 4) {
            let _ = writeln!(source, "    result.normal = {normal};");
        }
        if self.output_has_input(output, 5) {
            let _ = writeln!(source, "    result.ao = {ao};");
        }

        source.push_str(
            "    result.roughness = clamp(result.roughness, 0.05, 1.0);\n",
        );
        source.push_str(
            "    result.metallic = clamp(result.metallic, 0.0, 1.0);\n",
        );
        source.push_str(
            "    result.ao = clamp(result.ao, 0.0, 1.0);\n",
        );
        source.push_str(
            "    result.normal = normalize(result.normal);\n",
        );
        source.push_str("    return result;\n}\n");

        Ok(source)
    }

    fn output_instruction(&self) -> Result<&IrInstruction, MaterialCompileError> {
        self.ir
        .instructions
        .iter()
        .find(|instruction| {
            matches!(instruction.kind, IrInstructionKind::Output)
            && instruction.node_id == self.ir.output_node
        })
        .ok_or(MaterialCompileError::MissingOutput)
    }

    fn output_has_input(&self, output: &IrInstruction, index: usize) -> bool {
        output
        .inputs
        .get(index)
        .is_some_and(|input| input.source.is_some())
    }

    fn output_input(
        &self,
        index: usize,
        body: &FunctionBody,
        fallback: &str,
    ) -> String {
        self.ir
        .instructions
        .iter()
        .find(|instruction| {
            instruction.node_id == self.ir.output_node
            && matches!(instruction.kind, IrInstructionKind::Output)
        })
        .and_then(|output| output.inputs.get(index))
        .and_then(|input| input.source)
        .and_then(|source| body.values.get(&source))
        .cloned()
        .unwrap_or_else(|| fallback.to_owned())
    }

    fn is_vertex_instruction(&self, instruction: &IrInstruction) -> bool {
        if matches!(
            instruction.kind,
            IrInstructionKind::WorldPosition
            | IrInstructionKind::WorldNormal
            | IrInstructionKind::UvCoord
            | IrInstructionKind::VertexColor
        ) {
            return true;
        }

        // Инструкция нужна vertex-функции, если она находится
        // в цепочке зависимостей WPO.
        let output = self.ir.instructions.iter().find(|candidate| {
            candidate.node_id == self.ir.output_node
            && matches!(candidate.kind, IrInstructionKind::Output)
        });

        let Some(output) = output else {
            return false;
        };

        let Some(wpo_source) = output.inputs.get(6).and_then(|input| input.source) else {
            return false;
        };

        self.depends_on(instruction.node_id, wpo_source.node_id)
    }

    fn depends_on(&self, node_id: u32, target: u32) -> bool {
        if node_id == target {
            return true;
        }

        let Some(instruction) = self.ir.instructions.iter().find(|item| {
            item.node_id == target
        }) else {
            return false;
        };

        instruction.inputs.iter().any(|input| {
            input
            .source
            .is_some_and(|source| source.node_id == node_id
                         || self.depends_on(node_id, source.node_id))
        })
    }

    fn emit_instruction(
        &self,
        instruction: &IrInstruction,
        body: &mut FunctionBody,
    ) -> Result<(), MaterialCompileError> {
        let float0 = "0.0";
        let vec3zero = "vec3<f32>(0.0)";
        let vec3one = "vec3<f32>(1.0)";

        match &instruction.kind {
            IrInstructionKind::Output => {}

            IrInstructionKind::ConstFloat(value) => {
                body.bind_output(
                    instruction,
                    &format!("{value:.8}"),
                    IrValueType::Float,
                );
            }

            IrInstructionKind::ConstVec3(value) => {
                body.bind_output(
                    instruction,
                    &format!(
                        "vec3<f32>({:.8}, {:.8}, {:.8})",
                        value[0], value[1], value[2]
                    ),
                    IrValueType::Vec3,
                );
            }

            IrInstructionKind::ScalarParam { name, default, .. } => {
                let index = self.slots.scalars[name];
                body.bind_output(
                    instruction,
                    &format!(
                        "instance_params.scalars[{}][{}]",
                        index / 4,
                        index % 4
                    ),
                    IrValueType::Float,
                );
                let _ = default;
            }

            IrInstructionKind::VectorParam { name, .. } => {
                let index = self.slots.vectors[name];
                body.bind_output(
                    instruction,
                    &format!("instance_params.vectors[{index}].xyz"),
                    IrValueType::Vec3,
                );
            }

            IrInstructionKind::TextureSlotParam { name } => {
                let index = self.slots.textures[name];
                body.bind_output(
                    instruction,
                    &format!("{index}"),
                    IrValueType::TextureSlot,
                );
            }

            IrInstructionKind::WorldPosition => {
                body.bind_output(
                    instruction,
                    "input.world_position.xyz",
                    IrValueType::Vec3,
                );
            }

            IrInstructionKind::WorldNormal => {
                body.bind_output(
                    instruction,
                    "normalize(input.world_normal)",
                    IrValueType::Vec3,
                );
            }

            IrInstructionKind::UvCoord => {
                body.bind_output(
                    instruction,
                    "input.uv",
                    IrValueType::Vec2,
                );
            }

            IrInstructionKind::VertexColor => {
                body.bind_output(
                    instruction,
                    "vec3<f32>(1.0)",
                    IrValueType::Vec3,
                );
            }

            IrInstructionKind::Texture2DSample { uv_scale } => {
                let slot = body.input(instruction, 0, "0");
                let uv = body.input(instruction, 1, "input.uv");
                let expr = format!(
                    "sample_material_texture({uv} * {:.8}, i32({slot}))",
                    uv_scale
                );
                body.bind_output(instruction, &expr, IrValueType::Vec3);
            }

            IrInstructionKind::TriplanarSample { sharpness } => {
                let slot = body.input(instruction, 0, "0");
                let scale = body.input(instruction, 1, "1.0");
                let expr = format!(
                    "sample_material_triplanar(input.world_position.xyz, \
                     normalize(input.world_normal), i32({slot}), {scale}, {:.6})",
                    sharpness
                );
                body.bind_output(instruction, &expr, IrValueType::Vec3);
            }

            IrInstructionKind::Add => {
                let a = body.input(instruction, 0, float0);
                let b = body.input(instruction, 1, float0);
                let expression = match instruction.outputs.first().map(|o| o.value_type) {
                    Some(IrValueType::Vec3) => {
                        format!("({a} + {b})")
                    }
                    _ => format!("({a} + {b})"),
                };
                if let Some(output) = instruction.outputs.first() {
                    body.bind_output(instruction, &expression, output.value_type);
                }
            }

            IrInstructionKind::Multiply => {
                let a = body.input(instruction, 0, "1.0");
                let b = body.input(instruction, 1, "1.0");
                let expression = format!("({a} * {b})");
                if let Some(output) = instruction.outputs.first() {
                    body.bind_output(instruction, &expression, output.value_type);
                }
            }

            IrInstructionKind::Lerp => {
                let a = body.input(instruction, 0, vec3zero);
                let b = body.input(instruction, 1, vec3one);
                let alpha = body.input(instruction, 2, "0.5");
                let expression = format!("mix({a}, {b}, clamp({alpha}, 0.0, 1.0))");
                if let Some(output) = instruction.outputs.first() {
                    body.bind_output(instruction, &expression, output.value_type);
                }
            }

            IrInstructionKind::Smoothstep { edge0, edge1 } => {
                let value = body.input(instruction, 0, "0.5");
                let expression = format!(
                    "smoothstep({:.8}, {:.8}, {value})",
                    edge0, edge1
                );
                body.bind_output(instruction, &expression, IrValueType::Float);
            }

            IrInstructionKind::SlopeMask => {
                body.bind_output(
                    instruction,
                    "(1.0 - clamp(normalize(input.world_normal).y, 0.0, 1.0))",
                    IrValueType::Float,
                );
            }

            IrInstructionKind::HeightMask { min_h, max_h } => {
                let expression = format!(
                    "smoothstep({:.8}, {:.8}, input.world_position.y)",
                    min_h, max_h
                );
                body.bind_output(instruction, &expression, IrValueType::Float);
            }

            IrInstructionKind::MakeMaterialAttributes => {
                let base = body.input(instruction, 0, vec3one);
                let normal = body.input(instruction, 1, "vec3<f32>(0.0, 0.0, 1.0)");
                let roughness = body.input(instruction, 2, "0.5");
                let metallic = body.input(instruction, 3, "0.0");
                let ao = body.input(instruction, 4, "1.0");
                let emissive = body.input(instruction, 5, vec3zero);
                let height = body.input(instruction, 6, "0.0");

                let name = format!("attributes_{}", instruction.node_id);
                let _ = writeln!(
                    body.source,
                    "    let {name} = MaterialAttributes({base}, normalize({normal}), \
                     {roughness}, {metallic}, {ao}, {emissive}, {height});"
                );

                for output in &instruction.outputs {
                    if output.value_type == IrValueType::MaterialAttributes {
                        body.values.insert(
                            IrValueRef {
                                node_id: instruction.node_id,
                                pin_id: output.pin_id,
                            },
                            name.clone(),
                        );
                    }
                }
            }

            IrInstructionKind::BreakMaterialAttributes => {
                let value = body.input(
                    instruction,
                    0,
                    "default_material_attributes()",
                );
                body.bind_attributes_field(
                    instruction,
                    &value,
                    "base_color",
                    IrValueType::Vec3,
                );
                body.bind_attributes_field(
                    instruction,
                    &value,
                    "normal",
                    IrValueType::Vec3,
                );
                body.bind_attributes_field(
                    instruction,
                    &value,
                    "roughness",
                    IrValueType::Float,
                );
                body.bind_attributes_field(
                    instruction,
                    &value,
                    "metallic",
                    IrValueType::Float,
                );
                body.bind_attributes_field(
                    instruction,
                    &value,
                    "ao",
                    IrValueType::Float,
                );
                body.bind_attributes_field(
                    instruction,
                    &value,
                    "emissive",
                    IrValueType::Vec3,
                );
                body.bind_attributes_field(
                    instruction,
                    &value,
                    "height",
                    IrValueType::Float,
                );
            }

            IrInstructionKind::LayerBlend => {
                let a = body.input(
                    instruction,
                    0,
                    "default_material_attributes()",
                );
                let b = body.input(
                    instruction,
                    1,
                    "default_material_attributes()",
                );
                let mask = body.input(instruction, 2, "0.5");
                let name = format!("layer_blend_{}", instruction.node_id);

                let _ = writeln!(
                    body.source,
                    "    let {name} = blend_material_attributes({a}, {b}, {mask});"
                );

                for output in &instruction.outputs {
                    if output.value_type == IrValueType::MaterialAttributes {
                        body.values.insert(
                            IrValueRef {
                                node_id: instruction.node_id,
                                pin_id: output.pin_id,
                            },
                            name.clone(),
                        );
                    }
                }
            }

            IrInstructionKind::LayerMask { layer_name } => {
                let layer_index = self
                    .ir
                    .layer_stack
                    .layers
                    .iter()
                    .position(|layer| layer.name == *layer_name)
                    .unwrap_or(0);

                let expression = format!(
                    "sample_terrain_weight(input.uv, {layer_index}u)"
                );
                body.bind_output(
                    instruction,
                    &expression,
                    IrValueType::Float,
                );
            }

            IrInstructionKind::WorldGrid {
                cell_size,
                line_width,
                base_color,
                line_color,
            } => {
                let expression = format!(
                    "monu_world_grid(input.world_position.xyz, \
                     normalize(input.world_normal), {:.6}, {:.6}, \
                     vec3<f32>({:.6}, {:.6}, {:.6}), \
                     vec3<f32>({:.6}, {:.6}, {:.6}))",
                    cell_size,
                    line_width,
                    base_color[0],
                    base_color[1],
                    base_color[2],
                    line_color[0],
                    line_color[1],
                    line_color[2],
                );
                body.bind_output(
                    instruction,
                    &expression,
                    IrValueType::Vec3,
                );
            }
        }

        Ok(())
    }

    fn generate_terrain_function(&self) -> String {
        let mut source = String::new();

        source.push_str(
            "\nfn evaluate_terrain_layers(input: VertexOutput) -> MaterialAttributes {\n",
        );
        source.push_str("    var result = default_material_attributes();\n");
        source.push_str("    var has_base = false;\n");
        source.push_str("    let world_h = input.world_position.y;\n");
        source.push_str("    let world_slope = 1.0 - clamp(normalize(input.world_normal).y, 0.0, 1.0);\n");

        for (index, layer) in self.ir.layer_stack.layers.iter().enumerate() {
            let weight = format!("weight_{index}");
            let cond = if layer.auto_layer {
                format!("(is_layer_slot_active({index}u) || instance_params.active_layers_mask <= 1u)")
            } else {
                format!("is_layer_slot_active({index}u)")
            };

            let _ = writeln!(source, "    if {cond} {{");
            let _ = writeln!(
                source,
                "        let paint_w_{index} = sample_terrain_weight(input.uv, {index}u);"
            );

            if layer.auto_layer {
                let mut auto_expr = String::from("1.0");
                for mask in &layer.masks {
                    let term = match &mask.source {
                        super::ir::IrMaskSource::Height { min, max } => {
                            format!("smoothstep({min:.6}, {max:.6}, world_h)")
                        }
                        super::ir::IrMaskSource::Slope { min, max } => {
                            format!("smoothstep({min:.6}, {max:.6}, world_slope)")
                        }
                        _ => continue,
                    };
                    let inv_term = if mask.inverted {
                        format!("(1.0 - {term})")
                    } else {
                        term
                    };
                    let shaped = format!(
                        "mix(1.0, pow(clamp({inv_term}, 0.0, 1.0), {:.6}), {:.6})",
                        mask.contrast, mask.strength
                    );
                    auto_expr = format!("({auto_expr} * {shaped})");
                }
                let _ = writeln!(
                    source,
                    "        let {weight} = clamp(max({auto_expr}, paint_w_{index}), 0.0, 1.0);"
                );
            } else {
                let _ = writeln!(source, "        let {weight} = paint_w_{index};");
            }

            let _ = writeln!(source, "        if ({weight} > 0.001) {{");

            let uv_scale_x = layer.uv_scale[0];
            let uv_scale_y = layer.uv_scale[1];

            let _ = writeln!(
                source,
                "            var layer_uv_{index} = input.uv * vec2<f32>({uv_scale_x:.8}, {uv_scale_y:.8});"
            );

            if layer.macro_variation {
                let _ = writeln!(
                    source,
                    "            let macro_blend_{index} = smoothstep({distance:.8}, {far:.8}, length(input.world_position.xyz));",
                    distance = layer.macro_distance,
                    far = layer.macro_distance * 1.5,
                );
                let _ = writeln!(
                    source,
                    "            layer_uv_{index} = mix(layer_uv_{index}, input.world_position.xz * {:.8}, macro_blend_{index});",
                    layer.macro_uv_scale,
                );
            }

            if layer.triplanar {
                let _ = writeln!(
                    source,
                    "            let layer_attributes_{index} = sample_layer_attributes_triplanar(input.world_position.xyz, normalize(input.world_normal), {index}u, {:.8}, {:.6});",
                    uv_scale_x,
                    layer.triplanar_sharpness,
                );
            } else {
                let _ = writeln!(
                    source,
                    "            let layer_attributes_{index} = sample_layer_attributes(layer_uv_{index}, {index}u);"
                );
            }

            let blend = match layer.blend_mode {
                super::graph::LayerBlendMode::Normal => {
                    format!("blend_material_attributes(result, layer_attributes_{index}, {weight})")
                }
                super::graph::LayerBlendMode::Height => {
                    format!("blend_material_attributes_height(result, layer_attributes_{index}, {weight})")
                }
                super::graph::LayerBlendMode::Add => {
                    format!("blend_material_attributes_add(result, layer_attributes_{index}, {weight})")
                }
                super::graph::LayerBlendMode::Multiply => {
                    format!("blend_material_attributes_multiply(result, layer_attributes_{index}, {weight})")
                }
            };

            source.push_str("            if (!has_base) {\n");
            let _ = writeln!(source, "                result = layer_attributes_{index};");
            source.push_str("                has_base = true;\n");
            source.push_str("            } else {\n");
            let _ = writeln!(source, "                result = {blend};");
            source.push_str("            }\n");
            source.push_str("        }\n");
            source.push_str("    }\n");
        }

        source.push_str("    return result;\n}\n");
        source
    }

}

pub fn compile_master_material(
    graph: &MaterialGraphAsset,
) -> Result<CompiledGraph, MaterialCompileError> {
    let diagnostics = graph
        .validate()
        .into_iter()
        .filter(|diagnostic| {
            diagnostic.severity == GraphDiagnosticSeverity::Error
        })
        .collect::<Vec<_>>();

    if !diagnostics.is_empty() {
        return Err(MaterialCompileError::InvalidGraph { diagnostics });
    }

    let mut ir = MaterialGraphIR::from_graph(graph)
        .map_err(|diagnostics| MaterialCompileError::InvalidGraph {
            diagnostics,
        })?;

    let optimization_stats = ir.optimize();
    let wesl_source = WeslCodegen::new(&ir)?.generate()?;

    Ok(CompiledGraph {
        wesl_source,
        optimization_stats,
    })
}

/// Компиляция уже построенного IR. Удобно для тестов codegen.
pub fn compile_material_ir(
    ir: &MaterialGraphIR,
) -> Result<CompiledGraph, MaterialCompileError> {
    let mut optimized = ir.clone();
    let optimization_stats = optimized.optimize();
    let wesl_source = WeslCodegen::new(&optimized)?.generate()?;

    Ok(CompiledGraph {
        wesl_source,
        optimization_stats,
    })
}

const MATERIAL_IO_SOURCE: &str = r#"
import bevy_pbr::render::forward_io::{Vertex, VertexOutput, FragmentOutput};
import bevy_pbr::render::mesh_functions;
import bevy_pbr::render::mesh_view_bindings::view;
import bevy_pbr::render::view_transformations::position_world_to_clip;
import bevy_pbr::render::pbr_types;
import bevy_pbr::render::pbr_functions;
"#;

const MATERIAL_ENTRY_POINTS_SOURCE: &str = r#"

@vertex
fn vertex(vertex: Vertex) -> VertexOutput {
    var out: VertexOutput;

    let world_from_local =
        mesh_functions::get_world_from_local(vertex.instance_index);

    out.world_position = mesh_functions::mesh_position_local_to_world(
        world_from_local,
        vec4<f32>(vertex.position, 1.0)
    );

    @if(VERTEX_NORMALS) {
        out.world_normal = mesh_functions::mesh_normal_local_to_world(
            vertex.normal,
            vertex.instance_index
        );
    } @else {
        out.world_normal = vec3<f32>(0.0, 1.0, 0.0);
    }

    @if(VERTEX_UVS_A) {
        out.uv = vertex.uv;
    } @else {
        out.uv = out.world_position.xz * 0.01;
    }

    @if(VERTEX_UVS_B) {
        out.uv_b = vertex.uv_b;
    }

    @if(VERTEX_COLORS) {
        out.color = vertex.color;
    }

    @if(VERTEX_TANGENTS) {
        out.world_tangent = mesh_functions::mesh_tangent_local_to_world(
            vertex.tangent,
            vertex.instance_index
        );
    }

    @if(VERTEX_OUTPUT_INSTANCE_INDEX) {
        out.instance_index = vertex.instance_index;
    }

    let world_position = out.world_position.xyz
        + evaluate_vertex_wpo(out);

    out.world_position = vec4<f32>(world_position, 1.0);
    out.position = position_world_to_clip(world_position);

    return out;
}

@fragment
fn fragment(
    input: VertexOutput,
    @builtin(front_facing) is_front: bool
) -> FragmentOutput {
    let attributes = evaluate_fragment(input);

    var pbr_input = pbr_types::pbr_input_new();
    pbr_input.frag_coord = input.position;
    pbr_input.world_position = input.world_position;
    pbr_input.is_orthographic = view.clip_from_view[3].w == 1.0;

    pbr_input.V = pbr_functions::calculate_view(
        input.world_position,
        pbr_input.is_orthographic
    );

    let is_logically_front =
        pbr_functions::winding_corrected_front_facing(0u, is_front);

    let base_n = pbr_functions::prepare_world_normal(
        input.world_normal,
        false,
        is_logically_front
    );

    let blended_n = normalize(vec3<f32>(
        base_n.x + attributes.normal.x,
        base_n.y * max(attributes.normal.z, 0.001),
        base_n.z + attributes.normal.y
    ));

    pbr_input.world_normal = blended_n;
    pbr_input.N = blended_n;

    pbr_input.material.base_color = vec4<f32>(attributes.base_color, 1.0);
    pbr_input.material.emissive = vec4<f32>(attributes.emissive, 0.0);
    pbr_input.material.perceptual_roughness = attributes.roughness;
    pbr_input.material.metallic = attributes.metallic;
    pbr_input.diffuse_occlusion = vec3<f32>(attributes.ao);
    pbr_input.specular_occlusion = attributes.ao;
    pbr_input.flags = 0u;
    pbr_input.material.flags = 0u;

    var out: FragmentOutput;
    out.color = pbr_functions::apply_pbr_lighting(pbr_input);
    out.color = pbr_functions::main_pass_post_lighting_processing(
        pbr_input,
        out.color
    );

    return out;
}

"#;



const MATERIAL_ATTRIBUTES_SOURCE: &str = r#"

struct MaterialAttributes {
    base_color: vec3<f32>,
    normal: vec3<f32>,
    roughness: f32,
    metallic: f32,
    ao: f32,
    emissive: vec3<f32>,
    height: f32,
}

fn default_material_attributes() -> MaterialAttributes {
    return MaterialAttributes(
        vec3<f32>(1.0),
        vec3<f32>(0.0, 0.0, 1.0),
        0.5,
        0.0,
        1.0,
        vec3<f32>(0.0),
        0.0
    );
}

"#;

const INSTANCE_PARAMS_SOURCE: &str = r#"

struct InstanceParams {
    scalars: array<vec4<f32>, 8>,
    vectors: array<vec4<f32>, 16>,
    active_layers_mask: u32,
    layer_count: u32,
    _padding0: u32,
    _padding1: u32,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100)
var<uniform> instance_params: InstanceParams;

fn is_layer_slot_active(layer_index: u32) -> bool {
    if (layer_index >= 32u) {
        return false;
    }
    return (instance_params.active_layers_mask & (1u << layer_index)) != 0u;
}

"#;

const TEXTURE_BINDINGS_SOURCE: &str = r#"

@group(constants::MATERIAL_BIND_GROUP) @binding(101)
var albedo_height_array: texture_2d_array<f32>;

@group(constants::MATERIAL_BIND_GROUP) @binding(102)
var normal_array: texture_2d_array<f32>;

@group(constants::MATERIAL_BIND_GROUP) @binding(103)
var orm_array: texture_2d_array<f32>;

@group(constants::MATERIAL_BIND_GROUP) @binding(104)
var material_texture_sampler: sampler;

@group(constants::MATERIAL_BIND_GROUP) @binding(105)
var terrain_weightmaps: texture_2d_array<f32>;

@group(constants::MATERIAL_BIND_GROUP) @binding(106)
var terrain_weightmap_sampler: sampler;

fn sample_material_texture(uv: vec2<f32>, layer: i32) -> vec3<f32> {
    let max_layer = max(i32(instance_params.layer_count), 1) - 1;
    let safe_layer = clamp(layer, 0, max_layer);

    return textureSample(
        albedo_height_array,
        material_texture_sampler,
        uv,
        safe_layer
    ).rgb;
}

fn sample_terrain_weight(uv: vec2<f32>, layer: u32) -> f32 {
    let max_layer = max(i32(instance_params.layer_count), 1) - 1;
    let safe_layer = clamp(i32(layer), 0, max_layer);

    let weight = textureSample(
        terrain_weightmaps,
        terrain_weightmap_sampler,
        uv,
        safe_layer
    ).r;

    return clamp(weight, 0.0, 1.0);
}

fn sample_material_triplanar(
    world_position: vec3<f32>,
    world_normal: vec3<f32>,
    layer: i32,
    scale: f32,
    sharpness: f32
) -> vec3<f32> {
    let blend = pow(
        abs(normalize(world_normal)),
        vec3<f32>(max(sharpness, 1.0))
    );

    let weights = blend / max(blend.x + blend.y + blend.z, 0.00001);

    let x = sample_material_texture(world_position.zy * scale, layer);
    let y = sample_material_texture(world_position.xz * scale, layer);
    let z = sample_material_texture(world_position.xy * scale, layer);

    return x * weights.x + y * weights.y + z * weights.z;
}

"#;

const ATTRIBUTE_BLEND_SOURCE: &str = r#"

// Whiteout normal blending.
// Оба нормальных вектора должны быть в одном tangent space.
fn blend_normals_whiteout(a: vec3<f32>, b: vec3<f32>) -> vec3<f32> {
    let normal = vec3<f32>(
        a.xy + b.xy,
        a.z * b.z
    );

    return normalize(normal);
}

// Reoriented Normal Mapping.
// Используется для более корректного наложения деталей нормали.
fn blend_normals_rnm(a: vec3<f32>, b: vec3<f32>) -> vec3<f32> {
    let t = a + vec3<f32>(0.0, 0.0, 1.0);
    let u = b * vec3<f32>(-1.0, -1.0, 1.0);

    let result = t * dot(t, u) / max(t.z, 0.00001) - u;
    return normalize(result);
}

fn blend_material_attributes(
    a: MaterialAttributes,
    b: MaterialAttributes,
    alpha: f32
) -> MaterialAttributes {
    let mask = clamp(alpha, 0.0, 1.0);

    var result = default_material_attributes();

    result.base_color = mix(a.base_color, b.base_color, mask);
    result.normal = blend_normals_rnm(a.normal, b.normal);
    result.roughness = mix(a.roughness, b.roughness, mask);
    result.metallic = mix(a.metallic, b.metallic, mask);
    result.ao = mix(a.ao, b.ao, mask);
    result.emissive = mix(a.emissive, b.emissive, mask);
    result.height = mix(a.height, b.height, mask);

    return result;
}

fn blend_material_attributes_height(
    a: MaterialAttributes,
    b: MaterialAttributes,
    alpha: f32
) -> MaterialAttributes {
    let mask = clamp(alpha, 0.0, 1.0);

    // Разница высот смещает границу смешивания.
    // Более высокий участок второго слоя получает преимущество.
    let height_delta = b.height - a.height;

    let height_weight = clamp(
        mask + height_delta,
        0.0,
        1.0
    );

    var result = default_material_attributes();

    result.base_color = mix(
        a.base_color,
        b.base_color,
        height_weight
    );

    result.normal = blend_normals_rnm(
        a.normal,
        b.normal
    );

    result.roughness = mix(
        a.roughness,
        b.roughness,
        height_weight
    );

    result.metallic = mix(
        a.metallic,
        b.metallic,
        height_weight
    );

    result.ao = mix(
        a.ao,
        b.ao,
        height_weight
    );

    result.emissive = mix(
        a.emissive,
        b.emissive,
        height_weight
    );

    result.height = mix(
        a.height,
        b.height,
        height_weight
    );

    return result;
}

fn blend_material_attributes_add(
    a: MaterialAttributes,
    b: MaterialAttributes,
    alpha: f32
) -> MaterialAttributes {
    let mask = clamp(alpha, 0.0, 1.0);

    var result = a;
    result.base_color = clamp(a.base_color + b.base_color * mask, vec3<f32>(0.0), vec3<f32>(1.0));
    result.normal = blend_normals_whiteout(a.normal, mix(vec3<f32>(0.0, 0.0, 1.0), b.normal, mask));
    result.roughness = mix(a.roughness, b.roughness, mask);
    result.metallic = clamp(a.metallic + b.metallic * mask, 0.0, 1.0);
    result.ao = mix(a.ao, a.ao * b.ao, mask);
    result.emissive = a.emissive + b.emissive * mask;
    result.height = max(a.height, b.height * mask);

    return result;
}

fn blend_material_attributes_multiply(
    a: MaterialAttributes,
    b: MaterialAttributes,
    alpha: f32
) -> MaterialAttributes {
    let mask = clamp(alpha, 0.0, 1.0);

    var result = a;
    result.base_color = mix(a.base_color, a.base_color * b.base_color, mask);
    result.normal = blend_normals_whiteout(a.normal, mix(vec3<f32>(0.0, 0.0, 1.0), b.normal, mask));
    result.roughness = mix(a.roughness, a.roughness * b.roughness, mask);
    result.metallic = mix(a.metallic, a.metallic * b.metallic, mask);
    result.ao = mix(a.ao, a.ao * b.ao, mask);
    result.emissive = mix(a.emissive, a.emissive * b.emissive, mask);
    result.height = mix(a.height, a.height * b.height, mask);

    return result;
}

fn monu_world_grid(
    world_position: vec3<f32>,
    world_normal: vec3<f32>,
    cell_size: f32,
    line_width: f32,
    base_color: vec3<f32>,
    line_color: vec3<f32>
) -> vec3<f32> {
    let p = world_position / max(cell_size, 0.0001);
    let dx = dpdx(p);
    let dy = dpdy(p);

    let uv_deriv = vec3<f32>(
        length(vec2<f32>(dx.x, dy.x)),
        length(vec2<f32>(dx.y, dy.y)),
        length(vec2<f32>(dx.z, dy.z))
    );

    let width = clamp(line_width, 0.0, 0.5);
    let target_width = vec3<f32>(width);
    let draw_width = min(max(target_width, uv_deriv), vec3<f32>(0.5));
    let line_aa = uv_deriv * 1.5;

    let grid_uv = vec3<f32>(1.0) - abs(fract(p) * 2.0 - vec3<f32>(1.0));
    let lines = smoothstep(
        draw_width + line_aa,
        draw_width - line_aa,
        grid_uv
    );

    let n = normalize(world_normal);
    let axis_mask = clamp(
        (vec3<f32>(1.0) - abs(n)) * 1.35,
        vec3<f32>(0.0),
        vec3<f32>(1.0)
    );

    let masked = lines * axis_mask;
    let grid_mask = max(masked.x, max(masked.y, masked.z));

    return mix(base_color, line_color, clamp(grid_mask, 0.0, 1.0));
}

fn sample_layer_attributes(
    uv: vec2<f32>,
    layer_idx: u32
) -> MaterialAttributes {
    let max_layer = max(i32(instance_params.layer_count), 1) - 1;
    let safe_layer = clamp(i32(layer_idx), 0, max_layer);

    let albedo_height = textureSample(
        albedo_height_array,
        material_texture_sampler,
        uv,
        safe_layer
    );

    let normal_rg = textureSample(
        normal_array,
        material_texture_sampler,
        uv,
        safe_layer
    ).rg;

    let orm = textureSample(
        orm_array,
        material_texture_sampler,
        uv,
        safe_layer
    );

    let normal_xy = normal_rg * 2.0 - vec2<f32>(1.0);
    let normal_z = sqrt(max(1.0 - dot(normal_xy, normal_xy), 0.0));

    var result = default_material_attributes();
    result.base_color = albedo_height.rgb;
    result.height = albedo_height.a;
    result.normal = normalize(vec3<f32>(normal_xy, normal_z));
    result.roughness = orm.r;
    result.ao = orm.g;
    result.metallic = orm.b;

    return result;
}

fn sample_layer_attributes_triplanar(
    world_pos: vec3<f32>,
    world_normal: vec3<f32>,
    layer_idx: u32,
    scale: f32,
    sharpness: f32
) -> MaterialAttributes {
    let blend = pow(abs(normalize(world_normal)), vec3<f32>(max(sharpness, 1.0)));
    let w = blend / max(blend.x + blend.y + blend.z, 0.00001);

    let ax = sample_layer_attributes(world_pos.zy * scale, layer_idx);
    let ay = sample_layer_attributes(world_pos.xz * scale, layer_idx);
    let az = sample_layer_attributes(world_pos.xy * scale, layer_idx);

    var res = default_material_attributes();
    res.base_color = ax.base_color * w.x + ay.base_color * w.y + az.base_color * w.z;
    res.normal = normalize(ax.normal * w.x + ay.normal * w.y + az.normal * w.z);
    res.roughness = ax.roughness * w.x + ay.roughness * w.y + az.roughness * w.z;
    res.metallic = ax.metallic * w.x + ay.metallic * w.y + az.metallic * w.z;
    res.ao = ax.ao * w.x + ay.ao * w.y + az.ao * w.z;
    res.height = ax.height * w.x + ay.height * w.y + az.height * w.z;
    return res;
}


"#;
