use bevy::{
    mesh::MeshVertexBufferLayoutRef,
    pbr::{Material, MaterialPipeline, MaterialPipelineKey},
    prelude::*,
    reflect::TypePath,
    render::render_resource::{
        AsBindGroup,
        RenderPipelineDescriptor,
        SpecializedMeshPipelineError,
    },
    shader::ShaderRef,
};

pub const CLOUD_SHADER: &str = "shaders/monu_clouds.wgsl";

#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct MonuCloudMaterial {
    /// Позиция камеры в мировых координатах.
    #[uniform(0)]
    pub camera_position: Vec4,

    /// Центр облачного слоя X, нижняя высота Y, центр Z, толщина.
    #[uniform(1)]
    pub cloud_bounds: Vec4,

    /// Покрытие, плотность, масштаб формы, масштаб деталей.
    #[uniform(2)]
    pub cloud_shape: Vec4,

    /// Поглощение, рассеивание, скорость ветра, время.
    #[uniform(3)]
    pub cloud_optics: Vec4,

    /// Параметры качества рендеринга.
    #[uniform(4)]
    pub cloud_quality: Vec4,
}

impl Default for MonuCloudMaterial {
    fn default() -> Self {
        Self {
            camera_position: Vec4::ZERO,
            cloud_bounds: Vec4::new(0.0, 1800.0, 0.0, 2500.0),
            cloud_shape: Vec4::new(0.45, 0.65, 0.00035, 0.003),
            cloud_optics: Vec4::new(0.8, 0.7, 12.0, 0.0),
            cloud_quality: Vec4::new(24.0, 0.0, 0.0, 0.0),
        }
    }
}

impl Material for MonuCloudMaterial {
    fn fragment_shader() -> ShaderRef {
        CLOUD_SHADER.into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }

    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        _key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        descriptor.primitive.cull_mode = Some(bevy::render::render_resource::Face::Front);
        Ok(())
    }
}
