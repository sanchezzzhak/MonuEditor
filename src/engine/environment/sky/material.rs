use bevy::{
    mesh::MeshVertexBufferLayoutRef,
    pbr::{Material, MaterialPipeline, MaterialPipelineKey},
    prelude::*,
    reflect::TypePath,
    render::render_resource::{
        AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError,
    },
    shader::ShaderRef,
};

pub const SKY_SHADER: &str = "shaders/monu_sky.wesl";

#[derive(Clone, Copy, Debug, ShaderType, Default)]
pub struct SkyUniforms {
    /// xyz = направление Солнца, w = время суток (0..24)
    pub sun_dir_time: Vec4,
    /// xyz = направление Луны, w = фаза Луны (0..1)
    pub moon_dir_phase: Vec4,
    /// xyz = цвет Солнца, w = интенсивность свечения Солнца
    pub sun_color_power: Vec4,
    /// xyz = оттенок зенита неба, w = яркость звёзд (0..1)
    pub zenith_and_stars: Vec4,
    /// xyz = оттенок горизонта неба, w = фактор пасмурности (0..1)
    pub horizon_and_overcast: Vec4,
    /// x = quality (0..1), y = time_secs, z = 0.0, w = 0.0
    pub quality_and_anim: Vec4,
}

#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct MonuSkyMaterial {
    #[uniform(0)]
    pub uniforms: SkyUniforms,
}

impl Material for MonuSkyMaterial {
    fn fragment_shader() -> ShaderRef {
        SKY_SHADER.into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Opaque
    }

    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        _key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        // Рисуем внутреннюю стенку купола позади всей геометрии и облаков
        descriptor.primitive.cull_mode = Some(bevy::render::render_resource::Face::Front);
        if let Some(depth_stencil) = &mut descriptor.depth_stencil {
            depth_stencil.depth_write_enabled = Some(false);
            depth_stencil.depth_compare =
                Some(bevy::render::render_resource::CompareFunction::GreaterEqual);
        }
        Ok(())
    }
}
