//! Stage 3 diagnostic: exercise Bevy's real PBR lighting functions.
//!
//! Run from the workspace root:
//!   cargo run -p monu_engine --example material_pbr_import_stage3
//!
//! This shader imports and calls the real Bevy PBR lighting/post-processing
//! functions. The UUID handle construction is compatible with Bevy 0.19.

use std::marker::PhantomData;

use bevy::{
    asset::uuid::Uuid,
    pbr::{ExtendedMaterial, MaterialExtension, MaterialPlugin, StandardMaterial},
    prelude::*,
    render::render_resource::AsBindGroup,
    shader::{Shader, ShaderRef},
};

const SHADER_HANDLE: Handle<Shader> = Handle::Uuid(
    Uuid::from_u128(0x6f4d_6f6e_755f_7033_0000_0000_0000_0003),
    PhantomData,
);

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
fn fragment(
    input: VertexOutput,
    @builtin(front_facing) is_front: bool,
) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(input, is_front);

    // Preserve the standard material workflow while applying a neutral
    // multiplier, so both imported PBR functions are exercised.
    pbr_input.material.base_color =
        pbr_input.material.base_color * diagnostic_param;

    let lit_color = apply_pbr_lighting(pbr_input);

    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(pbr_input, lit_color);
    return out;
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
            diagnostic_param: 1.0,
        }
    }
}

impl MaterialExtension for DiagnosticExtension {
    fn fragment_shader() -> ShaderRef {
        SHADER_HANDLE.into()
    }
}

fn main() {
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "material_pbr_import_stage3".into(),
                resolution: (960, 640).into(),
                ..default()
            }),
            ..default()
        }))
        .add_plugins(MaterialPlugin::<
            ExtendedMaterial<StandardMaterial, DiagnosticExtension>,
        >::default())
        .add_systems(Startup, (register_shader, setup_scene).chain())
        .run();
}

fn register_shader(mut shaders: ResMut<Assets<Shader>>) {
    let _ = shaders.insert(
        SHADER_HANDLE.id(),
        Shader::from_wgsl(
            DIAGNOSTIC_SHADER,
            "monu/material_pbr_import_stage3.wgsl",
        ),
    );
}

fn setup_scene(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<
        Assets<ExtendedMaterial<StandardMaterial, DiagnosticExtension>>,
    >,
) {
    commands.spawn((
        Camera3d::default(),
        Transform::from_xyz(4.0, 3.0, 6.0).looking_at(Vec3::ZERO, Vec3::Y),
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

    let material = materials.add(ExtendedMaterial {
        base: StandardMaterial {
            base_color: Color::srgb(0.75, 0.35, 0.15),
            perceptual_roughness: 0.55,
            metallic: 0.1,
            ..default()
        },
        extension: DiagnosticExtension::default(),
    });

    commands.spawn((
        Mesh3d(meshes.add(Cuboid::new(2.0, 2.0, 2.0))),
        MeshMaterial3d(material),
    ));
}
