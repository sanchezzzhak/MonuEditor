use super::graph::*;
use std::collections::{HashMap, HashSet};
use std::fmt::Write;

#[derive(Debug, Clone)]
pub struct CompiledGraph {
    /// Самостоятельный WESL конкретного Master Material.
    pub wesl_source: String,

    /// Статистика оптимизации IR.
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
            MaterialNodeKind::WorldGrid {
                cell_size,
                line_width,
                base_color,
                line_color,
            } => {
                if !cell_size.is_finite()
                    || *cell_size <= 0.0
                    || !line_width.is_finite()
                    || !(0.0..=0.25).contains(line_width)
                    || base_color.iter().any(|v| !v.is_finite())
                    || line_color.iter().any(|v| !v.is_finite())
                {
                    push(
                        GraphDiagnosticCode::InvalidNumericValue,
                        "WorldGrid contains invalid parameters".into(),
                    );
                }
            }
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
            MaterialNodeKind::WorldGrid {
                cell_size,
                line_width,
                base_color,
                line_color,
            } => {
                let color = |c: &[f32; 3]| {
                    format!("vec3<f32>({:.5}, {:.5}, {:.5})", c[0], c[1], c[2])
                };

                (
                    format!(
                        "monu_world_grid(in.world_position.xyz, normalize(in.world_normal), {:.5}, {:.5}, {}, {})",
                        cell_size,
                        line_width,
                        color(base_color),
                        color(line_color),
                    ),
                    WgslType::Vec3,
                )
            }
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
    r#"
    import bevy_pbr::render::pbr_types::pbr_input_new;
    import bevy_pbr::render::mesh_view_bindings::view;
    import bevy_pbr::render::mesh_functions::get_world_from_local;
    import bevy_pbr::render::mesh_functions::mesh_position_local_to_clip;
    import bevy_pbr::render::mesh_functions::mesh_normal_local_to_world;
    import bevy_pbr::render::forward_io::Vertex;
    import bevy_pbr::render::forward_io::VertexOutput;
    import bevy_pbr::render::forward_io::FragmentOutput;
    import bevy_pbr::render::pbr_functions::{
        apply_pbr_lighting,
        main_pass_post_lighting_processing,
    };

    struct InstanceParams {
        scalars: array<vec4<f32>, 8>,
        vectors: array<vec4<f32>, 16>,
        graph_index: u32,
        layer_count: u32,
        use_gpu_heightmap: u32,
        _pad1: u32,
    }

    struct GraphMaterialOutput {
        base_color: vec3<f32>,
        roughness: f32,
        metallic: f32,
        emissive: vec3<f32>,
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
        let safe_draw_width = max(draw_width, vec3<f32>(0.00001));
        let line_aa = uv_deriv * 1.5;

        let grid_uv = vec3<f32>(1.0) - abs(fract(p) * 2.0 - vec3<f32>(1.0));
        var lines = smoothstep(draw_width + line_aa, draw_width - line_aa, grid_uv);

        lines *= clamp(
            target_width / safe_draw_width,
            vec3<f32>(0.0),
            vec3<f32>(1.0)
        );

        lines = mix(
            lines,
            target_width,
            clamp(uv_deriv * 2.0 - 1.0, vec3<f32>(0.0), vec3<f32>(1.0))
        );

        // Подавляем ось, параллельную нормали.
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

    @group(constants::MATERIAL_BIND_GROUP) @binding(100)
    var<uniform> u_params: InstanceParams;

    @group(constants::MATERIAL_BIND_GROUP) @binding(101)
    var layer_tex_array: texture_2d_array<f32>;

    @group(constants::MATERIAL_BIND_GROUP) @binding(102)
    var layer_tex_sampler: sampler;

    @group(constants::MATERIAL_BIND_GROUP) @binding(103)
    var terrain_height_tex: texture_2d<f32>;

    @group(constants::MATERIAL_BIND_GROUP) @binding(104)
    var terrain_splat_tex: texture_2d<f32>;

    @group(constants::MATERIAL_BIND_GROUP) @binding(105)
    var terrain_splat_sampler: sampler;

    @vertex
    fn vertex(vertex: Vertex) -> VertexOutput {
        var out: VertexOutput;

        var local_pos = vertex.position;
        var local_normal = vec3<f32>(0.0, 1.0, 0.0);

        @if(VERTEX_NORMALS) {
            local_normal = vertex.normal;
        }

        var vert_color = vec4<f32>(1.0);

        @if(VERTEX_COLORS) {
            vert_color = vertex.color;
        }

        @if(VERTEX_UVS_A) {
            var uv = vertex.uv;

            if (u_params.use_gpu_heightmap == 1u) {
                let dims = textureDimensions(terrain_height_tex, 0);
                let max_coord = vec2<i32>(
                    max(vec2<i32>(dims) - vec2<i32>(1), vec2<i32>(0))
                );

                let texel = clamp(
                    vec2<i32>(round(uv * vec2<f32>(max_coord))),
                    vec2<i32>(0),
                    max_coord
                );

                let h_data = textureLoad(terrain_height_tex, texel, 0);

                local_pos.y += h_data.r;

                let ny = sqrt(
                    max(1.0 - h_data.g * h_data.g - h_data.b * h_data.b, 0.0)
                );

                local_normal = normalize(vec3<f32>(h_data.g, ny, h_data.b));
                vert_color = textureLoad(terrain_splat_tex, texel, 0);
            }

            out.uv = uv;
        }

        let world_from_local = get_world_from_local(vertex.instance_index);

        out.world_position = world_from_local * vec4<f32>(local_pos, 1.0);
        out.position = mesh_position_local_to_clip(
            world_from_local,
            vec4<f32>(local_pos, 1.0)
        );

        out.world_normal = mesh_normal_local_to_world(
            local_normal,
            vertex.instance_index
        );

        @if(VERTEX_COLORS) {
            out.color = vert_color;
        }

        @if(VERTEX_OUTPUT_INSTANCE_INDEX) {
            out.instance_index = vertex.instance_index;
        }

        return out;
    }

    fn clamp_layer(idx: i32) -> i32 {
        let max_i = i32(max(u_params.layer_count, 1u)) - 1;
        return clamp(idx, 0, max_i);
    }

    fn sample_layer_2d(uv: vec2<f32>, idx: i32) -> vec3<f32> {
        return textureSample(
            layer_tex_array,
            layer_tex_sampler,
            uv,
            clamp_layer(idx)
        ).rgb;
    }

    fn sample_layer_triplanar(
        wp: vec3<f32>,
        wn: vec3<f32>,
        idx: i32,
        scale: f32,
        sharp: f32
    ) -> vec3<f32> {
        let l = clamp_layer(idx);

        var b = pow(abs(wn), vec3<f32>(max(sharp, 1.0)));
        b = b / max(b.x + b.y + b.z, 0.0001);

        let cx = textureSample(
            layer_tex_array,
            layer_tex_sampler,
            wp.zy * scale,
            l
        ).rgb;

        let cy = textureSample(
            layer_tex_array,
            layer_tex_sampler,
            wp.xz * scale,
            l
        ).rgb;

        let cz = textureSample(
            layer_tex_array,
            layer_tex_sampler,
            wp.xy * scale,
            l
        ).rgb;

        return cx * b.x + cy * b.y + cz * b.z;
    }

    fn read_vertex_uv(input: VertexOutput) -> vec2<f32> {
        @if(VERTEX_UVS_A) {
            return input.uv;
        } @else {
            return vec2<f32>(0.0);
        }
    }

    fn read_vertex_color(input: VertexOutput) -> vec3<f32> {
        @if(VERTEX_COLORS) {
            return input.color.xyz;
        } @else {
            return vec3<f32>(1.0);
        }
    }

    fn read_vertex_mask_x(input: VertexOutput) -> f32 {
        @if(VERTEX_COLORS) {
            return input.color.x;
        } @else {
            return 1.0;
        }
    }

    fn read_vertex_mask_y(input: VertexOutput) -> f32 {
        @if(VERTEX_COLORS) {
            return input.color.y;
        } @else {
            return 0.0;
        }
    }

    fn read_vertex_mask_z(input: VertexOutput) -> f32 {
        @if(VERTEX_COLORS) {
            return input.color.z;
        } @else {
            return 0.0;
        }
    }

    fn read_vertex_mask_w(input: VertexOutput) -> f32 {
        @if(VERTEX_COLORS) {
            return input.color.w;
        } @else {
            return 0.0;
        }
    }
    "#
}

fn material_shader_fragment(
    default_function: &str,
    dispatch_cases: &[(u32, String)],
) -> String {
    let mut dispatch = String::new();

    if !dispatch_cases.is_empty() {
        for (i, (index, function)) in dispatch_cases.iter().enumerate() {
            let keyword = if i == 0 { "if" } else { "else if" };
            let _ = writeln!(
                dispatch,
                "    {keyword} (u_params.graph_index == {index}u) {{ graph_result = {function}(input); }}"
            );
        }
    }

    format!(
        r#"@fragment
        fn fragment(
            input: VertexOutput,
            @builtin(front_facing) is_front: bool
        ) -> FragmentOutput {{
            if (u_params.use_gpu_heightmap == 1u) {{
                @if(VERTEX_UVS_A) {{
                    let dims = textureDimensions(terrain_height_tex, 0);
                    let max_coord = vec2<i32>(
                        max(vec2<i32>(dims) - vec2<i32>(1), vec2<i32>(0))
                    );
                    let texel = clamp(
                        vec2<i32>(round(input.uv * vec2<f32>(max_coord))),
                        vec2<i32>(0),
                        max_coord
                    );

                    if (textureLoad(terrain_height_tex, texel, 0).a > 0.5) {{
                        discard;
                    }}
                }}
            }}

            var graph_result = {default_function}(input);

            {dispatch}

            var pbr_input = pbr_input_new();
            pbr_input.material.base_color = vec4<f32>(
                clamp(graph_result.base_color, vec3<f32>(0.0), vec3<f32>(1.0)),
                1.0
            );
            pbr_input.material.perceptual_roughness =
                clamp(graph_result.roughness, 0.05, 1.0);
            pbr_input.material.metallic =
                clamp(graph_result.metallic, 0.0, 1.0);
            pbr_input.material.emissive = vec4<f32>(graph_result.emissive, 0.0);
            pbr_input.material.reflectance = vec3<f32>(0.12);

            let n = normalize(input.world_normal);
            pbr_input.frag_coord = input.position;
            pbr_input.world_position = input.world_position;
            pbr_input.world_normal = select(-n, n, is_front);
            pbr_input.N = pbr_input.world_normal;
            pbr_input.V = normalize(
                view.world_position.xyz - input.world_position.xyz
            );
            pbr_input.is_orthographic = view.clip_from_view[3].w == 1.0;

            var out: FragmentOutput;
            let lit_color = apply_pbr_lighting(pbr_input);
            out.color = main_pass_post_lighting_processing(pbr_input, lit_color);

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

pub fn compile_master_material(
    graph: &MaterialGraphAsset,
) -> Result<CompiledGraph, MaterialCompileError> {
    let mut ir = MaterialGraphIR::from_graph(graph)
        .map_err(MaterialCompileError::InvalidGraph)?;

    let optimization_stats = ir.optimize();

    let wesl_source = WeslCodegen::new(&ir).generate()?;

    Ok(CompiledGraph {
        wesl_source,
        optimization_stats,
    })
}


#[cfg(test)]
#[path = "compiler_tests.rs"]
mod compiler_tests;
