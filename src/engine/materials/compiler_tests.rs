use super::*;
use naga_oil::compose::{
    ComposableModuleDescriptor, Composer, NagaModuleDescriptor, ShaderDefValue,
    ShaderLanguage,
};
use bevy::asset::{uuid::Uuid, AssetId};
use bevy::shader::{
    Shader, ShaderCache, ShaderCacheError, ShaderCacheSource, ShaderDefVal,
    ValidateShader,
};

#[test]
fn assembles_multiple_graph_functions_and_dispatch_cases() {
    let first = "fn evaluate_graph_0(input: VertexOutput) -> GraphMaterialOutput { return GraphMaterialOutput(vec3<f32>(1.0), 0.5, 0.0, vec3<f32>(0.0)); }".to_string();
    let second = "fn evaluate_graph_1(input: VertexOutput) -> GraphMaterialOutput { return GraphMaterialOutput(vec3<f32>(0.0), 0.8, 0.0, vec3<f32>(0.0)); }".to_string();

    let shader = assemble_material_shader(&[(0, first), (1, second)]);

    assert!(shader.contains("fn evaluate_graph_0"));
    assert!(shader.contains("fn evaluate_graph_1"));
    assert!(shader.contains("var graph_result = evaluate_graph_0(input)"));
    assert!(shader.contains("if (u_params.graph_index == 1u) { graph_result = evaluate_graph_1(input); }"));
    assert!(!shader.contains("switch u_params.graph_index"));
}

#[test]
fn graph_indices_are_sorted_before_default_is_selected() {
    let shader = assemble_material_shader(&[
        (7, "fn evaluate_graph_7() {}".to_string()),
        (2, "fn evaluate_graph_2() {}".to_string()),
    ]);

    let default_call = shader.find("var graph_result = evaluate_graph_2(input)").unwrap();
    let later_dispatch = shader.find("if (u_params.graph_index == 7u)").unwrap();
    assert!(default_call < later_dispatch);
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
                    "Generated WGSL for '{}' is invalid: {}",
                    graph.name,
                    error
                )
            });
    }
}




const TEST_FORWARD_IO: &str = r#"
    struct Vertex {
    @builtin(vertex_index) vertex_index: u32,
    @builtin(instance_index) instance_index: u32,
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec4<f32>,
    }

    struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) world_position: vec4<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec4<f32>,
    @location(4) instance_index: u32,
    }

    struct FragmentOutput {
    @location(0) color: vec4<f32>,
    }
    "#;

const TEST_PBR_TYPES: &str = r#"
    struct StandardMaterial {
    base_color: vec4<f32>,
    emissive: vec4<f32>,
    reflectance: vec3<f32>,
    perceptual_roughness: f32,
    metallic: f32,
    }

    struct PbrInput {
    material: StandardMaterial,
    diffuse_occlusion: vec3<f32>,
    specular_occlusion: f32,
    frag_coord: vec4<f32>,
    world_position: vec4<f32>,
    world_normal: vec3<f32>,
    N: vec3<f32>,
    V: vec3<f32>,
    lightmap_light: vec3<f32>,
    clearcoat_N: vec3<f32>,
    anisotropy_strength: f32,
    anisotropy_T: vec3<f32>,
    anisotropy_B: vec3<f32>,
    is_orthographic: bool,
    flags: u32,
    }

    fn pbr_input_new() -> PbrInput {
    var result: PbrInput;
    result.material.base_color = vec4<f32>(1.0);
    result.material.emissive = vec4<f32>(0.0);
    result.material.reflectance = vec3<f32>(0.5);
    result.material.perceptual_roughness = 0.5;
    result.material.metallic = 0.0;
    result.diffuse_occlusion = vec3<f32>(1.0);
    result.specular_occlusion = 1.0;
    result.frag_coord = vec4<f32>(0.0, 0.0, 0.0, 1.0);
    result.world_position = vec4<f32>(0.0, 0.0, 0.0, 1.0);
    result.world_normal = vec3<f32>(0.0, 0.0, 1.0);
    result.N = vec3<f32>(0.0, 0.0, 1.0);
    result.V = vec3<f32>(1.0, 0.0, 0.0);
    result.lightmap_light = vec3<f32>(0.0);
    result.clearcoat_N = vec3<f32>(0.0);
    result.anisotropy_strength = 0.0;
    result.anisotropy_T = vec3<f32>(0.0);
    result.anisotropy_B = vec3<f32>(0.0);
    result.is_orthographic = false;
    result.flags = 0u;
    return result;
    }
    "#;

const TEST_VIEW_BINDINGS: &str = r#"
    struct TestView {
    world_position: vec4<f32>,
    clip_from_view: mat4x4<f32>,
    }

    var<private> view: TestView;
    "#;

const TEST_MESH_FUNCTIONS: &str = r#"
    fn get_world_from_local(instance_index: u32) -> mat4x4<f32> {
    return mat4x4<f32>(
    vec4<f32>(1.0, 0.0, 0.0, 0.0),
    vec4<f32>(0.0, 1.0, 0.0, 0.0),
    vec4<f32>(0.0, 0.0, 1.0, 0.0),
    vec4<f32>(0.0, 0.0, 0.0, 1.0)
    );
    }

    fn mesh_position_local_to_clip(
    world_from_local: mat4x4<f32>,
    local_position: vec4<f32>
    ) -> vec4<f32> {
    return view.clip_from_view * world_from_local * local_position;
    }

    fn mesh_normal_local_to_world(
    local_normal: vec3<f32>,
    instance_index: u32
    ) -> vec3<f32> {
    return normalize(local_normal);
    }
    "#;

const TEST_PBR_FUNCTIONS: &str = r#"
    import bevy_pbr::render::pbr_types::PbrInput;

    fn apply_pbr_lighting(input: PbrInput) -> vec4<f32> {
    return input.material.base_color;
    }

    fn main_pass_post_lighting_processing(
    input: PbrInput,
    lit_color: vec4<f32>
    ) -> vec4<f32> {
    return lit_color;
    }
    "#;

fn validate_wesl_shader_module(
    _: &(),
    source: ShaderCacheSource,
    _: &ValidateShader,
) -> Result<naga::Module, ShaderCacheError> {
    let ShaderCacheSource::Wgsl(source) = source else {
        return Err(ShaderCacheError::CreateShaderModule(
            "Expected WGSL output from WESL".into(),
        ));
    };

    let module = naga::front::wgsl::parse_str(&source)
        .map_err(|error| {
            ShaderCacheError::CreateShaderModule(
                error.emit_to_string(&source),
            )
        })?;

    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
        .validate(&module)
        .map_err(|error| {
            ShaderCacheError::CreateShaderModule(error.to_string())
        })?;

    Ok(module)
}

fn validate_assembled_shader_with_bevy(
    shader: &str,
    enabled_definitions: &[&str],
) -> Result<(), String> {
    let mut cache =
        ShaderCache::<naga::Module, ()>::new((), validate_wesl_shader_module);

    let test_id = |id| AssetId::Uuid {
        uuid: Uuid::from_u128(id),
    };

    let modules = [
        (
            1,
            "embedded://bevy_pbr/render/forward_io.wesl",
            TEST_FORWARD_IO,
        ),
        (
            2,
            "embedded://bevy_pbr/render/pbr_types.wesl",
            TEST_PBR_TYPES,
        ),
        (
            3,
            "embedded://bevy_pbr/render/mesh_view_bindings.wesl",
            TEST_VIEW_BINDINGS,
        ),
        (
            4,
            "embedded://bevy_pbr/render/mesh_functions.wesl",
            TEST_MESH_FUNCTIONS,
        ),
        (
            5,
            "embedded://bevy_pbr/render/pbr_functions.wesl",
            TEST_PBR_FUNCTIONS,
        ),
    ];

    for (id, path, source) in modules {
        cache.set_shader(
            test_id(id),
            Shader::from_wesl(source, path),
        );
    }

    cache.set_shader(
        test_id(6),
        Shader::from_wesl(
            shader.to_string(),
            "embedded://monu/material_graph_test.wesl",
        ),
    );

    let mut shader_defs = vec![
        ShaderDefVal::UInt("MATERIAL_BIND_GROUP".into(), 2),
    ];

    for definition in enabled_definitions {
        shader_defs.push(ShaderDefVal::Bool(
            (*definition).to_string().into(),
            true,
        ));
    }

    cache
    .get(0, test_id(6), &shader_defs)
    .map(|_| ())
    .map_err(|error| error.to_string())
}

#[test]
fn assembled_multi_graph_shader_passes_bevy_wesl_validation() {
    let graphs = [
        MaterialGraphAsset::preset_default_pbr(),
        MaterialGraphAsset::preset_openworld_triplanar(),
    ];

    let compiled: Vec<(u32, String)> = graphs
        .iter()
        .enumerate()
        .map(|(index, graph)| {
            let result =
                try_compile_graph_to_wgsl_with_index(graph, index as u32)
                .unwrap_or_else(|error| {
                    panic!(
                        "Graph '{}' failed to compile: {error:?}",
                        graph.name
                    )
                });

            (index as u32, result.wgsl_function)
        })
        .collect();

    let shader = assemble_material_shader(&compiled);

    validate_assembled_shader_with_bevy(
        &shader,
        &[
            "VERTEX_NORMALS",
            "VERTEX_UVS_A",
            "VERTEX_COLORS",
            "VERTEX_OUTPUT_INSTANCE_INDEX",
        ],
    )
        .unwrap_or_else(|error| {
            panic!("Multi-graph WESL shader is invalid: {error}")
        });
}

#[test]
fn assembled_fallback_shader_passes_bevy_wesl_validation() {
    let shader = assemble_material_shader(&[]);

    validate_assembled_shader_with_bevy(
        &shader,
        &[
            "VERTEX_NORMALS",
            "VERTEX_UVS_A",
            "VERTEX_COLORS",
        ],
    )
        .unwrap_or_else(|error| {
            panic!("Fallback WESL shader is invalid: {error}")
        });

    assert!(shader.contains("evaluate_graph_fallback"));
    assert!(shader.contains("fn fragment("));
}

#[test]
fn assembled_shader_supports_meshes_without_optional_vertex_attributes() {
    let graph = MaterialGraphAsset::preset_openworld_triplanar();
    let compiled =
        try_compile_graph_to_wgsl_with_index(&graph, 0).unwrap();

    let shader =
        assemble_material_shader(&[(0, compiled.wgsl_function)]);

    validate_assembled_shader_with_bevy(&shader, &[])
        .unwrap_or_else(|error| {
            panic!(
                "WESL shader without optional vertex attributes is invalid: {error}"
            )
        });
}
