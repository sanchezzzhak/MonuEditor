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

pub const CLOUD_SHADER: &str = "shaders/monu_clouds.wgsl";

#[derive(Clone, Copy, Debug, ShaderType, Default)]
pub struct CloudUniforms {
    /// xyz = позиция камеры в локальном пространстве ячейки, w = мировое Y камеры
    pub camera_pos: Vec4,
    /// x = нижняя граница Y (в локальных координатах ячейки камеры), y = толщина слоя, z = покрытие, w = плотность
    pub layer_params: Vec4,
    /// x = масштаб формы, y = масштаб деталей, z = сила деталей, w = скорость закручивания краёв (curl)
    pub shape_params: Vec4,
    /// xyz = накопленный сдвиг ветра (по модулю периода шума), w = время (сек)
    pub wind_and_time: Vec4,
    /// x = поглощение (extinction), y = рассеивание (scattering), z = silver lining, w = multi-scatter
    pub optics_params: Vec4,
    /// xyz = направление активного светила (Солнце или Луна), w = покрытие перистых облаков (cirrus)
    pub sun_dir_cirrus: Vec4,
    /// xyz = цвет света (Солнце/Луна), w = интенсивность света для облаков
    pub sun_color_intensity: Vec4,
    /// xyz = цвет зенита неба, w = яркость звёзд (ночью)
    pub sky_zenith_stars: Vec4,
    /// xyz = позиция вспышки молнии (в координатах ячейки камеры), w = яркость вспышки (0..1)
    pub lightning_data: Vec4,
    /// x = max_steps, y = light_steps, z = quality (0..1), w = размер ячейки BigSpace
    pub quality_params: Vec4,
    /// x = 0.0 (резерв), y = seed_offset, z = region_scale, w = 0.0
    pub algo_params: Vec4,
    /// x = max_distance, y = sky_fog_influence, z = gap_streaks, w = gap_contrast
    pub horizon_and_gaps: Vec4,
    /// x = height_profile (0..3), y = grain_scale, z = grain_opacity, w = 0.0
    pub profile_and_grain: Vec4,
}

#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct MonuCloudMaterial {
    #[uniform(0)]
    pub uniforms: CloudUniforms,

    #[texture(1, dimension = "3d")]
    #[sampler(2)]
    pub noise_3d: Handle<Image>,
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
        if let Some(depth_stencil) = &mut descriptor.depth_stencil {
            depth_stencil.depth_write_enabled = Some(false);
            depth_stencil.depth_compare =
                Some(bevy::render::render_resource::CompareFunction::Always);
        }
        Ok(())
    }
}

