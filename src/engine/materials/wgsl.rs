use std::collections::HashMap;

use super::ir::{
    IrInstruction,
    IrInstructionKind,
    IrValueRef,
    IrValueType,
    MaterialGraphIR,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WgslGenerationError {
    MissingOutput,
    MissingInput { node_id: u32, input_index: usize },
    MissingSource { node_id: u32, pin_id: u32 },
    UnsupportedNode { node_id: u32, kind: &'static str },
    UnsupportedConversion { from: IrValueType, to: IrValueType },
    InvalidNumericValue { node_id: u32 },
    ParameterCapacityExceeded { kind: &'static str, capacity: usize },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WgslParameterLayout {
    /// Scalar slot indices. One slot is one f32 in the packed 32-value array.
    pub scalar_slots: HashMap<String, usize>,
    /// Vector slot indices. One slot is one vec4 in the 16-value array.
    pub vector_slots: HashMap<String, usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedWgsl {
    pub source: String,
    pub parameters: WgslParameterLayout,
}

#[derive(Debug, Clone)]
struct GeneratedValue {
    expression: String,
    value_type: IrValueType,
}

pub struct WgslGenerator;

impl WgslGenerator {
    /// Compatibility API for callers that only need the generated source.
    pub fn generate(ir: &MaterialGraphIR) -> Result<String, WgslGenerationError> {
        Ok(Self::generate_with_layout(ir)?.source)
    }

    /// Generates WGSL and the parameter-slot layout required by the runtime.
    pub fn generate_with_layout(
        ir: &MaterialGraphIR,
    ) -> Result<GeneratedWgsl, WgslGenerationError> {
        let mut optimized = ir.clone();
        optimized.optimize();

        let parameters = Self::collect_parameter_slots(&optimized.instructions)?;

        let output = optimized
            .instructions
            .iter()
            .find(|instruction| matches!(&instruction.kind, IrInstructionKind::Output))
            .ok_or(WgslGenerationError::MissingOutput)?;

        let mut values: HashMap<IrValueRef, GeneratedValue> = HashMap::new();
        let mut body = String::new();

        for instruction in &optimized.instructions {
            if matches!(&instruction.kind, IrInstructionKind::Output) {
                continue;
            }

            let expression = Self::generate_expression(
                instruction,
                &values,
                &parameters,
            )?;

            let output_pin = instruction.outputs.first().ok_or(
                WgslGenerationError::UnsupportedNode {
                    node_id: instruction.node_id,
                    kind: "Node without output",
                },
            )?;

            let variable = Self::variable_name(instruction.node_id, output_pin.pin_id);
            let wgsl_type = Self::wgsl_type(output_pin.value_type);

            body.push_str(&format!(
                "    let {variable}: {wgsl_type} = {expression};\n"
            ));

            values.insert(
                IrValueRef {
                    node_id: instruction.node_id,
                    pin_id: output_pin.pin_id,
                },
                GeneratedValue {
                    expression: variable,
                    value_type: output_pin.value_type,
                },
            );
        }

        let base_color = Self::output_expression(
            output,
            0,
            IrValueType::Vec3,
            &values,
            "vec3<f32>(1.0, 1.0, 1.0)",
        )?;
        let roughness = Self::output_expression(
            output,
            1,
            IrValueType::Float,
            &values,
            "0.5",
        )?;
        let metallic = Self::output_expression(
            output,
            2,
            IrValueType::Float,
            &values,
            "0.0",
        )?;
        let emissive = Self::output_expression(
            output,
            3,
            IrValueType::Vec3,
            &values,
            "vec3<f32>(0.0, 0.0, 0.0)",
        )?;

        const WORLD_GRID_WGSL: &str = r#"
            fn eval_grid_plane(coord: vec2<f32>, line_width: f32) -> f32 {
                let cell_distance = abs(fract(coord - vec2<f32>(0.5)) - vec2<f32>(0.5));
                let aa = max(fwidth(coord) * 0.75, vec2<f32>(0.00001));

                let lx = 1.0 - smoothstep(
                    line_width * 0.5,
                    line_width * 0.5 + aa.x,
                    cell_distance.x
                );

                let ly = 1.0 - smoothstep(
                    line_width * 0.5,
                    line_width * 0.5 + aa.y,
                    cell_distance.y
                );

                return max(lx, ly);
            }

            fn monu_world_grid(
                world_position: vec3<f32>,
                world_normal: vec3<f32>,
                cell_size: f32,
                line_width: f32,
                base_color: vec3<f32>,
                line_color: vec3<f32>
            ) -> vec3<f32> {
                let n = normalize(world_normal);
                let scale = max(cell_size, 0.0001);

                // Основная проекция сверху.
                let grid_top = eval_grid_plane(
                    world_position.xz / scale,
                    line_width
                );

                // Боковые проекции.
                let grid_yz = eval_grid_plane(
                    world_position.zy / scale,
                    line_width
                );

                let grid_xy = eval_grid_plane(
                    world_position.xy / scale,
                    line_width
                );

                // Вес боковых проекций определяется направлением поверхности.
                let side_normal = abs(n.xz);
                let side_sum = max(side_normal.x + side_normal.y, 0.0001);

                let side_grid = (
                    grid_yz * side_normal.x +
                    grid_xy * side_normal.y
                ) / side_sum;

                // Плавный переход между 55 и 75 градусами.
                let top_weight = smoothstep(
                    0.258819,
                    0.573576,
                    abs(n.y)
                );

                let grid_mask = mix(
                    side_grid,
                    grid_top,
                    top_weight
                );

                return mix(
                    base_color,
                    line_color,
                    clamp(grid_mask, 0.0, 1.0)
                );
            }
        "#;

        let mut wgsl = String::from(
            "// Generated by Monu Material Graph Compiler\n\n\
             struct MonuMaterialInput {\n\
                 world_position: vec3<f32>,\n\
                 world_normal: vec3<f32>,\n\
                 uv: vec2<f32>,\n\
                 vertex_color: vec3<f32>,\n\
                 height: f32,\n\
                 slope: f32,\n\
             };\n\n\
             struct MonuMaterialParameters {\n\
                 scalars: array<vec4<f32>, 8>,\n\
                 vectors: array<vec4<f32>, 16>,\n\
             };\n\n\
             struct MonuMaterialOutput {\n\
                 base_color: vec3<f32>,\n\
                 roughness: f32,\n\
                 metallic: f32,\n\
                 emissive: vec3<f32>,\n\
             };\n\n\
             fn monu_evaluate_material(\n\
                 input: MonuMaterialInput,\n\
                 params: MonuMaterialParameters\n\
             ) -> MonuMaterialOutput {\n",
        );
        wgsl.push_str(WORLD_GRID_WGSL);
        wgsl.push_str(&body);
        wgsl.push_str(&format!(
            "    return MonuMaterialOutput(\n\
                 {base_color},\n\
                 {roughness},\n\
                 {metallic},\n\
                 {emissive}\n\
             );\n\
             }}\n"
        ));

        Ok(GeneratedWgsl {
            source: wgsl,
            parameters,
        })
    }

    fn generate_expression(
        instruction: &IrInstruction,
        values: &HashMap<IrValueRef, GeneratedValue>,
        parameters: &WgslParameterLayout,
    ) -> Result<String, WgslGenerationError> {
        let node_id = instruction.node_id;

        match &instruction.kind {
            IrInstructionKind::ConstFloat(value) => {
                Self::check_finite(node_id, &[*value])?;
                Ok(Self::format_float(*value))
            }
            IrInstructionKind::ConstVec3(value) => {
                Self::check_finite(node_id, value)?;
                Ok(format!(
                    "vec3<f32>({}, {}, {})",
                    Self::format_float(value[0]),
                    Self::format_float(value[1]),
                    Self::format_float(value[2]),
                ))
            }
            IrInstructionKind::ScalarParam { name, default, .. } => {
                Self::check_finite(node_id, &[*default])?;
                let slot = *parameters.scalar_slots.get(name).ok_or(
                    WgslGenerationError::UnsupportedNode {
                        node_id,
                        kind: "ScalarParam without parameter slot",
                    },
                )?;
                Ok(format!("params.scalars[{}][{}]", slot / 4, slot % 4))
            }
            IrInstructionKind::VectorParam { name, default, .. } => {
                Self::check_finite(node_id, default)?;
                let slot = *parameters.vector_slots.get(name).ok_or(
                    WgslGenerationError::UnsupportedNode {
                        node_id,
                        kind: "VectorParam without parameter slot",
                    },
                )?;
                Ok(format!("params.vectors[{slot}].xyz"))
            }
            IrInstructionKind::WorldPosition => Ok("input.world_position".into()),
            IrInstructionKind::WorldGrid {
                cell_size,
                line_width,
                base_color,
                line_color,
            } => {
                Self::check_finite(
                    node_id,
                    &[
                        *cell_size,
                        *line_width,
                        base_color[0],
                        base_color[1],
                        base_color[2],
                        line_color[0],
                        line_color[1],
                        line_color[2],
                    ],
                )?;

                if *cell_size <= 0.0 || !(0.0..=0.25).contains(line_width) {
                    return Err(WgslGenerationError::InvalidNumericValue { node_id });
                }

                let color = |c: &[f32; 3]| {
                    format!(
                        "vec3<f32>({}, {}, {})",
                        Self::format_float(c[0]),
                        Self::format_float(c[1]),
                        Self::format_float(c[2]),
                    )
                };

                Ok(format!(
                    "monu_world_grid(input.world_position, normalize(input.world_normal), {}, {}, {}, {})",
                    Self::format_float(*cell_size),
                    Self::format_float(*line_width),
                    color(base_color),
                    color(line_color),
                ))
            }
            IrInstructionKind::WorldNormal => Ok("input.world_normal".into()),
            IrInstructionKind::UvCoord => Ok("input.uv".into()),
            IrInstructionKind::VertexColor => Ok("input.vertex_color".into()),
            IrInstructionKind::Add => {
                let a = Self::input(instruction, 0, IrValueType::Vec3, values)?;
                let b = Self::input(instruction, 1, IrValueType::Vec3, values)?;
                Ok(format!("({a} + {b})"))
            }
            IrInstructionKind::Multiply => {
                let a = Self::input(instruction, 0, IrValueType::Vec3, values)?;
                let b = Self::input(instruction, 1, IrValueType::Vec3, values)?;
                Ok(format!("({a} * {b})"))
            }
            IrInstructionKind::Lerp => {
                let a = Self::input(instruction, 0, IrValueType::Vec3, values)?;
                let b = Self::input(instruction, 1, IrValueType::Vec3, values)?;
                let alpha = Self::input(instruction, 2, IrValueType::Float, values)?;
                Ok(format!("mix({a}, {b}, {alpha})"))
            }
            IrInstructionKind::Smoothstep { edge0, edge1 } => {
                Self::check_finite(node_id, &[*edge0, *edge1])?;
                let value = Self::input(instruction, 0, IrValueType::Float, values)?;
                Ok(format!(
                    "smoothstep({}, {}, {value})",
                    Self::format_float(*edge0),
                    Self::format_float(*edge1),
                ))
            }
            IrInstructionKind::SlopeMask => Ok("input.slope".into()),
            IrInstructionKind::HeightMask { min_h, max_h } => {
                Self::check_finite(node_id, &[*min_h, *max_h])?;
                Ok(format!(
                    "smoothstep({}, {}, input.height)",
                    Self::format_float(*min_h),
                    Self::format_float(*max_h),
                ))
            }
            IrInstructionKind::TextureSlotParam { .. } => {
                Err(Self::unsupported(node_id, "TextureSlotParam"))
            }
            IrInstructionKind::Texture2DSample { .. } => {
                Err(Self::unsupported(node_id, "Texture2DSample"))
            }
            IrInstructionKind::TriplanarSample { .. } => {
                Err(Self::unsupported(node_id, "TriplanarSample"))
            }
            IrInstructionKind::LayerBlend => Err(Self::unsupported(node_id, "LayerBlend")),
            IrInstructionKind::LayerMask { .. } => Err(Self::unsupported(node_id, "LayerMask")),
            IrInstructionKind::Output => unreachable!("Output is handled separately"),
        }
    }

    fn input(
        instruction: &IrInstruction,
        index: usize,
        expected: IrValueType,
        values: &HashMap<IrValueRef, GeneratedValue>,
    ) -> Result<String, WgslGenerationError> {
        let binding = instruction.inputs.get(index).ok_or(
            WgslGenerationError::MissingInput {
                node_id: instruction.node_id,
                input_index: index,
            },
        )?;
        let source = binding.source.ok_or(WgslGenerationError::MissingInput {
            node_id: instruction.node_id,
            input_index: index,
        })?;
        let value = values.get(&source).ok_or(WgslGenerationError::MissingSource {
            node_id: source.node_id,
            pin_id: source.pin_id,
        })?;

        Self::convert(&value.expression, value.value_type, expected)
    }

    fn output_expression(
        output: &IrInstruction,
        index: usize,
        expected: IrValueType,
        values: &HashMap<IrValueRef, GeneratedValue>,
        default: &str,
    ) -> Result<String, WgslGenerationError> {
        let Some(binding) = output.inputs.get(index) else {
            return Ok(default.into());
        };
        let Some(source) = binding.source else {
            return Ok(default.into());
        };
        let value = values.get(&source).ok_or(WgslGenerationError::MissingSource {
            node_id: source.node_id,
            pin_id: source.pin_id,
        })?;

        Self::convert(&value.expression, value.value_type, expected)
    }

    fn convert(
        expression: &str,
        from: IrValueType,
        to: IrValueType,
    ) -> Result<String, WgslGenerationError> {
        if from == to {
            return Ok(expression.into());
        }

        match (from, to) {
            (IrValueType::Float, IrValueType::Vec3) => {
                Ok(format!("vec3<f32>({expression})"))
            }
            (IrValueType::Vec3, IrValueType::Float) => {
                Ok(format!("({expression}).x"))
            }
            _ => Err(WgslGenerationError::UnsupportedConversion { from, to }),
        }
    }

    fn collect_parameter_slots(
        instructions: &[IrInstruction],
    ) -> Result<WgslParameterLayout, WgslGenerationError> {
        const MAX_SCALARS: usize = 32;
        const MAX_VECTORS: usize = 16;

        let mut scalar_slots = HashMap::new();
        let mut vector_slots = HashMap::new();

        // IR instructions are topologically ordered, so slot assignment is deterministic.
        for instruction in instructions {
            match &instruction.kind {
                IrInstructionKind::ScalarParam { name, .. } => {
                    if !scalar_slots.contains_key(name) {
                        let slot = scalar_slots.len();
                        if slot >= MAX_SCALARS {
                            return Err(WgslGenerationError::ParameterCapacityExceeded {
                                kind: "Scalar",
                                capacity: MAX_SCALARS,
                            });
                        }
                        scalar_slots.insert(name.clone(), slot);
                    }
                }
                IrInstructionKind::VectorParam { name, .. } => {
                    if !vector_slots.contains_key(name) {
                        let slot = vector_slots.len();
                        if slot >= MAX_VECTORS {
                            return Err(WgslGenerationError::ParameterCapacityExceeded {
                                kind: "Vector",
                                capacity: MAX_VECTORS,
                            });
                        }
                        vector_slots.insert(name.clone(), slot);
                    }
                }
                _ => {}
            }
        }

        Ok(WgslParameterLayout {
            scalar_slots,
            vector_slots,
        })
    }

    fn variable_name(node_id: u32, pin_id: u32) -> String {
        format!("n{node_id}_p{pin_id}")
    }

    fn wgsl_type(value_type: IrValueType) -> &'static str {
        match value_type {
            IrValueType::Float => "f32",
            IrValueType::Vec2 => "vec2<f32>",
            IrValueType::Vec3 => "vec3<f32>",
            IrValueType::Vec4 => "vec4<f32>",
            IrValueType::TextureSlot => "u32",
        }
    }

    fn format_float(value: f32) -> String {
        let formatted = format!("{value:?}");
        if formatted.contains('.') || formatted.contains('e') {
            formatted
        } else {
            format!("{formatted}.0")
        }
    }

    fn check_finite(node_id: u32, values: &[f32]) -> Result<(), WgslGenerationError> {
        if values.iter().any(|value| !value.is_finite()) {
            return Err(WgslGenerationError::InvalidNumericValue { node_id });
        }
        Ok(())
    }

    fn unsupported(node_id: u32, kind: &'static str) -> WgslGenerationError {
        WgslGenerationError::UnsupportedNode { node_id, kind }
    }
}

#[cfg(test)]
#[path = "wgsl_tests.rs"]
mod wgsl_tests;
