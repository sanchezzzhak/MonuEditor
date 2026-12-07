//! Минимальный smoke-тест чистого `Material` с `texture_2d_array<f32>`.
//! Не использует `ExtendedMaterial`, `runtime.rs` и `compiler.rs`.
//!
//! Запуск:
//!   cargo run -p monu_engine --example material_array_smoke_test

use bevy::{
    asset::RenderAssetUsages,
    pbr::Material,
    prelude::*,
    render::render_resource::{
        AsBindGroup, Extent3d, ShaderType, TextureDimension, TextureFormat,
        TextureUsages, TextureViewDescriptor, TextureViewDimension,
    },
    shader::{Shader, ShaderRef},
};

const TEST_SHADER_HANDLE: Handle<Shader> =
    bevy::asset::uuid_handle!("9c1e4a72-3b18-4d90-a5f1-82e7b4c01933");

#[derive(Clone, Copy, Debug, ShaderType, Reflect)]
struct SmokeUniforms {
    layer_index: u32,
    _pad0: u32,
    _pad1: u32,
    _pad2: u32,
}

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
struct SmokeArrayMaterial {
    #[uniform(0)]
    uniforms: SmokeUniforms,
    #[texture(1, dimension = "2d_array")]
    #[sampler(2)]
    texture_array: Handle<Image>,
}

impl Material for SmokeArrayMaterial {
    fn fragment_shader() -> ShaderRef {
        TEST_SHADER_HANDLE.clone().into()
    }
}

const SMOKE_WGSL: &str = r#"
    #import bevy_pbr::forward_io::VertexOutput

    struct SmokeUniforms {
    layer_index: u32,
    _pad0: u32,
    _pad1: u32,
    _pad2: u32,
    }

    @group(#{MATERIAL_BIND_GROUP}) @binding(0) var<uniform> u_params: SmokeUniforms;
    @group(#{MATERIAL_BIND_GROUP}) @binding(1) var layer_tex_array: texture_2d_array<f32>;
    @group(#{MATERIAL_BIND_GROUP}) @binding(2) var layer_tex_sampler: sampler;

    @fragment
    fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let uv = in.uv;
    let color = textureSample(layer_tex_array, layer_tex_sampler, uv, i32(u_params.layer_index)).rgb;
    return vec4<f32>(color, 1.0);
    }
    "#;

fn main() {
    let mut app = App::new();

    app.add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window {
            title: "Monu — Smoke Test: Pure Material + texture_2d_array".into(),
            resolution: (960, 600).into(),
            ..default()
        }),
        ..default()
    }))
        .add_plugins(MaterialPlugin::<SmokeArrayMaterial>::default());

    {
        let mut shaders = app.world_mut().resource_mut::<Assets<Shader>>();
        shaders
            .insert(
                TEST_SHADER_HANDLE.id(),
                Shader::from_wgsl(SMOKE_WGSL, "monu_internal/smoke_array.wgsl"),
            )
            .expect("Failed to insert smoke test shader");
    }

    app.add_systems(Startup, setup).run();
}

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<SmokeArrayMaterial>>,
) {
    // Создаём texture_2d_array 2x2 пикселя, 4 слоя (Красный, Зелёный, Синий, Жёлтый)
    // Создаём texture_2d_array 2x2 пикселя, 4 слоя (Красный, Зелёный, Синий, Жёлтый)
    let layers = [
        0xFF2020FF_u32.to_be_bytes(), // Слой 0: Красный
        0x20FF20FF_u32.to_be_bytes(), // Слой 1: Зелёный
        0x2040FFFF_u32.to_be_bytes(), // Слой 2: Синий
        0xFFFF20FF_u32.to_be_bytes(), // Слой 3: Жёлтый
    ];



    let mut data = Vec::with_capacity(2 * 2 * 4 * layers.len());
    for rgba in &layers {
        for _ in 0..4 {
            data.extend_from_slice(rgba);
        }
    }

    let mut img = Image::new(
        Extent3d {
            width: 2,
            height: 2,
            depth_or_array_layers: layers.len() as u32,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );
    img.texture_descriptor.usage |= TextureUsages::TEXTURE_BINDING;
    img.texture_view_descriptor = Some(TextureViewDescriptor {
        dimension: Some(TextureViewDimension::D2Array),
        ..default()
    });

    let tex_array = images.add(img);

    let mat_left = materials.add(SmokeArrayMaterial {
        uniforms: SmokeUniforms {
            layer_index: 0, // Красный
            _pad0: 0,
            _pad1: 0,
            _pad2: 0,
        },
        texture_array: tex_array.clone(),
    });

    let mat_right = materials.add(SmokeArrayMaterial {
        uniforms: SmokeUniforms {
            layer_index: 2, // Синий
            _pad0: 0,
            _pad1: 0,
            _pad2: 0,
        },
        texture_array: tex_array,
    });

    let mesh = meshes.add(Cuboid::new(1.8, 1.8, 1.8));

    commands.spawn((
        Mesh3d(mesh.clone()),
        MeshMaterial3d(mat_left),
        Transform::from_xyz(-1.5, 0.0, 0.0),
    ));

    commands.spawn((
        Mesh3d(mesh),
        MeshMaterial3d(mat_right),
        Transform::from_xyz(1.5, 0.0, 0.0),
    ));

    commands.spawn((
        Camera3d::default(),
        Transform::from_xyz(0.0, 2.5, 6.5).looking_at(Vec3::ZERO, Vec3::Y),
    ));

    info!("[Monu Smoke Test] Scene spawned. Check for red & blue cubes and absence of Naga panic.");
}
