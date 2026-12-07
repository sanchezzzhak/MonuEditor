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

// Test-only PBR API matching the fields accessed by compiler.rs.
// This is deliberately a small stand-in: it validates generated WGSL syntax
// and field/type usage without pulling Bevy's complete rendering shader graph.
const TEST_PBR_TYPES: &str = r#"
    struct TestStandardMaterial {
        base_color: vec4<f32>,
        emissive: vec4<f32>,
        reflectance: vec3<f32>,
        perceptual_roughness: f32,
        metallic: f32,
    }

    struct TestPbrInput {
        material: TestStandardMaterial,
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

    fn pbr_input_new() -> TestPbrInput {
        var result: TestPbrInput;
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

const TEST_PBR_FUNCTIONS: &str = r#"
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

const TEST_FORWARD_IO: &str = r#"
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

fn validate_assembled_shader_with_naga(
    shader: &str,
    enabled_definitions: &[&str],
) -> Result<(), String> {
    // Bevy resolves #import and #{MATERIAL_BIND_GROUP} before Naga sees WGSL.
    // The test supplies stand-ins for the imported PBR API.
    let header_start = shader
        .find("struct InstanceParams")
        .ok_or_else(|| "Generated shader is missing InstanceParams".to_string())?;
    let shader_body = shader[header_start..].replace("#{MATERIAL_BIND_GROUP}", "2");
    let shader_body =
        preprocess_test_shader_definitions(&shader_body, enabled_definitions);

    let prelude = format!(
        r#"
        {TEST_FORWARD_IO}
        {TEST_PBR_TYPES}
        {TEST_VIEW_BINDINGS}
        {TEST_PBR_FUNCTIONS}
        "#
    );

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
    assert!(shader.contains("if (u_params.graph_index == 8u) { graph_result = evaluate_graph_8(input); }"));
    assert!(!shader.contains("switch u_params.graph_index"));
}

fn validate_assembled_shader_with_naga_oil(
    shader: &str,
    enabled_definitions: &[&str],
) -> Result<(), String> {
    // Test doubles mirror the module paths imported by material_shader_header().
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

    const PBR_TYPES: &str = r#"
        #define_import_path bevy_pbr::pbr_types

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

    const MESH_VIEW_BINDINGS: &str = r#"
        #define_import_path bevy_pbr::mesh_view_bindings

        struct TestView {
            world_position: vec4<f32>,
            clip_from_view: mat4x4<f32>,
        }
        var<private> view: TestView;
    "#;

    const PBR_FUNCTIONS: &str = r#"
        #define_import_path bevy_pbr::pbr_functions
        #import bevy_pbr::pbr_types

        fn apply_pbr_lighting(input: bevy_pbr::pbr_types::PbrInput) -> vec4<f32> {
            return input.material.base_color;
        }

        fn main_pass_post_lighting_processing(
            input: bevy_pbr::pbr_types::PbrInput,
            lit_color: vec4<f32>,
        ) -> vec4<f32> {
            return lit_color;
        }
    "#;

    let mut composer = Composer::default();

    for (file_path, source) in [
        ("test/bevy_forward_io.wgsl", FORWARD_IO),
        ("test/bevy_pbr_types.wgsl", PBR_TYPES),
        ("test/bevy_mesh_view_bindings.wgsl", MESH_VIEW_BINDINGS),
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
    let no_optional_attributes = assemble_material_shader(&[(0, compiled.wgsl_function)]);

    validate_assembled_shader_with_naga_oil(&no_optional_attributes, &[])
        .unwrap_or_else(|error| {
            panic!("NagaOil failed to compose shader without optional attributes: {error}")
        });
}
