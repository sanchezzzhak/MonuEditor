use super::graph::*;
use std::collections::{HashMap, HashSet};
use std::fmt::Write;

#[derive(Debug, Clone)]
pub struct CompiledGraph {
    pub wgsl_source: String,
    pub scalar_slots: HashMap<String, usize>,
    pub vector_slots: HashMap<String, usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MaterialCompileError {
    TooManyScalarParameters {
        count: usize,
        capacity: usize,
    },
    TooManyVectorParameters {
        count: usize,
        capacity: usize,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum WgslType {
    Float,
    Vec2,
    Vec3,
    TextureSlot,
}

struct CodegenCtx<'a> {
    graph: &'a MaterialGraphAsset,
    body: String,
    visited: HashMap<NodeId, (String, WgslType)>,
    visiting: HashSet<NodeId>,
    scalar_slots: HashMap<String, usize>,
    vector_slots: HashMap<String, usize>,
}

impl<'a> CodegenCtx<'a> {

    fn collect_parameter_slots(
        graph: &MaterialGraphAsset,
    ) -> Result<
        (HashMap<String, usize>, HashMap<String, usize>),
        MaterialCompileError,
        > {
        const MAX_SCALARS: usize = 32;
        const MAX_VECTORS: usize = 16;

        fn visit(
            graph: &MaterialGraphAsset,
            node_id: NodeId,
            visited: &mut HashSet<NodeId>,
            scalars: &mut HashMap<String, usize>,
            vectors: &mut HashMap<String, usize>,
        ) -> Result<(), MaterialCompileError> {
            if !visited.insert(node_id) {
                return Ok(());
            }

            let Some(node) = graph.nodes.iter().find(|node| node.id == node_id) else {
                return Ok(());
            };

            match &node.kind {
                MaterialNodeKind::ScalarParam { name, .. } => {
                    if !scalars.contains_key(name) {
                        let count = scalars.len() + 1;

                        if count > MAX_SCALARS {
                            return Err(MaterialCompileError::TooManyScalarParameters {
                                count,
                                capacity: MAX_SCALARS,
                            });
                        }

                        scalars.insert(name.clone(), count - 1);
                    }
                }

                MaterialNodeKind::VectorParam { name, .. } => {
                    if !vectors.contains_key(name) {
                        let count = vectors.len() + 1;

                        if count > MAX_VECTORS {
                            return Err(MaterialCompileError::TooManyVectorParameters {
                                count,
                                capacity: MAX_VECTORS,
                            });
                        }

                        vectors.insert(name.clone(), count - 1);
                    }
                }

                _ => {}
            }

            for input in &node.inputs {
                if let Some(link) = graph.links.iter().find(|link| link.to_pin == input.id) {
                    visit(
                        graph,
                        link.from_node,
                        visited,
                        scalars,
                        vectors,
                    )?;
                }
            }

            Ok(())
        }

        let mut scalars = HashMap::new();
        let mut vectors = HashMap::new();
        let mut visited = HashSet::new();

        let output_id = graph.nodes
            .iter()
            .find(|node| matches!(node.kind, MaterialNodeKind::Output))
            .map(|node| node.id);

        if let Some(output_id) = output_id {
            visit(
                graph,
                output_id,
                &mut visited,
                &mut scalars,
                &mut vectors,
            )?;
        }

        Ok((scalars, vectors))
    }

    fn scalar_idx(&self, name: &str) -> usize {
        *self.scalar_slots
        .get(name)
        .expect("Scalar parameter slot must be collected before code generation")
    }

    fn vector_idx(&self, name: &str) -> usize {
        *self.vector_slots
        .get(name)
        .expect("Vector parameter slot must be collected before code generation")
    }

    fn read_input(&mut self, node_id: NodeId, in_idx: usize, expected: WgslType, fallback: &str) -> String {
        let Some(node) = self.graph.nodes.iter().find(|n| n.id == node_id) else {
            return fallback.to_string();
        };
        let Some(pin) = node.inputs.get(in_idx) else {
            return fallback.to_string();
        };
        let Some(link) = self.graph.links.iter().find(|l| l.to_pin == pin.id) else {
            return fallback.to_string();
        };
        let Some((expr, actual_ty)) = self.emit_node(link.from_node) else {
            return fallback.to_string();
        };
        cast_wgsl(&expr, actual_ty, expected)
    }

    fn emit_node(&mut self, node_id: NodeId) -> Option<(String, WgslType)> {
        if let Some(cached) = self.visited.get(&node_id) {
            return Some(cached.clone());
        }
        if !self.visiting.insert(node_id) {
            return None; // защита от циклов в графе
        }
        let node = self.graph.nodes.iter().find(|n| n.id == node_id)?.clone();
        let var = format!("v_{}", node.id);

        let (expr, ty) = match &node.kind {
            MaterialNodeKind::ConstFloat(v) => (format!("{v:.5}"), WgslType::Float),
            MaterialNodeKind::ConstVec3(c) => (format!("vec3<f32>({:.5}, {:.5}, {:.5})", c[0], c[1], c[2]), WgslType::Vec3),
            MaterialNodeKind::ScalarParam { name, .. } => {
                let idx = self.scalar_idx(name);
                (format!("u_params.scalars[{}][{}]", idx / 4, idx % 4), WgslType::Float)
            }
            MaterialNodeKind::VectorParam { name, .. } => {
                let idx = self.vector_idx(name);
                (format!("u_params.vectors[{idx}].xyz"), WgslType::Vec3)
            }
            MaterialNodeKind::TextureSlotParam { slot_index, .. } => {
                (format!("i32({slot_index}u)"), WgslType::TextureSlot)
            }
            MaterialNodeKind::WorldPosition => ("in.world_position.xyz".into(), WgslType::Vec3),
            MaterialNodeKind::WorldNormal => ("normalize(in.world_normal)".into(), WgslType::Vec3),
            MaterialNodeKind::UvCoord => ("in.uv".into(), WgslType::Vec2),
            MaterialNodeKind::VertexColor => ("in.color.xyz".into(), WgslType::Vec3),
            MaterialNodeKind::Texture2DSample { uv_scale } => {
                let tex = self.read_input(node.id, 0, WgslType::TextureSlot, "0");
                let uv = self.read_input(node.id, 1, WgslType::Vec2, "in.uv");
                (format!("sample_layer_2d({uv} * {uv_scale:.5}, {tex})"), WgslType::Vec3)
            }
            MaterialNodeKind::TriplanarSample { sharpness } => {
                let tex = self.read_input(node.id, 0, WgslType::TextureSlot, "0");
                let scale = self.read_input(node.id, 1, WgslType::Float, "0.1");
                (format!("sample_layer_triplanar(in.world_position.xyz, normalize(in.world_normal), {tex}, {scale}, {sharpness:.3})"), WgslType::Vec3)
            }
            MaterialNodeKind::Add => {
                let a = self.read_input(node.id, 0, WgslType::Vec3, "vec3<f32>(0.0)");
                let b = self.read_input(node.id, 1, WgslType::Vec3, "vec3<f32>(0.0)");
                (format!("({a} + {b})"), WgslType::Vec3)
            }
            MaterialNodeKind::Multiply => {
                let a = self.read_input(node.id, 0, WgslType::Vec3, "vec3<f32>(1.0)");
                let b = self.read_input(node.id, 1, WgslType::Vec3, "vec3<f32>(1.0)");
                (format!("({a} * {b})"), WgslType::Vec3)
            }
            MaterialNodeKind::Lerp | MaterialNodeKind::LayerBlend => {
                let a = self.read_input(node.id, 0, WgslType::Vec3, "vec3<f32>(0.0)");
                let b = self.read_input(node.id, 1, WgslType::Vec3, "vec3<f32>(1.0)");
                let alpha = self.read_input(node.id, 2, WgslType::Float, "0.5");
                (format!("mix({a}, {b}, clamp({alpha}, 0.0, 1.0))"), WgslType::Vec3)
            }
            MaterialNodeKind::Smoothstep { edge0, edge1 } => {
                let v = self.read_input(node.id, 0, WgslType::Float, "0.5");
                (format!("smoothstep({edge0:.4}, {edge1:.4}, {v})"), WgslType::Float)
            }
            MaterialNodeKind::SlopeMask => {
                ("(1.0 - clamp(normalize(in.world_normal).y, 0.0, 1.0))".into(), WgslType::Float)
            }
            MaterialNodeKind::HeightMask { min_h, max_h } => {
                (format!("smoothstep({min_h:.3}, {max_h:.3}, in.world_position.y)"), WgslType::Float)
            }
            MaterialNodeKind::Output => return None,
            MaterialNodeKind::LayerMask { layer_index } => {
                let ch = ["x", "y", "z", "w"][(*layer_index as usize).min(3)];
                (format!("read_vertex_mask_{ch}(in)"), WgslType::Float)
            }

        };

        let _ = writeln!(self.body, "    let {var} = {expr};");
        self.visiting.remove(&node_id);
        self.visited.insert(node_id, (var.clone(), ty));
        Some((var, ty))
    }
}

fn cast_wgsl(expr: &str, from: WgslType, to: WgslType) -> String {
    if from == to {
        return expr.to_string();
    }
    match (from, to) {
        (WgslType::Float, WgslType::Vec3) => format!("vec3<f32>({expr})"),
        (WgslType::Float, WgslType::Vec2) => format!("vec2<f32>({expr})"),
        (WgslType::Vec3, WgslType::Float) => format!("({expr}).x"),
        _ => expr.to_string(),
    }
}

pub fn try_compile_graph_to_wgsl(
    graph: &MaterialGraphAsset,
) -> Result<CompiledGraph, MaterialCompileError> {
    let (scalar_slots, vector_slots) = CodegenCtx::collect_parameter_slots(graph)?;
    let mut ctx = CodegenCtx {
        graph,
        body: String::new(),
        visited: HashMap::new(),
        visiting: HashSet::new(),
        scalar_slots,
        vector_slots,
    };

    let out_id = graph.nodes.iter().find(|n| matches!(n.kind, MaterialNodeKind::Output)).map(|n| n.id).unwrap_or(0);
    let base_col = ctx.read_input(out_id, 0, WgslType::Vec3, "vec3<f32>(0.7, 0.7, 0.7)");
    let roughness = ctx.read_input(out_id, 1, WgslType::Float, "0.85");
    let metallic = ctx.read_input(out_id, 2, WgslType::Float, "0.0");
    let emissive = ctx.read_input(out_id, 3, WgslType::Vec3, "vec3<f32>(0.0)");

    let wgsl_source = format!(
        r#"#import bevy_pbr::{{
        pbr_fragment::pbr_input_from_standard_material,
        forward_io::{{VertexOutput, FragmentOutput}},
        pbr_functions::apply_pbr_lighting,
        }}

        struct InstanceParams {{
        scalars: array<vec4<f32>, 8>,
        vectors: array<vec4<f32>, 16>,
        layer_count: u32,
        _pad0: u32,
        _pad1: u32,
        _pad2: u32,
        }};

        @group(#{{MATERIAL_BIND_GROUP}}) @binding(100) var<uniform> u_params: InstanceParams;
        @group(#{{MATERIAL_BIND_GROUP}}) @binding(101) var layer_tex_array: texture_2d_array<f32>;
        @group(#{{MATERIAL_BIND_GROUP}}) @binding(102) var layer_tex_sampler: sampler;

        fn clamp_layer(idx: i32) -> i32 {{
        let max_i = i32(max(u_params.layer_count, 1u)) - 1;
        return clamp(idx, 0, max_i);
        }}

        fn sample_layer_2d(uv: vec2<f32>, idx: i32) -> vec3<f32> {{
        return textureSample(layer_tex_array, layer_tex_sampler, uv, clamp_layer(idx)).rgb;
        }}

        fn sample_layer_triplanar(wp: vec3<f32>, wn: vec3<f32>, idx: i32, scale: f32, sharp: f32) -> vec3<f32> {{
        let l = clamp_layer(idx);
        var b = pow(abs(wn), vec3<f32>(max(sharp, 1.0)));
        b = b / max(b.x + b.y + b.z, 0.0001);
        let cx = textureSample(layer_tex_array, layer_tex_sampler, wp.zy * scale, l).rgb;
        let cy = textureSample(layer_tex_array, layer_tex_sampler, wp.xz * scale, l).rgb;
        let cz = textureSample(layer_tex_array, layer_tex_sampler, wp.xy * scale, l).rgb;
        return cx * b.x + cy * b.y + cz * b.z;
        }}

        fn read_vertex_mask_x(in: VertexOutput) -> f32 {{
        #ifdef VERTEX_COLORS
        return in.color.x;
        #else
        return 1.0;
        #endif
        }}

        fn read_vertex_mask_y(in: VertexOutput) -> f32 {{
        #ifdef VERTEX_COLORS
        return in.color.y;
        #else
        return 0.0;
        #endif
        }}

        fn read_vertex_mask_z(in: VertexOutput) -> f32 {{
        #ifdef VERTEX_COLORS
        return in.color.z;
        #else
        return 0.0;
        #endif
        }}

        fn read_vertex_mask_w(in: VertexOutput) -> f32 {{
        #ifdef VERTEX_COLORS
        return in.color.w;
        #else
        return 0.0;
        #endif
        }}

        @fragment
        fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {{
        var pbr_input = pbr_input_from_standard_material(in, is_front);
        {}
        pbr_input.material.base_color = vec4<f32>(clamp({}, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
        pbr_input.material.perceptual_roughness = clamp({}, 0.05, 1.0);
        pbr_input.material.metallic = clamp({}, 0.0, 1.0);
        pbr_input.material.emissive = vec4<f32>({}, 1.0);

        var out: FragmentOutput;
        out.color = apply_pbr_lighting(pbr_input);
        return out;
        }}
        "#,
        ctx.body, base_col, roughness, metallic, emissive
    );

    Ok(CompiledGraph {
        wgsl_source,
        scalar_slots: ctx.scalar_slots,
        vector_slots: ctx.vector_slots,
    })
}

/// Совместимый вариант API для существующих вызовов.
/// Для обработки ошибок компиляции используйте `try_compile_graph_to_wgsl`.
pub fn compile_graph_to_wgsl(graph: &MaterialGraphAsset) -> CompiledGraph {
    try_compile_graph_to_wgsl(graph).expect("Material graph compilation failed")
}
