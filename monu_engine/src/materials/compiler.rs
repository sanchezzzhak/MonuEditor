use super::graph::*;
use std::collections::{HashMap, HashSet};
use std::fmt::Write;

#[derive(Debug, Clone)]
pub struct CompiledGraph {
    /// Полный WGSL для автономного использования и диагностики.
    pub wgsl_source: String,
    /// Функция графа для включения в общий Material Shader.
    pub wgsl_function: String,
    pub scalar_slots: HashMap<String, usize>,
    pub vector_slots: HashMap<String, usize>,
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
}

/// Проверяет параметры узлов, которые напрямую попадают в генерируемый WGSL
/// или индексируют ограниченные ресурсы шейдера.
/// Эти проверки дополняют структурную валидацию MaterialGraphAsset.
fn validate_codegen_parameters(graph: &MaterialGraphAsset) -> Vec<GraphDiagnostic> {
    const MAX_TEXTURE_SLOTS: u32 = 32;
    const VERTEX_COLOR_CHANNELS: u32 = 4;

    let mut diagnostics: Vec<GraphDiagnostic> = graph
        .validate()
        .into_iter()
        .filter(|diagnostic| diagnostic.severity == GraphDiagnosticSeverity::Error)
        .collect();

    for node in &graph.nodes {
        let mut push = |code, message: String| {
            diagnostics.push(GraphDiagnostic {
                severity: GraphDiagnosticSeverity::Error,
                code,
                message,
                node_id: Some(node.id),
                pin_id: None,
            });
        };

        match &node.kind {
            MaterialNodeKind::VectorParam { name, default }
                if default.iter().any(|value| !value.is_finite()) =>
                {
                    push(
                        GraphDiagnosticCode::InvalidNumericValue,
                        format!("Vector parameter '{name}' contains a non-finite default value"),
                    );
                }
            MaterialNodeKind::Texture2DSample { uv_scale } if !uv_scale.is_finite() => {
                push(
                    GraphDiagnosticCode::InvalidNumericValue,
                    "Texture2DSample UV scale must be finite".into(),
                );
            }
            MaterialNodeKind::TriplanarSample { sharpness } => {
                if !sharpness.is_finite() {
                    push(
                        GraphDiagnosticCode::InvalidNumericValue,
                        "TriplanarSample sharpness must be finite".into(),
                    );
                } else if *sharpness <= 0.0 {
                    push(
                        GraphDiagnosticCode::InvalidParameterRange,
                        "TriplanarSample sharpness must be greater than zero".into(),
                    );
                }
            }
            MaterialNodeKind::TextureSlotParam { slot_index, .. }
                if *slot_index >= MAX_TEXTURE_SLOTS =>
                {
                    push(
                        GraphDiagnosticCode::InvalidParameterRange,
                        format!(
                            "Texture slot index {slot_index} exceeds the maximum supported index {}",
                            MAX_TEXTURE_SLOTS - 1
                        ),
                    );
                }
            MaterialNodeKind::LayerMask { layer_index }
                if *layer_index >= VERTEX_COLOR_CHANNELS =>
                {
                    push(
                        GraphDiagnosticCode::InvalidParameterRange,
                        format!(
                            "LayerMask channel index {layer_index} is invalid; expected 0..{}",
                            VERTEX_COLOR_CHANNELS - 1
                        ),
                    );
                }
            _ => {}
        }
    }

    diagnostics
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
            MaterialNodeKind::UvCoord => {
                ("read_vertex_uv(in)".into(), WgslType::Vec2)
            }
            MaterialNodeKind::VertexColor => {
                ("read_vertex_color(in)".into(), WgslType::Vec3)
            }
            MaterialNodeKind::Texture2DSample { uv_scale } => {
                let tex = self.read_input(node.id, 0, WgslType::TextureSlot, "0");
                let uv = self.read_input(node.id, 1, WgslType::Vec2, "read_vertex_uv(in)");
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

/// Собирает общий WGSL для нескольких Material Graph.
///
/// Каждый граф представлен отдельной заранее скомпилированной функцией.
/// Выбор функции выполняется по `u_params.graph_index`, без интерпретации
/// графа в рантайме.
pub fn assemble_material_shader(graphs: &[(u32, String)]) -> String {
    let mut sorted_graphs = graphs.to_vec();
    sorted_graphs.sort_by_key(|(index, _)| *index);

    let fallback_function = r#"
        fn evaluate_graph_fallback(input: VertexOutput) -> GraphMaterialOutput {
        var result: GraphMaterialOutput;
        result.base_color = vec3<f32>(0.7, 0.7, 0.7);
        result.roughness = 0.85;
        result.metallic = 0.0;
        result.emissive = vec3<f32>(0.0);
        return result;
        }
        "#;




    if sorted_graphs.is_empty() {
        return material_shader_header().to_string()
            + &fallback_function
            + &material_shader_fragment("evaluate_graph_fallback", &[]);
    }

    let default_function = format!("evaluate_graph_{}", sorted_graphs[0].0);
    let mut functions = String::new();
    let mut dispatch_cases = Vec::new();

    for (index, function) in &sorted_graphs {
        functions.push_str(function);
        functions.push('\n');

        if *index != sorted_graphs[0].0 {
            dispatch_cases.push((*index, format!("evaluate_graph_{index}")));
        }
    }

    material_shader_header().to_string()
    + &functions
    + &material_shader_fragment(&default_function, &dispatch_cases)
}

fn material_shader_header() -> &'static str {
    r#"#import bevy_pbr::{
    pbr_fragment::pbr_input_from_standard_material,
    forward_io::{VertexOutput, FragmentOutput},
    pbr_functions::{
    apply_pbr_lighting,
    main_pass_post_lighting_processing,
    },
    }

    struct InstanceParams {
    scalars: array<vec4<f32>, 8>,
    vectors: array<vec4<f32>, 16>,
    graph_index: u32,
    layer_count: u32,
    _pad0: u32,
    _pad1: u32,
    }

    struct GraphMaterialOutput {
    base_color: vec3<f32>,
    roughness: f32,
    metallic: f32,
    emissive: vec3<f32>,
    }

    @group(#{MATERIAL_BIND_GROUP}) @binding(100) var<uniform> u_params: InstanceParams;
    @group(#{MATERIAL_BIND_GROUP}) @binding(101) var layer_tex_array: texture_2d_array<f32>;
    @group(#{MATERIAL_BIND_GROUP}) @binding(102) var layer_tex_sampler: sampler;

    fn clamp_layer(idx: i32) -> i32 {
    let max_i = i32(max(u_params.layer_count, 1u)) - 1;
    return clamp(idx, 0, max_i);
    }

    fn sample_layer_2d(uv: vec2<f32>, idx: i32) -> vec3<f32> {
    return textureSample(layer_tex_array, layer_tex_sampler, uv, clamp_layer(idx)).rgb;
    }

    fn sample_layer_triplanar(wp: vec3<f32>, wn: vec3<f32>, idx: i32, scale: f32, sharp: f32) -> vec3<f32> {
    let l = clamp_layer(idx);
    var b = pow(abs(wn), vec3<f32>(max(sharp, 1.0)));
    b = b / max(b.x + b.y + b.z, 0.0001);
    let cx = textureSample(layer_tex_array, layer_tex_sampler, wp.zy * scale, l).rgb;
    let cy = textureSample(layer_tex_array, layer_tex_sampler, wp.xz * scale, l).rgb;
    let cz = textureSample(layer_tex_array, layer_tex_sampler, wp.xy * scale, l).rgb;
    return cx * b.x + cy * b.y + cz * b.z;
    }

    fn read_vertex_uv(input: VertexOutput) -> vec2<f32> {
    #ifdef VERTEX_UVS_A
    return input.uv;
    #else
    return vec2<f32>(0.0);
    #endif
    }

    fn read_vertex_color(input: VertexOutput) -> vec3<f32> {
    #ifdef VERTEX_COLORS
    return input.color.xyz;
    #else
    return vec3<f32>(1.0);
    #endif
    }

    fn read_vertex_mask_x(input: VertexOutput) -> f32 {
    #ifdef VERTEX_COLORS
    return input.color.x;
    #else
    return 1.0;
    #endif
    }

    fn read_vertex_mask_y(input: VertexOutput) -> f32 {
    #ifdef VERTEX_COLORS
    return input.color.y;
    #else
    return 0.0;
    #endif
    }

    fn read_vertex_mask_z(input: VertexOutput) -> f32 {
    #ifdef VERTEX_COLORS
    return input.color.z;
    #else
    return 0.0;
    #endif
    }

    fn read_vertex_mask_w(input: VertexOutput) -> f32 {
    #ifdef VERTEX_COLORS
    return input.color.w;
    #else
    return 0.0;
    #endif
    }

    "#
}

fn material_shader_fragment(
    default_function: &str,
    dispatch_cases: &[(u32, String)],
) -> String {
    let mut dispatch = String::new();

    if !dispatch_cases.is_empty() {
        dispatch.push_str("    switch u_params.graph_index {\n");
        for (index, function) in dispatch_cases {
            let _ = writeln!(
                dispatch,
                "        case {index}u: {{ graph_result = {function}(input); }}"
            );
        }
        dispatch.push_str("        default: {}\n    }\n");
    }

    format!(
        r#"@fragment
        fn fragment(input: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {{
        var pbr_input = pbr_input_from_standard_material(input, is_front);
        var graph_result = {default_function}(input);
        {dispatch}
        pbr_input.material.base_color = vec4<f32>(clamp(graph_result.base_color, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
        pbr_input.material.perceptual_roughness = clamp(graph_result.roughness, 0.05, 1.0);
        pbr_input.material.metallic = clamp(graph_result.metallic, 0.0, 1.0);
        pbr_input.material.emissive = vec4<f32>(graph_result.emissive, 0.0);

        var out: FragmentOutput;
        let lit_color = apply_pbr_lighting(pbr_input);
        out.color = main_pass_post_lighting_processing(pbr_input, lit_color,);
        return out;
        }}
        "#
    )
}

/// Компилирует граф в отдельную WGSL-функцию с фиксированным индексом.
pub fn try_compile_graph_to_wgsl_with_index(
    graph: &MaterialGraphAsset,
    graph_index: u32,
) -> Result<CompiledGraph, MaterialCompileError> {
    let diagnostics = validate_codegen_parameters(graph);

    if !diagnostics.is_empty() {
        return Err(MaterialCompileError::InvalidGraph { diagnostics });
    }

    let (scalar_slots, vector_slots) = CodegenCtx::collect_parameter_slots(graph)?;
    let mut ctx = CodegenCtx {
        graph,
        body: String::new(),
        visited: HashMap::new(),
        visiting: HashSet::new(),
        scalar_slots,
        vector_slots,
    };

    let out_id = graph.nodes
        .iter()
        .find(|node| matches!(node.kind, MaterialNodeKind::Output))
        .map(|node| node.id)
        .unwrap_or(0);

    let base_col = ctx.read_input(
        out_id,
        0,
        WgslType::Vec3,
        "vec3<f32>(0.7, 0.7, 0.7)",
    );
    let roughness = ctx.read_input(out_id, 1, WgslType::Float, "0.85");
    let metallic = ctx.read_input(out_id, 2, WgslType::Float, "0.0");
    let emissive = ctx.read_input(
        out_id,
        3,
        WgslType::Vec3,
        "vec3<f32>(0.0)",
    );

    let wgsl_function = format!(
        r#"fn evaluate_graph_{graph_index}(in: VertexOutput) -> GraphMaterialOutput {{
        {body}
        var result: GraphMaterialOutput;
        result.base_color = clamp({base_col}, vec3<f32>(0.0), vec3<f32>(1.0));
        result.roughness = clamp({roughness}, 0.05, 1.0);
        result.metallic = clamp({metallic}, 0.0, 1.0);
        result.emissive = {emissive};
        return result;
        }}
        "#,
        body = ctx.body,
    );

    let wgsl_source = assemble_material_shader(&[(graph_index, wgsl_function.clone())]);

    Ok(CompiledGraph {
        wgsl_source,
        wgsl_function,
        scalar_slots: ctx.scalar_slots,
        vector_slots: ctx.vector_slots,
    })
}

/// Совместимый API: компилирует граф с индексом 0.
pub fn try_compile_graph_to_wgsl(
    graph: &MaterialGraphAsset,
) -> Result<CompiledGraph, MaterialCompileError> {
    try_compile_graph_to_wgsl_with_index(graph, 0)
}

/// Совместимый вариант API для существующих вызовов.
/// Для обработки ошибок компиляции используйте `try_compile_graph_to_wgsl`.
pub fn compile_graph_to_wgsl(graph: &MaterialGraphAsset) -> CompiledGraph {
    try_compile_graph_to_wgsl(graph).expect("Material graph compilation failed")
}

#[cfg(test)]
mod multi_graph_shader_tests {
    use super::*;
    use naga_oil::compose::{
        ComposableModuleDescriptor, Composer, NagaModuleDescriptor, ShaderDefValue,
        ShaderLanguage,
    };

    #[test]
    fn assembles_multiple_graph_functions_and_dispatch_cases() {
        let first = "fn evaluate_graph_0(input: VertexOutput) -> GraphMaterialOutput { return GraphMaterialOutput(vec3<f32>(1.0), 0.5, 0.0, vec3<f32>(0.0)); }".to_string();
        let second = "fn evaluate_graph_1(input: VertexOutput) -> GraphMaterialOutput { return GraphMaterialOutput(vec3<f32>(0.0), 0.8, 0.0, vec3<f32>(0.0)); }".to_string();

        let shader = assemble_material_shader(&[(0, first), (1, second)]);

        assert!(shader.contains("fn evaluate_graph_0"));
        assert!(shader.contains("fn evaluate_graph_1"));
        assert!(shader.contains("switch u_params.graph_index"));
        assert!(shader.contains("case 1u: { graph_result = evaluate_graph_1(input); }"));
    }

    #[test]
    fn graph_indices_are_sorted_before_default_is_selected() {
        let shader = assemble_material_shader(&[
            (7, "fn evaluate_graph_7() {}".to_string()),
            (2, "fn evaluate_graph_2() {}".to_string()),
        ]);

        let default_call = shader.find("var graph_result = evaluate_graph_2(input)").unwrap();
        assert!(default_call < shader.find("case 7u").unwrap());
    }

    #[test]
    fn optional_vertex_attributes_have_safe_fallbacks() {
        let header = material_shader_header();

        assert!(header.contains("#ifdef VERTEX_UVS_A"));
        assert!(header.contains("#ifdef VERTEX_COLORS"));
        assert!(header.contains("return vec2<f32>(0.0);"));
        assert!(header.contains("return vec3<f32>(1.0);"));
    }

    #[test]
    fn compiler_rejects_non_finite_vector_parameter_defaults() {
        let mut graph = MaterialGraphAsset::empty("InvalidVectorDefault");
        graph.add_node(
            [100.0, 100.0],
            MaterialNodeKind::VectorParam {
                name: "Tint".into(),
                default: [1.0, f32::NAN, 1.0],
            },
        );

        let error = try_compile_graph_to_wgsl_with_index(&graph, 0).unwrap_err();
        assert!(matches!(error, MaterialCompileError::InvalidGraph { diagnostics }
                         if diagnostics.iter().any(|diagnostic| diagnostic.code == GraphDiagnosticCode::InvalidNumericValue)));
    }

    #[test]
    fn compiler_rejects_non_finite_texture_uv_scale() {
        let mut graph = MaterialGraphAsset::empty("InvalidTextureScale");
        graph.add_node(
            [100.0, 100.0],
            MaterialNodeKind::Texture2DSample { uv_scale: f32::INFINITY },
        );

        let error = try_compile_graph_to_wgsl_with_index(&graph, 0).unwrap_err();
        assert!(matches!(error, MaterialCompileError::InvalidGraph { diagnostics }
                         if diagnostics.iter().any(|diagnostic| diagnostic.code == GraphDiagnosticCode::InvalidNumericValue)));
    }

    #[test]
    fn compiler_rejects_invalid_triplanar_sharpness() {
        let mut graph = MaterialGraphAsset::empty("InvalidTriplanarSharpness");
        graph.add_node(
            [100.0, 100.0],
            MaterialNodeKind::TriplanarSample { sharpness: 0.0 },
        );

        let error = try_compile_graph_to_wgsl_with_index(&graph, 0).unwrap_err();
        assert!(matches!(error, MaterialCompileError::InvalidGraph { diagnostics }
                         if diagnostics.iter().any(|diagnostic| diagnostic.code == GraphDiagnosticCode::InvalidParameterRange)));
    }

    #[test]
    fn compiler_rejects_texture_slots_outside_texture_array_capacity() {
        let mut graph = MaterialGraphAsset::empty("InvalidTextureSlot");
        graph.add_node(
            [100.0, 100.0],
            MaterialNodeKind::TextureSlotParam {
                name: "TooFar".into(),
                slot_index: 32,
            },
        );

        let error = try_compile_graph_to_wgsl_with_index(&graph, 0).unwrap_err();
        assert!(matches!(error, MaterialCompileError::InvalidGraph { diagnostics }
                         if diagnostics.iter().any(|diagnostic| diagnostic.code == GraphDiagnosticCode::InvalidParameterRange)));
    }

    #[test]
    fn compiler_rejects_layer_mask_channels_outside_vertex_color() {
        let mut graph = MaterialGraphAsset::empty("InvalidLayerMaskChannel");
        graph.add_node(
            [100.0, 100.0],
            MaterialNodeKind::LayerMask { layer_index: 4 },
        );

        let error = try_compile_graph_to_wgsl_with_index(&graph, 0).unwrap_err();
        assert!(matches!(error, MaterialCompileError::InvalidGraph { diagnostics }
                         if diagnostics.iter().any(|diagnostic| diagnostic.code == GraphDiagnosticCode::InvalidParameterRange)));
    }

    #[test]
    fn graph_compilation_rejects_invalid_graphs_with_diagnostics() {
        let graph = MaterialGraphAsset {
            name: "MissingOutput".into(),
            nodes: Vec::new(),
            links: Vec::new(),
            next_id: 1,
        };

        let error = try_compile_graph_to_wgsl_with_index(&graph, 0).unwrap_err();

        match error {
            MaterialCompileError::InvalidGraph { diagnostics } => {
                assert!(diagnostics.iter().any(|diagnostic| {
                    diagnostic.code == GraphDiagnosticCode::MissingOutput
                }));
            }
            other => panic!("Expected InvalidGraph, got {other:?}"),
        }
    }

    #[test]
    fn graph_compilation_uses_the_assigned_function_index() {
        let graph = MaterialGraphAsset::preset_default_pbr();
        let compiled = try_compile_graph_to_wgsl_with_index(&graph, 23).unwrap();

        assert!(compiled.wgsl_function.contains("fn evaluate_graph_23("));
        assert!(compiled.wgsl_source.contains("var graph_result = evaluate_graph_23(input)"));
    }

    fn validate_generated_function_with_naga(function: &str) -> Result<(), String> {
        let source = format!(
            r#"
            struct VertexOutput {{
            world_position: vec4<f32>,
            world_normal: vec3<f32>,
            uv: vec2<f32>,
            color: vec4<f32>,
            }}

            struct GraphMaterialOutput {{
            base_color: vec3<f32>,
            roughness: f32,
            metallic: f32,
            emissive: vec3<f32>,
            }}

            struct InstanceParams {{
            scalars: array<vec4<f32>, 8>,
            vectors: array<vec4<f32>, 16>,
            }}

            var<private> u_params: InstanceParams;

            fn read_vertex_uv(input: VertexOutput) -> vec2<f32> {{ return input.uv; }}
            fn read_vertex_color(input: VertexOutput) -> vec3<f32> {{ return input.color.xyz; }}
            fn read_vertex_mask_x(input: VertexOutput) -> f32 {{ return input.color.x; }}
            fn read_vertex_mask_y(input: VertexOutput) -> f32 {{ return input.color.y; }}
            fn read_vertex_mask_z(input: VertexOutput) -> f32 {{ return input.color.z; }}
            fn read_vertex_mask_w(input: VertexOutput) -> f32 {{ return input.color.w; }}

            fn sample_layer_2d(uv: vec2<f32>, idx: i32) -> vec3<f32> {{
            return vec3<f32>(uv, f32(idx));
            }}

            fn sample_layer_triplanar(
            wp: vec3<f32>,
            wn: vec3<f32>,
            idx: i32,
            scale: f32,
            sharp: f32
            ) -> vec3<f32> {{
            return wp + wn + vec3<f32>(f32(idx) + scale + sharp);
            }}

            {function}
            "#
        );

        let module = naga::front::wgsl::parse_str(&source)
            .map_err(|error| error.emit_to_string(&source))?;

        let mut validator = naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        );

        validator.validate(&module).map_err(|error| error.to_string())?;

        Ok(())
    }

    #[test]
    fn generated_builtin_graph_functions_pass_naga_validation() {
        let graphs = [
            MaterialGraphAsset::preset_default_pbr(),
            MaterialGraphAsset::preset_openworld_triplanar(),
        ];

        for (index, graph) in graphs.iter().enumerate() {
            let compiled =
                try_compile_graph_to_wgsl_with_index(graph, index as u32)
                .unwrap_or_else(|error| {
                    panic!("Graph '{}' failed to compile: {error:?}", graph.name)
                });

            validate_generated_function_with_naga(&compiled.wgsl_function)
                .unwrap_or_else(|error| {
                    panic!(
                        "Generated WGSL for '{}' is invalid: {error}",
                        graph.name
                    )
                });
        }
    }


    fn preprocess_test_shader_definitions(source: &str, enabled: &[&str]) -> String {
        let mut output = String::new();
        let mut conditions: Vec<(bool, bool)> = Vec::new();
        let mut active = true;

        for line in source.lines() {
            let directive = line.trim();

            if let Some(name) = directive.strip_prefix("#ifdef ") {
                let condition = enabled.iter().any(|value| *value == name.trim());
                conditions.push((active, condition));
                active = active && condition;
            } else if directive == "#else" {
                if let Some((parent_active, condition)) = conditions.last().copied() {
                    active = parent_active && !condition;
                }
            } else if directive == "#endif" {
                if let Some((parent_active, _)) = conditions.pop() {
                    active = parent_active;
                }
            } else if active {
                output.push_str(line);
                output.push('\n');
            }
        }

        output
    }

    fn validate_assembled_shader_with_naga(
        shader: &str,
        enabled_definitions: &[&str],
    ) -> Result<(), String> {
        // Bevy resolves #import and #{MATERIAL_BIND_GROUP} before Naga sees WGSL.
        // The test supplies small compatible stand-ins for the imported PBR API.
        let header_start = shader
            .find("struct InstanceParams")
            .ok_or_else(|| "Generated shader is missing InstanceParams".to_string())?;
        let shader_body = shader[header_start..].replace("#{MATERIAL_BIND_GROUP}", "2");
        let shader_body =
            preprocess_test_shader_definitions(&shader_body, enabled_definitions);

        let prelude = r#"
            struct VertexOutput {
            @builtin(position) position: vec4<f32>,
            @location(0) world_position: vec4<f32>,
            @location(1) world_normal: vec3<f32>,
            @location(2) uv: vec2<f32>,
            @location(3) color: vec4<f32>,
            }

            struct FragmentOutput {
            @location(0) color: vec4<f32>,
            }

            struct TestStandardMaterial {
            base_color: vec4<f32>,
            perceptual_roughness: f32,
            metallic: f32,
            emissive: vec4<f32>,
            }

            struct TestPbrInput {
            material: TestStandardMaterial,
            }

            fn pbr_input_from_standard_material(
            input: VertexOutput,
            is_front: bool,
            ) -> TestPbrInput {
            var result: TestPbrInput;
            result.material.base_color = vec4<f32>(1.0);
            result.material.perceptual_roughness = 1.0;
            result.material.metallic = 0.0;
            result.material.emissive = vec4<f32>(0.0);
            return result;
            }

            fn apply_pbr_lighting(input: TestPbrInput) -> vec4<f32> {
            return input.material.base_color;
            }

            fn main_pass_post_lighting_processing(
            input: TestPbrInput,
            lit_color: vec4<f32>,
            ) -> vec4<f32> {
            return lit_color;
            }
            "#;

        let source = format!("{prelude}\n{shader_body}");
        let module = naga::front::wgsl::parse_str(&source)
            .map_err(|error| error.emit_to_string(&source))?;

        let mut validator = naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        );
        validator
            .validate(&module)
            .map_err(|error| error.to_string())?;

        Ok(())
    }

    #[test]
    fn assembled_multi_graph_shader_passes_naga_validation() {
        let graphs = [
            MaterialGraphAsset::preset_default_pbr(),
            MaterialGraphAsset::preset_openworld_triplanar(),
        ];

        let compiled: Vec<(u32, String)> = graphs
            .iter()
            .enumerate()
            .map(|(index, graph)| {
                let result = try_compile_graph_to_wgsl_with_index(graph, index as u32)
                    .unwrap_or_else(|error| {
                        panic!("Graph '{}' failed to compile: {error:?}", graph.name)
                    });
                (index as u32, result.wgsl_function)
            })
            .collect();

        let shader = assemble_material_shader(&compiled);

        validate_assembled_shader_with_naga(&shader, &["VERTEX_UVS_A", "VERTEX_COLORS"])
            .unwrap_or_else(|error| panic!("Assembled multi-graph WGSL is invalid: {error}"));
    }

    #[test]
    fn assembled_shader_fallback_passes_naga_validation() {
        let shader = assemble_material_shader(&[]);

        validate_assembled_shader_with_naga(&shader, &["VERTEX_UVS_A", "VERTEX_COLORS"])
            .unwrap_or_else(|error| panic!("Fallback WGSL is invalid: {error}"));
        assert!(shader.contains("evaluate_graph_fallback"));
        assert!(shader.contains("fn fragment("));
    }

    #[test]
    fn assembled_shader_supports_meshes_without_optional_vertex_attributes() {
        let graph = MaterialGraphAsset::preset_openworld_triplanar();
        let compiled = try_compile_graph_to_wgsl_with_index(&graph, 0).unwrap();
        let shader = assemble_material_shader(&[(0, compiled.wgsl_function)]);

        validate_assembled_shader_with_naga(&shader, &[]).unwrap_or_else(|error| {
            panic!("WGSL without optional vertex attributes is invalid: {error}")
        });
    }

    #[test]
    fn dispatch_uses_default_graph_for_unknown_indices() {
        let first = r#"
            fn evaluate_graph_3(input: VertexOutput) -> GraphMaterialOutput {
            var result: GraphMaterialOutput;
            result.base_color = vec3<f32>(1.0);
            result.roughness = 0.5;
            result.metallic = 0.0;
            result.emissive = vec3<f32>(0.0);
            return result;
            }
            "#
            .to_string();
        let second = r#"
            fn evaluate_graph_8(input: VertexOutput) -> GraphMaterialOutput {
            var result: GraphMaterialOutput;
            result.base_color = vec3<f32>(0.0);
            result.roughness = 0.8;
            result.metallic = 0.0;
            result.emissive = vec3<f32>(0.0);
            return result;
            }
            "#
            .to_string();

        let shader = assemble_material_shader(&[(3, first), (8, second)]);

        assert!(shader.contains("var graph_result = evaluate_graph_3(input)"));
        assert!(shader.contains("default: {}"));
        assert!(shader.contains("case 8u: { graph_result = evaluate_graph_8(input); }"));
    }


    fn validate_assembled_shader_with_naga_oil(
        shader: &str,
        enabled_definitions: &[&str],
    ) -> Result<(), String> {
        // Test doubles reproduce the public PBR symbols imported by the material shader.
        // NagaOil itself resolves the real import syntax and WGSL preprocessor directives.
        const FORWARD_IO: &str = r#"
            #define_import_path bevy_pbr::forward_io

            struct VertexOutput {
                @builtin(position) position: vec4<f32>,
                @location(0) world_position: vec4<f32>,
                @location(1) world_normal: vec3<f32>,
                @location(2) uv: vec2<f32>,
                @location(3) color: vec4<f32>,
            }

            struct FragmentOutput {
                @location(0) color: vec4<f32>,
            }
        "#;

        const PBR_FRAGMENT: &str = r#"
            #define_import_path bevy_pbr::pbr_fragment
            #import bevy_pbr::forward_io

            struct TestStandardMaterial {
                base_color: vec4<f32>,
                perceptual_roughness: f32,
                metallic: f32,
                emissive: vec4<f32>,
            }

            struct PbrInput {
                material: TestStandardMaterial,
            }

            fn pbr_input_from_standard_material(
                input: bevy_pbr::forward_io::VertexOutput,
                is_front: bool,
            ) -> PbrInput {
                var result: PbrInput;
                result.material.base_color = vec4<f32>(1.0);
                result.material.perceptual_roughness = 1.0;
                result.material.metallic = 0.0;
                result.material.emissive = vec4<f32>(0.0);
                return result;
            }
        "#;

        const PBR_FUNCTIONS: &str = r#"
            #define_import_path bevy_pbr::pbr_functions
            #import bevy_pbr::pbr_fragment

            fn apply_pbr_lighting(input: bevy_pbr::pbr_fragment::PbrInput) -> vec4<f32> {
                return input.material.base_color;
            }

            fn main_pass_post_lighting_processing(
                input: bevy_pbr::pbr_fragment::PbrInput,
                lit_color: vec4<f32>,
            ) -> vec4<f32> {
                return lit_color;
            }
        "#;

        let mut composer = Composer::default();

        for (file_path, source) in [
            ("test/bevy_forward_io.wgsl", FORWARD_IO),
            ("test/bevy_pbr_fragment.wgsl", PBR_FRAGMENT),
            ("test/bevy_pbr_functions.wgsl", PBR_FUNCTIONS),
        ] {
            composer
                .add_composable_module(ComposableModuleDescriptor {
                    source,
                    file_path,
                    language: ShaderLanguage::Wgsl,
                    ..Default::default()
                })
                .map_err(|error| error.to_string())?;
        }

        let mut shader_defs = HashMap::from([(
            "MATERIAL_BIND_GROUP".to_string(),
            ShaderDefValue::UInt(2),
        )]);

        for definition in enabled_definitions {
            shader_defs.insert((*definition).to_string(), ShaderDefValue::Bool(true));
        }

        let module = composer
            .make_naga_module(NagaModuleDescriptor {
                source: shader,
                file_path: "monu/material_graph_test.wgsl",
                shader_defs,
                ..Default::default()
            })
            .map_err(|error| error.to_string())?;

        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        )
        .validate(&module)
        .map_err(|error| error.to_string())?;

        Ok(())
    }

    #[test]
    fn naga_oil_composes_multi_graph_shader_with_bevy_pbr_imports() {
        let graphs = [
            MaterialGraphAsset::preset_default_pbr(),
            MaterialGraphAsset::preset_openworld_triplanar(),
        ];

        let compiled: Vec<(u32, String)> = graphs
            .iter()
            .enumerate()
            .map(|(index, graph)| {
                let result = try_compile_graph_to_wgsl_with_index(graph, index as u32)
                    .unwrap_or_else(|error| {
                        panic!("Graph '{}' failed to compile: {error:?}", graph.name)
                    });
                (index as u32, result.wgsl_function)
            })
            .collect();

        let shader = assemble_material_shader(&compiled);

        validate_assembled_shader_with_naga_oil(
            &shader,
            &["VERTEX_UVS_A", "VERTEX_COLORS"],
        )
        .unwrap_or_else(|error| {
            panic!("NagaOil failed to compose the multi-graph material shader: {error}")
        });
    }

    #[test]
    fn naga_oil_composes_fallback_and_optional_attribute_variants() {
        let fallback_shader = assemble_material_shader(&[]);
        validate_assembled_shader_with_naga_oil(
            &fallback_shader,
            &["VERTEX_UVS_A", "VERTEX_COLORS"],
        )
        .unwrap_or_else(|error| panic!("NagaOil failed to compose fallback shader: {error}"));

        let graph = MaterialGraphAsset::preset_openworld_triplanar();
        let compiled = try_compile_graph_to_wgsl_with_index(&graph, 0).unwrap();
        let no_optional_attributes =
            assemble_material_shader(&[(0, compiled.wgsl_function)]);

        validate_assembled_shader_with_naga_oil(&no_optional_attributes, &[])
            .unwrap_or_else(|error| {
                panic!("NagaOil failed to compose shader without optional attributes: {error}")
            });
    }

}
