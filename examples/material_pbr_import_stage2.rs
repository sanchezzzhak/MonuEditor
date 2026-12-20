use bevy::asset::uuid_handle;
use bevy::pbr::{ExtendedMaterial, MaterialExtension};
use bevy::prelude::*;
use bevy::render::render_resource::AsBindGroup;
use bevy::shader::{Shader, ShaderRef};

const DIAGNOSTIC_SHADER_HANDLE: Handle<Shader> =
    uuid_handle!("6a3f1b2c-8d74-4e91-b5c0-3f2a7d9e6148");

const DIAGNOSTIC_SHADER: &str = r#"
#import bevy_pbr::{
    pbr_fragment::pbr_input_from_standard_material,
    forward_io::{VertexOutput, FragmentOutput},
    pbr_functions::{
        apply_pbr_lighting,
        main_pass_post_lighting_processing,
    },
}

@group(#{MATERIAL_BIND_GROUP}) @binding(100)
var<uniform> diagnostic_param: f32;

@fragment
fn fragment(input: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    // На этом этапе PBR-функции намеренно не вызываются.
    // Проверяем только разрешение импортов и их зависимостей.
    var output: FragmentOutput;
    output.color = vec4<f32>(0.15, 0.65, 0.95, 1.0);
    return output;
}
"#;

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
struct DiagnosticExtension {
    #[uniform(100)]
    diagnostic_param: f32,
}

impl Default for DiagnosticExtension {
    fn default() -> Self {
        Self {
            diagnostic_param: 0.0,
        }
    }
}

impl MaterialExtension for DiagnosticExtension {
    fn fragment_shader() -> ShaderRef {
        DIAGNOSTIC_SHADER_HANDLE.clone().into()
    }
}

type DiagnosticMaterial = ExtendedMaterial<StandardMaterial, DiagnosticExtension>;

fn main() {
    let mut app = App::new();

    app.add_plugins(DefaultPlugins)
        .add_plugins(MaterialPlugin::<DiagnosticMaterial>::default());

    // Регистрируем шейдер до запуска систем и первого render extraction.
    {
        let mut shaders = app.world_mut().resource_mut::<Assets<Shader>>();
        shaders
            .insert(
                DIAGNOSTIC_SHADER_HANDLE.id(),
                Shader::from_wgsl(
                    DIAGNOSTIC_SHADER,
                    "monu_internal/materials/pbr_import_stage2.wgsl",
                ),
            )
            .expect("Failed to register stage 2 diagnostic shader");
    }

    app.add_systems(Startup, setup);
    app.run();
}

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<DiagnosticMaterial>>,
) {
    commands.spawn((
        Mesh3d(meshes.add(Cuboid::new(1.5, 1.5, 1.5))),
        MeshMaterial3d(materials.add(ExtendedMaterial {
            base: StandardMaterial {
                base_color: Color::WHITE,
                ..default()
            },
            extension: DiagnosticExtension::default(),
        })),
        Transform::from_xyz(0.0, 0.75, 0.0),
    ));

    commands.spawn((
        Camera3d::default(),
        Transform::from_xyz(3.5, 2.5, 5.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));

    commands.spawn((
        DirectionalLight {
            illuminance: 12_000.0,
            ..default()
        },
        Transform::from_rotation(Quat::from_euler(
            EulerRot::XYZ,
            -0.7,
            -0.5,
            0.0,
        )),
    ));
}
