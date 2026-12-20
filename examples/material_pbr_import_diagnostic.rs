use bevy::asset::uuid_handle;
use bevy::pbr::{ExtendedMaterial, MaterialExtension};
use bevy::prelude::*;
use bevy::render::render_resource::AsBindGroup;
use bevy::shader::{Shader, ShaderRef};

const DIAGNOSTIC_SHADER_HANDLE: Handle<Shader> =
    uuid_handle!("5f4e2d1a-9c73-4b80-a6e1-2d8f7c0b9135");

const DIAGNOSTIC_SHADER: &str = r#"
#import bevy_pbr::forward_io::{VertexOutput, FragmentOutput}

@group(#{MATERIAL_BIND_GROUP}) @binding(100)
var<uniform> diagnostic_param: f32;

@fragment
fn fragment(input: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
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

    // Register the shader directly so this diagnostic needs no external asset file.
    {
        let mut shaders = app.world_mut().resource_mut::<Assets<Shader>>();
        shaders
            .insert(
                DIAGNOSTIC_SHADER_HANDLE.id(),
                Shader::from_wgsl(
                    DIAGNOSTIC_SHADER,
                    "monu_internal/materials/pbr_import_diagnostic.wgsl",
                ),
            )
            .expect("Failed to register diagnostic shader");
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
