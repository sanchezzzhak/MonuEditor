//! Stage 4: run Monu's actual MaterialCompiler output through Bevy's real PBR pipeline.
//!
//! Run from the workspace root:
//!   cargo run -p monu_engine --example material_pbr_import_stage4
//!
//! This isolates shader generation from Monu's runtime/cache. It compiles the
//! built-in Default PBR graph, assembles the exact shared WGSL source, then
//! supplies that source to a minimal ExtendedMaterial.

use bevy::{
    asset::RenderAssetUsages,
    pbr::{ExtendedMaterial, MaterialExtension, MaterialPlugin, StandardMaterial},
    prelude::*,
    render::render_resource::{
        AsBindGroup, Extent3d, TextureDimension, TextureFormat,
        TextureUsages, TextureViewDescriptor, TextureViewDimension,
    },
    shader::{Shader, ShaderRef},
};

use monu::engine::materials::{
    compiler::{assemble_material_shader, try_compile_graph_to_wgsl_with_index},
    graph::MaterialGraphAsset,
    runtime::InstanceUniforms,
};

const DIAGNOSTIC_SHADER_HANDLE: Handle<Shader> =
    bevy::asset::uuid_handle!("6f4d6f6e-755f-7034-0000-000000000004");

const GRAPH_INDEX: u32 = 0;

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
struct DiagnosticExtension {
    #[uniform(100)]
    uniforms: InstanceUniforms,

    #[texture(101, dimension = "2d_array")]
    #[sampler(102)]
    texture_array: Handle<Image>,
}

impl MaterialExtension for DiagnosticExtension {
    fn fragment_shader() -> ShaderRef {
        DIAGNOSTIC_SHADER_HANDLE.clone().into()
    }
}

fn main() {
    let graph = MaterialGraphAsset::preset_default_pbr();

    let compiled = try_compile_graph_to_wgsl_with_index(&graph, GRAPH_INDEX)
        .expect("Monu MaterialCompiler failed to compile the Default PBR graph");

    let full_wgsl = assemble_material_shader(&[(
        GRAPH_INDEX,
        compiled.wgsl_function.clone(),
    )]);

    info!(
        "[Monu Stage 4] Compiled graph '{}' into {} bytes of WGSL",
        graph.name,
        full_wgsl.len()
    );
    info!(
        "[Monu Stage 4] WGSL contains graph function: {}",
        full_wgsl.contains("fn evaluate_graph_0")
    );

    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Monu — Material Compiler PBR Stage 4".into(),
                resolution: (1100, 720).into(),
                ..default()
            }),
            ..default()
        }))
        .add_plugins(MaterialPlugin::<
            ExtendedMaterial<StandardMaterial, DiagnosticExtension>,
        >::default())
        .add_systems(Startup, setup_scene)
        .run();
}

fn setup_scene(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut shaders: ResMut<Assets<Shader>>,
    mut materials: ResMut<
        Assets<ExtendedMaterial<StandardMaterial, DiagnosticExtension>>,
    >,
) {
    // Rebuild the same source inside Startup so the shader asset is inserted
    // after Bevy's Shader/Asset plugins have initialized.
    let graph = MaterialGraphAsset::preset_default_pbr();
    let compiled = try_compile_graph_to_wgsl_with_index(&graph, GRAPH_INDEX)
        .expect("Monu MaterialCompiler failed to compile the Default PBR graph");
    let full_wgsl = assemble_material_shader(&[(
        GRAPH_INDEX,
        compiled.wgsl_function,
    )]);

    shaders
        .insert(
            DIAGNOSTIC_SHADER_HANDLE.id(),
            Shader::from_wgsl(
                full_wgsl,
                "monu/material_pbr_import_stage4.wgsl",
            ),
        )
        .expect("Failed to insert Stage 4 diagnostic shader");

    let texture_array = create_placeholder_texture_array(&mut images);

    let material = materials.add(ExtendedMaterial {
        base: StandardMaterial {
            base_color: Color::WHITE,
            perceptual_roughness: 0.75,
            reflectance: 0.12,
            ..default()
        },
        extension: DiagnosticExtension {
            uniforms: InstanceUniforms {
                graph_index: GRAPH_INDEX,
                layer_count: 1,
                ..default()
            },
            texture_array,
        },
    });

    commands.spawn((
        Camera3d::default(),
        Transform::from_xyz(4.5, 3.5, 7.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));

    commands.spawn((
        DirectionalLight {
            illuminance: 12_000.0,
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_rotation(Quat::from_euler(
            EulerRot::XYZ,
            -0.7,
            -0.8,
            0.0,
        )),
    ));

    commands.spawn((
        Mesh3d(meshes.add(Cuboid::new(2.0, 2.0, 2.0))),
        MeshMaterial3d(material),
        Transform::default(),
    ));
}

fn create_placeholder_texture_array(images: &mut Assets<Image>) -> Handle<Image> {
    let mut image = Image::new(
        Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 2,
        },
        TextureDimension::D2,
        vec![
            190, 120, 55, 255,
            190, 120, 55, 255,
        ],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );

    image.texture_descriptor.usage |= TextureUsages::TEXTURE_BINDING;
    image.texture_view_descriptor = Some(TextureViewDescriptor {
        dimension: Some(TextureViewDimension::D2Array),
        ..default()
    });

    images.add(image)
}
