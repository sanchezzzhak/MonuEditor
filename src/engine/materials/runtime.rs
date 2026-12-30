use super::compiler::{compile_master_material, CompiledGraph};
use super::graph::*;
use super::instance_validation::{
    resolve_material_instance,
    validate_material_instance,
    ResolvedMaterialParameters,
};
use super::storage::{
    load_material_graph_directory,
    load_material_instance_directory,
};
use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey};
use bevy::prelude::*;
use bevy::render::render_resource::{
    AsBindGroup, Extent3d, RenderPipelineDescriptor, ShaderType,
    SpecializedMeshPipelineError, TextureDimension, TextureFormat,
    TextureUsages, TextureViewDescriptor, TextureViewDimension,
};
use bevy::shader::{Shader, ShaderRef};

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

const MATERIAL_SHADER_PATH_PREFIX: &str = "monu_internal/materials/";

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct GraphMaterialKey {
    pub shader: Handle<Shader>,
}

#[derive(Clone, Copy, Debug, ShaderType, Reflect)]
pub struct InstanceParams {
    pub scalars: [Vec4; 8],
    pub vectors: [Vec4; 16],
    pub active_layers_mask: u32,
    pub layer_count: u32,
    pub _padding0: u32,
    pub _padding1: u32,
}

impl Default for InstanceParams {
    fn default() -> Self {
        Self {
            scalars: [Vec4::ZERO; 8],
            vectors: [Vec4::ONE; 16],
            active_layers_mask: u32::MAX,
            layer_count: 1,
            _padding0: 0,
            _padding1: 0,
        }
    }
}

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
#[bind_group_data(GraphMaterialKey)]
pub struct GraphMaterial {
    #[uniform(100)]
    pub params: InstanceParams,

    #[texture(101, dimension = "2d_array")]
    pub albedo_height_array: Handle<Image>,

    #[texture(102, dimension = "2d_array")]
    pub normal_array: Handle<Image>,

    #[texture(103, dimension = "2d_array")]
    #[sampler(104)]
    pub orm_array: Handle<Image>,

    #[texture(105, dimension = "2d_array", sample_type = "float")]
    #[sampler(106)]
    pub terrain_weightmap_array: Handle<Image>,

    pub shader: Handle<Shader>,
}

impl From<&GraphMaterial> for GraphMaterialKey {
    fn from(material: &GraphMaterial) -> Self {
        Self {
            shader: material.shader.clone(),
        }
    }
}

impl Material for GraphMaterial {
    fn vertex_shader() -> ShaderRef {
        ShaderRef::Default
    }

    fn fragment_shader() -> ShaderRef {
        ShaderRef::Default
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        true
    }

    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        if descriptor.label.as_deref() == Some("prepass_pipeline") {
            return Ok(());
        }

        let shader = key.bind_group_data.shader.clone();

        descriptor.vertex.shader = shader.clone();
        descriptor.vertex.entry_point = Some("vertex".into());

        if let Some(fragment) = descriptor.fragment.as_mut() {
            fragment.shader = shader;
            fragment.entry_point = Some("fragment".into());
        }

        Ok(())
    }
}


#[derive(Clone, Debug)]
pub struct InstanceTextureHandles {
    pub albedo_height: Handle<Image>,
    pub normal: Handle<Image>,
    pub orm: Handle<Image>,
}

#[derive(Resource, Default)]
pub struct CompiledMaterialCache {
    pub compiled: HashMap<String, CompiledGraph>,
    pub shader_handles: HashMap<String, Handle<Shader>>,
    pub instance_handles: HashMap<String, Handle<GraphMaterial>>,
    pub instance_texture_slots: HashMap<String, TextureBuildInput>,
    pub instance_texture_handles: HashMap<String, InstanceTextureHandles>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TextureBuildInput {
    pub domain: MaterialDomain,
    pub layers: Vec<MaterialLayer>,
    pub texture_params: Vec<String>,
    pub overrides: HashMap<String, LayerTextureSlot>,
    pub max_resolution: u32,
}

struct TextureBuildJob {
    instance_name: String,
    input: TextureBuildInput,
}

struct PackedChannelArray {
    data: Vec<u8>,
    size: u32,
    mip_levels: u32,
}

struct TextureBuildResult {
    instance_name: String,
    input: TextureBuildInput,
    layer_count: u32,
    albedo_height: PackedChannelArray,
    normal: PackedChannelArray,
    orm: PackedChannelArray,
}

#[derive(Resource, Default)]
pub struct TextureBuildQueue {
    completed: Arc<Mutex<Vec<TextureBuildResult>>>,
    pending: HashMap<String, TextureBuildInput>,
    sender: Option<std::sync::mpsc::Sender<TextureBuildJob>>,
}

pub struct UniversalMaterialPlugin;

impl Plugin for UniversalMaterialPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MaterialLibrary>()
            .init_resource::<CompiledMaterialCache>()
            .init_resource::<TextureBuildQueue>()
            .add_plugins(MaterialPlugin::<GraphMaterial>::default())
            .add_systems(
                Startup,
                (init_default_material_library, init_texture_workers),
            )
            .add_systems(
                Update,
                (
                    sync_project_material_library,
                    process_completed_textures,
                    process_dirty_materials,
                    persist_dirty_project_materials,
                    apply_assigned_materials,
                )
                .chain(),
            );
    }
}

fn register_graph_shader(
    graph_name: &str,
    source: String,
    shaders: &mut Assets<Shader>,
    cache: &mut CompiledMaterialCache,
) -> Handle<Shader> {
    if let Some(handle) = cache.shader_handles.get(graph_name).cloned() {
        shaders
            .insert(
                handle.id(),
                Shader::from_wesl(
                    source,
                    &format!("{MATERIAL_SHADER_PATH_PREFIX}{graph_name}.wesl"),
                ),
            )
            .expect("Failed to update Material Graph shader");
        return handle;
    }

    let handle = shaders.add(Shader::from_wesl(
        source,
        &format!("{MATERIAL_SHADER_PATH_PREFIX}{graph_name}.wesl"),
    ));
    cache
        .shader_handles
        .insert(graph_name.to_owned(), handle.clone());
    handle
}

fn init_default_material_library(mut lib: ResMut<MaterialLibrary>) {
    let g_pbr = MaterialGraphAsset::preset_default_pbr();
    let g_ow = MaterialGraphAsset::preset_openworld_triplanar();
    let g_terrain_solid = MaterialGraphAsset::preset_terrain_solid();

    let mut landscape_textures = HashMap::new();
    for (index, layer) in g_ow.layer_stack.layers.iter().enumerate() {
        let tint = match index {
            0 => [0.30, 0.48, 0.22],
            1 => [0.44, 0.42, 0.40],
            _ => [0.7, 0.7, 0.7],
        };
        landscape_textures.insert(
            layer.texture_parameter_key("base_color"),
            LayerTextureSlot {
                label: layer.name.clone(),
                path: None,
                fallback_tint: tint,
            },
        );
    }

    lib.instances
        .entry("MI_Terrain_Solid".into())
        .or_insert(MaterialInstanceAsset {
            name: "MI_Terrain_Solid".into(),
            parent_graph: g_terrain_solid.name.clone(),
            scalar_overrides: HashMap::new(),
            vector_overrides: HashMap::new(),
            texture_overrides: HashMap::new(),
        });

    lib.instances
        .entry("MI_DefaultPbr".into())
        .or_insert(MaterialInstanceAsset {
            name: "MI_DefaultPbr".into(),
            parent_graph: g_pbr.name.clone(),
            scalar_overrides: HashMap::new(),
            vector_overrides: HashMap::new(),
            texture_overrides: HashMap::new(),
        });

    lib.instances
        .entry("MI_OpenWorldLandscape".into())
        .or_insert(MaterialInstanceAsset {
            name: "MI_OpenWorldLandscape".into(),
            parent_graph: g_ow.name.clone(),
            scalar_overrides: HashMap::new(),
            vector_overrides: HashMap::new(),
            texture_overrides: HashMap::new(),
        });

    lib.active_graph_name = g_ow.name.clone();
    lib.dirty_graphs.extend([
        g_pbr.name.clone(),
        g_ow.name.clone(),
        g_terrain_solid.name.clone(),
    ]);
    lib.dirty_instances.extend([
        "MI_DefaultPbr".into(),
        "MI_OpenWorldLandscape".into(),
        "MI_Terrain_Solid".into(),
    ]);

    lib.graphs.entry(g_pbr.name.clone()).or_insert(g_pbr);
    lib.graphs.entry(g_ow.name.clone()).or_insert(g_ow);
    lib.graphs
        .entry(g_terrain_solid.name.clone())
        .or_insert(g_terrain_solid);
}

fn sync_project_material_library(
    paths: Res<crate::engine::project::ProjectPaths>,
    mut library: ResMut<MaterialLibrary>,
    mut base_library: Local<Option<MaterialLibrary>>,
    mut last_project: Local<Option<PathBuf>>,
) {
    if base_library.is_none() {
        *base_library = Some(library.clone());
    }
    let project_path = paths.active.then(|| paths.root_dir.clone());
    if *last_project == project_path {
        return;
    }
    let Some(base) = base_library.as_ref() else {
        return;
    };
    
    library.graphs = base.graphs.clone();
    library.instances = base.instances.clone();
    library.active_graph_name = base.active_graph_name.clone();
    library.save_dirty_graphs.clear();
    library.save_dirty_instances.clear();

    let Some(project_path) = project_path else {
        library.dirty_graphs = library.graphs.keys().cloned().collect();
        library.dirty_instances = library.instances.keys().cloned().collect();
        *last_project = None;
        return;
    };

    // Файлы проекта имеют приоритет над встроенными пресетами
    if let Ok(graphs) = load_material_graph_directory(&paths.material_graphs_dir) {
        for graph in graphs {
            library.graphs.insert(graph.name.clone(), graph.clone());
            library.dirty_graphs.push(graph.name);
        }
    }
    if let Ok(instances) = load_material_instance_directory(&paths.material_instances_dir) {
        for instance in instances {
            if let Some(parent) = library.graphs.get(&instance.parent_graph) {
                if validate_material_instance(&instance, parent).is_empty() {
                    library.instances.insert(instance.name.clone(), instance.clone());
                    library.dirty_instances.push(instance.name);
                }
            }
        }
    }
    *last_project = Some(project_path);

}

fn persist_dirty_project_materials(
    paths: Res<crate::engine::project::ProjectPaths>,
    mut library: ResMut<MaterialLibrary>,
    mut registry: ResMut<crate::engine::assets::AssetRegistry>,
) {
    if !paths.active {
        return;
    }
    if library.save_dirty_graphs.is_empty() && library.save_dirty_instances.is_empty() {
        return;
    }

    let graphs_to_reg = library.save_dirty_graphs.clone();
    let instances_to_reg = library.save_dirty_instances.clone();

    if let Ok(saved) = super::storage::save_dirty_library_to_project(
        &paths.material_graphs_dir,
        &paths.material_instances_dir,
        &mut library,
    ) {
        if saved > 0 {
            for name in graphs_to_reg {
                let rel = PathBuf::from(format!("Materials/Graphs/{name}.mmat"));
                let _ = registry.import(
                    &paths.content_dir,
                    &rel,
                    crate::engine::assets::AssetKind::MaterialGraph,
                );
            }
            for name in instances_to_reg {
                let rel = PathBuf::from(format!("Materials/Instances/{name}.mmi"));
                let _ = registry.import(
                    &paths.content_dir,
                    &rel,
                    crate::engine::assets::AssetKind::MaterialInstance,
                );
            }
        }
    }
}

fn init_texture_workers(mut queue: ResMut<TextureBuildQueue>) {
    let (sender, receiver) = std::sync::mpsc::channel::<TextureBuildJob>();
    let receiver = Arc::new(Mutex::new(receiver));

    for worker_index in 0..2 {
        let receiver = Arc::clone(&receiver);
        let completed = Arc::clone(&queue.completed);

        let _ = std::thread::Builder::new()
            .name(format!("monu-texture-worker-{worker_index}"))
            .spawn(move || loop {
                let job = {
                    let Ok(receiver) = receiver.lock() else { break };
                    match receiver.recv() {
                        Ok(job) => job,
                        Err(_) => break,
                    }
                };

                let result = build_instance_texture_arrays(job.instance_name, job.input);
                let Ok(mut completed) = completed.lock() else { break };
                completed.push(result);
            });
    }

    queue.sender = Some(sender);
}

fn process_completed_textures(
    lib: Res<MaterialLibrary>,
    mut queue: ResMut<TextureBuildQueue>,
    mut cache: ResMut<CompiledMaterialCache>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<GraphMaterial>>,
) {
    let completed = {
        let Ok(mut results) = queue.completed.lock() else { return };
        std::mem::take(&mut *results)
    };

    for result in completed {
        let pending_matches = queue
            .pending
            .get(&result.instance_name)
            .is_some_and(|pending| pending == &result.input);

        if !pending_matches {
            continue;
        }

        let Some(instance) = lib.instances.get(&result.instance_name) else {
            queue.pending.remove(&result.instance_name);
            continue;
        };
        let Some(graph) = lib.graphs.get(&instance.parent_graph) else {
            queue.pending.remove(&result.instance_name);
            continue;
        };

        let current_input = collect_texture_build_input(graph, instance);
        if current_input != result.input {
            queue.pending.remove(&result.instance_name);
            continue;
        }

        let handles = InstanceTextureHandles {
            albedo_height: create_array_image(result.albedo_height, result.layer_count, true, &mut images),
            normal: create_array_image(result.normal, result.layer_count, false, &mut images),
            orm: create_array_image(result.orm, result.layer_count, false, &mut images),
        };

        if let Some(material_handle) = cache.instance_handles.get(&result.instance_name) {
            if let Some(mut material) = materials.get_mut(material_handle) {
                material.albedo_height_array = handles.albedo_height.clone();
                material.normal_array = handles.normal.clone();
                material.orm_array = handles.orm.clone();
            }
        }

        cache.instance_texture_slots.insert(result.instance_name.clone(), result.input);
        cache.instance_texture_handles.insert(result.instance_name.clone(), handles);
        queue.pending.remove(&result.instance_name);
    }
}

fn process_dirty_materials(
    mut lib: ResMut<MaterialLibrary>,
    mut cache: ResMut<CompiledMaterialCache>,
    mut queue: ResMut<TextureBuildQueue>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<GraphMaterial>>,
    mut shaders: ResMut<Assets<Shader>>,
) {
    let mut dirty_graphs: Vec<String> = lib.dirty_graphs.drain(..).collect();
    dirty_graphs.sort();
    dirty_graphs.dedup();

    let mut failed_graphs = HashSet::new();

    for graph_name in dirty_graphs {
        let Some(graph) = lib.graphs.get(&graph_name) else { continue };

        let compiled = match compile_master_material(graph) {
            Ok(compiled) => compiled,
            Err(error) => {
                warn!("Failed to compile Material Graph '{}': {:?}", graph_name, error);
                failed_graphs.insert(graph_name.clone());
                lib.dirty_graphs.push(graph_name);
                continue;
            }
        };

        register_graph_shader(&graph_name, compiled.wesl_source.clone(), &mut shaders, &mut cache);
        cache.compiled.insert(graph_name.clone(), compiled);

        let dependent_instances: Vec<String> = lib
            .instances
            .iter()
            .filter(|(_, instance)| instance.parent_graph == graph_name)
            .map(|(name, _)| name.clone())
            .collect();

        lib.dirty_instances.extend(dependent_instances);
    }

    let dirty_instances: Vec<String> = lib.dirty_instances.drain(..).collect();
    let mut retry_instances = Vec::new();
    let mut retry_graphs = Vec::new();

    for instance_name in dirty_instances {
        let Some(instance) = lib.instances.get(&instance_name) else { continue };

        if failed_graphs.contains(&instance.parent_graph) {
            retry_instances.push(instance_name);
            continue;
        }
        let Some(graph) = lib.graphs.get(&instance.parent_graph) else { continue };
        let Some(shader_handle) = cache.shader_handles.get(&instance.parent_graph).cloned() else {
            retry_graphs.push(instance.parent_graph.clone());
            retry_instances.push(instance_name);
            continue;
        };

        let resolved = match resolve_material_instance(instance, graph) {
            Ok(parameters) => parameters,
            Err(diagnostics) => {
                for d in diagnostics {
                    warn!("Invalid Material Instance '{}': {}", instance_name, d.message);
                }
                continue;
            }
        };

        let params = build_instance_params(graph, &resolved);
        let texture_input = collect_texture_build_input(graph, instance);
        let texture_changed = cache
            .instance_texture_slots
            .get(&instance_name)
            .is_none_or(|cached| cached != &texture_input);

        if texture_changed {
            let already_pending = queue
                .pending
                .get(&instance_name)
                .is_some_and(|pending| pending == &texture_input);

            if !already_pending {
                queue.pending.insert(instance_name.clone(), texture_input.clone());
                if let Some(sender) = queue.sender.as_ref() {
                    if sender
                        .send(TextureBuildJob {
                            instance_name: instance_name.clone(),
                            input: texture_input,
                        })
                        .is_err()
                    {
                        queue.pending.remove(&instance_name);
                    }
                }
            }
        }

        let tex_handles = cache
            .instance_texture_handles
            .entry(instance_name.clone())
            .or_insert_with(|| build_placeholder_textures(graph, &instance.texture_overrides, &mut images))
            .clone();

        let layer_count = effective_layer_count(graph);
        let weightmap = build_default_weightmap_array(layer_count, &mut images);

        let material_data = GraphMaterial {
            params,
            albedo_height_array: tex_handles.albedo_height,
            normal_array: tex_handles.normal,
            orm_array: tex_handles.orm,
            terrain_weightmap_array: weightmap,
            shader: shader_handle,
        };

        if let Some(existing) = cache.instance_handles.get(&instance_name) {
            let _ = materials.insert(existing.id(), material_data);
        } else {
            let handle = materials.add(material_data);
            cache.instance_handles.insert(instance_name, handle);
        }
    }

    lib.dirty_graphs.extend(retry_graphs);
    lib.dirty_instances.extend(retry_instances);
}

fn effective_layer_count(graph: &MaterialGraphAsset) -> u32 {
    if !graph.layer_stack.layers.is_empty() {
        graph.layer_stack.layers.len().clamp(1, 32) as u32
    } else {
        let tex_nodes = graph
            .nodes
            .iter()
            .filter(|n| matches!(n.kind, MaterialNodeKind::TextureSlotParam { .. }))
            .count();
        tex_nodes.clamp(1, 32) as u32
    }
}

fn collect_texture_build_input(
    graph: &MaterialGraphAsset,
    instance: &MaterialInstanceAsset,
) -> TextureBuildInput {
    let mut texture_params: Vec<String> = graph
        .nodes
        .iter()
        .filter_map(|n| match &n.kind {
            MaterialNodeKind::TextureSlotParam { name } => Some(name.clone()),
            _ => None,
        })
        .collect();
    texture_params.sort();
    texture_params.dedup();

    TextureBuildInput {
        domain: graph.domain,
        layers: graph.layer_stack.layers.clone(),
        texture_params,
        overrides: instance.texture_overrides.clone(),
        max_resolution: 4096,
    }
}

fn build_instance_params(
    graph: &MaterialGraphAsset,
    resolved: &ResolvedMaterialParameters,
) -> InstanceParams {
    let mut params = InstanceParams {
        layer_count: effective_layer_count(graph),
        active_layers_mask: 0,
        ..default()
    };

    let scalar_names: BTreeSet<String> = graph
        .nodes
        .iter()
        .filter_map(|node| match &node.kind {
            MaterialNodeKind::ScalarParam { name, .. } => Some(name.clone()),
            _ => None,
        })
        .collect();

    for (slot, name) in scalar_names.iter().enumerate() {
        if slot >= params.scalars.len() * 4 {
            break;
        }
        if let Some(value) = resolved.scalars.get(name) {
            params.scalars[slot / 4][slot % 4] = *value;
        }
    }

    let vector_names: BTreeSet<String> = graph
        .nodes
        .iter()
        .filter_map(|node| match &node.kind {
            MaterialNodeKind::VectorParam { name, .. } => Some(name.clone()),
            _ => None,
        })
        .collect();

    for (slot, name) in vector_names.iter().enumerate() {
        if slot >= params.vectors.len() {
            break;
        }
        if let Some(value) = resolved.vectors.get(name) {
            params.vectors[slot] = Vec4::new(value[0], value[1], value[2], 1.0);
        }
    }

    for (index, layer) in graph.layer_stack.layers.iter().enumerate().take(32) {
        if layer.enabled {
            params.active_layers_mask |= 1u32 << index;
        }
    }
    if graph.layer_stack.layers.is_empty() {
        params.active_layers_mask = 1;
    }

    params
}

fn apply_assigned_materials(
    mut commands: Commands,
    cache: Res<CompiledMaterialCache>,
    query: Query<
    (
        Entity,
        &AssignedMaterial,
        Option<&MeshMaterial3d<GraphMaterial>>,
    ),
    (
        Without<crate::engine::terrain::TerrainChunk>,
        Or<(
            With<MeshMaterial3d<StandardMaterial>>,
            With<MeshMaterial3d<GraphMaterial>>,
        )>,
    ),
    >,
) {
    for (entity, assigned, graph_material) in &query {
        let Some(material_handle) = cache.instance_handles.get(&assigned.instance_name) else {
            continue;
        };
        if graph_material.is_some_and(|current| current.0 == *material_handle) {
            continue;
        }
        commands
            .entity(entity)
            .remove::<MeshMaterial3d<StandardMaterial>>()
            .insert(MeshMaterial3d(material_handle.clone()));
    }
}

fn build_placeholder_textures(
    graph: &MaterialGraphAsset,
    overrides: &HashMap<String, LayerTextureSlot>,
    images: &mut Assets<Image>,
) -> InstanceTextureHandles {
    let count = effective_layer_count(graph);
    let mut albedo_data = Vec::with_capacity(count as usize * 4);
    let mut normal_data = Vec::with_capacity(count as usize * 4);
    let mut orm_data = Vec::with_capacity(count as usize * 4);

    for i in 0..count as usize {
        if let Some(layer) = graph.layer_stack.layers.get(i) {
            let bc = resolve_layer_texture(layer, overrides, "base_color", layer.textures.base_color.as_ref());
            let h = resolve_layer_texture(layer, overrides, "height", layer.textures.height.as_ref());
            let norm = resolve_layer_texture(layer, overrides, "normal", layer.textures.normal.as_ref());
            let rough = resolve_layer_texture(layer, overrides, "roughness", layer.textures.roughness.as_ref());
            let ao = resolve_layer_texture(layer, overrides, "ao", layer.textures.ao.as_ref());
            let met = resolve_layer_texture(layer, overrides, "metallic", layer.textures.metallic.as_ref());

            let tint = bc.map(|s| s.fallback_tint).unwrap_or([0.7, 0.7, 0.7]);
            let hv = h.map(|s| s.fallback_tint[0]).unwrap_or(0.0);
            albedo_data.extend_from_slice(&[
                (tint[0].clamp(0.0, 1.0) * 255.0) as u8,
                (tint[1].clamp(0.0, 1.0) * 255.0) as u8,
                (tint[2].clamp(0.0, 1.0) * 255.0) as u8,
                (hv.clamp(0.0, 1.0) * 255.0) as u8,
            ]);

            let n_rg = norm
                .map(|s| [
                    (s.fallback_tint[0].clamp(0.0, 1.0) * 255.0) as u8,
                    (s.fallback_tint[1].clamp(0.0, 1.0) * 255.0) as u8,
                ])
                .unwrap_or([128, 128]);
            normal_data.extend_from_slice(&[n_rg[0], n_rg[1], 255, 255]);

            let rv = (rough.map(|s| s.fallback_tint[0]).unwrap_or(0.8).clamp(0.0, 1.0) * 255.0) as u8;
            let aov = (ao.map(|s| s.fallback_tint[0]).unwrap_or(1.0).clamp(0.0, 1.0) * 255.0) as u8;
            let mv = (met.map(|s| s.fallback_tint[0]).unwrap_or(0.0).clamp(0.0, 1.0) * 255.0) as u8;
            orm_data.extend_from_slice(&[rv, aov, mv, 255]);
        } else {
            albedo_data.extend_from_slice(&[179, 179, 179, 0]);
            normal_data.extend_from_slice(&[128, 128, 255, 255]);
            orm_data.extend_from_slice(&[204, 255, 0, 255]);
        }
    }

    InstanceTextureHandles {
        albedo_height: create_array_image(PackedChannelArray { data: albedo_data, size: 1, mip_levels: 1 }, count, true, images),
        normal: create_array_image(PackedChannelArray { data: normal_data, size: 1, mip_levels: 1 }, count, false, images),
        orm: create_array_image(PackedChannelArray { data: orm_data, size: 1, mip_levels: 1 }, count, false, images),
    }
}

fn create_array_image(
    packed: PackedChannelArray,
    layer_count: u32,
    is_srgb: bool,
    images: &mut Assets<Image>,
) -> Handle<Image> {
    let format = if is_srgb {
        TextureFormat::Rgba8UnormSrgb
    } else {
        TextureFormat::Rgba8Unorm
    };

    let depth = layer_count.max(1);
    let base_bytes = (packed.size * packed.size * 4 * depth) as usize;
    let first_mip = packed.data[..base_bytes.min(packed.data.len())].to_vec();

    let mut image = Image::new(
        Extent3d {
            width: packed.size,
            height: packed.size,
            depth_or_array_layers: depth,
        },
        TextureDimension::D2,
        first_mip,
        format,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );

    if packed.mip_levels > 1 {
        image.texture_descriptor.mip_level_count = packed.mip_levels;
        image.data = Some(packed.data);
    }

    image.texture_descriptor.usage |= TextureUsages::TEXTURE_BINDING;
    image.texture_view_descriptor = Some(TextureViewDescriptor {
        dimension: Some(TextureViewDimension::D2Array),
        ..default()
    });
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp: 8,
        ..default()
    });

    images.add(image)
}

pub fn build_default_weightmap_array(layer_count: u32, images: &mut Assets<Image>) -> Handle<Image> {
    let count = layer_count.clamp(1, 32);
    let mut data = vec![0u8; count as usize];
    data[0] = 255;

    let mut image = Image::new(
        Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: count,
        },
        TextureDimension::D2,
        data,
        TextureFormat::R8Unorm,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );

    image.texture_descriptor.usage |= TextureUsages::TEXTURE_BINDING;
    image.texture_view_descriptor = Some(TextureViewDescriptor {
        dimension: Some(TextureViewDimension::D2Array),
        ..default()
    });
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::ClampToEdge,
        address_mode_v: ImageAddressMode::ClampToEdge,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        ..default()
    });

    images.add(image)
}

fn choose_tier_resolution(max_dim: u32, cap: u32) -> u32 {
    if max_dim == 0 {
        return 4;
    }
    let tier = if max_dim > 2048 {
        4096
    } else if max_dim > 1024 {
        2048
    } else if max_dim > 512 {
        1024
    } else {
        512
    };
    tier.min(cap).max(4)
}

fn probe_channel_max_dim(slots: &[Option<&LayerTextureSlot>]) -> u32 {
    let mut max_dim = 0u32;
    for slot in slots.iter().flatten() {
        if let Some(path) = slot.path.as_ref() {
            if let Ok((w, h)) = image::image_dimensions(path) {
                max_dim = max_dim.max(w).max(h);
            }
        }
    }
    max_dim
}

fn generate_mip_chain(base_slices: &[Vec<u8>], base_size: u32) -> PackedChannelArray {
    let mip_levels = (32 - base_size.leading_zeros()).max(1);
    let mut total_bytes = 0usize;
    for mip in 0..mip_levels {
        let s = (base_size >> mip).max(1) as usize;
        total_bytes += s * s * 4 * base_slices.len();
    }

    let mut out = Vec::with_capacity(total_bytes);
    let mut current_slices = base_slices.to_vec();
    let mut cur_size = base_size;

    for mip in 0..mip_levels {
        if mip == 0 {
            for slice in &current_slices {
                out.extend_from_slice(slice);
            }
            continue;
        }
        let next_size = (cur_size >> 1).max(1);
        let mut next_slices = Vec::with_capacity(current_slices.len());

        for src in &current_slices {
            let mut dst = vec![0u8; (next_size * next_size * 4) as usize];
            for y in 0..next_size {
                for x in 0..next_size {
                    let sx0 = (x * 2).min(cur_size - 1);
                    let sx1 = (x * 2 + 1).min(cur_size - 1);
                    let sy0 = (y * 2).min(cur_size - 1);
                    let sy1 = (y * 2 + 1).min(cur_size - 1);

                    let i00 = ((sy0 * cur_size + sx0) * 4) as usize;
                    let i10 = ((sy0 * cur_size + sx1) * 4) as usize;
                    let i01 = ((sy1 * cur_size + sx0) * 4) as usize;
                    let i11 = ((sy1 * cur_size + sx1) * 4) as usize;
                    let di = ((y * next_size + x) * 4) as usize;

                    for c in 0..4 {
                        let sum = src[i00 + c] as u32
                            + src[i10 + c] as u32
                            + src[i01 + c] as u32
                            + src[i11 + c] as u32;
                        dst[di + c] = (sum / 4) as u8;
                    }
                }
            }
            out.extend_from_slice(&dst);
            next_slices.push(dst);
        }
        current_slices = next_slices;
        cur_size = next_size;
    }

    PackedChannelArray {
        data: out,
        size: base_size,
        mip_levels,
    }
}

fn build_instance_texture_arrays(
    instance_name: String,
    input: TextureBuildInput,
) -> TextureBuildResult {
    let count = if !input.layers.is_empty() {
        input.layers.len().clamp(1, 32)
    } else {
        input.texture_params.len().clamp(1, 32)
    };

    let mut albedo_slots = Vec::with_capacity(count);
    let mut height_slots = Vec::with_capacity(count);
    let mut normal_slots = Vec::with_capacity(count);
    let mut rough_slots = Vec::with_capacity(count);
    let mut ao_slots = Vec::with_capacity(count);
    let mut metal_slots = Vec::with_capacity(count);

    for i in 0..count {
        if let Some(layer) = input.layers.get(i) {
            albedo_slots.push(resolve_layer_texture(layer, &input.overrides, "base_color", layer.textures.base_color.as_ref()));
            height_slots.push(resolve_layer_texture(layer, &input.overrides, "height", layer.textures.height.as_ref()));
            normal_slots.push(resolve_layer_texture(layer, &input.overrides, "normal", layer.textures.normal.as_ref()));
            rough_slots.push(resolve_layer_texture(layer, &input.overrides, "roughness", layer.textures.roughness.as_ref()));
            ao_slots.push(resolve_layer_texture(layer, &input.overrides, "ao", layer.textures.ao.as_ref()));
            metal_slots.push(resolve_layer_texture(layer, &input.overrides, "metallic", layer.textures.metallic.as_ref()));
        } else if let Some(param_name) = input.texture_params.get(i) {
            let key = format!("param.{param_name}");
            albedo_slots.push(input.overrides.get(&key));
            height_slots.push(None);
            normal_slots.push(None);
            rough_slots.push(None);
            ao_slots.push(None);
            metal_slots.push(None);
        } else {
            albedo_slots.push(None);
            height_slots.push(None);
            normal_slots.push(None);
            rough_slots.push(None);
            ao_slots.push(None);
            metal_slots.push(None);
        }
    }
    let albedo_size = choose_tier_resolution(
        probe_channel_max_dim(&albedo_slots).max(probe_channel_max_dim(&height_slots)),
        input.max_resolution.min(4096),
    );
    let normal_size = choose_tier_resolution(
        probe_channel_max_dim(&normal_slots),
        input.max_resolution.min(2048),
    );
    let orm_size = choose_tier_resolution(
        probe_channel_max_dim(&rough_slots)
        .max(probe_channel_max_dim(&ao_slots))
        .max(probe_channel_max_dim(&metal_slots)),
        input.max_resolution.min(1024),
    );
    let load_rgba = |slot: Option<&LayerTextureSlot>, size: u32, fallback: [u8; 4]| -> Vec<u8> {
        let px_count = (size * size) as usize;
        let Some(slot) = slot else {
            return fallback.repeat(px_count);
        };
        let default_tint = [
            (slot.fallback_tint[0].clamp(0.0, 1.0) * 255.0) as u8,
            (slot.fallback_tint[1].clamp(0.0, 1.0) * 255.0) as u8,
            (slot.fallback_tint[2].clamp(0.0, 1.0) * 255.0) as u8,
            fallback[3],
        ];
        let Some(path) = slot.path.as_ref() else {
            return default_tint.repeat(px_count);
        };
        match image::open(path) {
            Ok(img) => img
                .resize_exact(size, size, image::imageops::FilterType::Lanczos3)
                .to_rgba8()
                .into_raw(),
            Err(err) => {
                warn!("Material texture load failed '{}': {}", path.display(), err);
                default_tint.repeat(px_count)
            }
        }
    };
    
    let mut albedo_slices = Vec::with_capacity(count);
    let mut normal_slices = Vec::with_capacity(count);
    let mut orm_slices = Vec::with_capacity(count);

    for i in 0..count {
        let mut alb = load_rgba(albedo_slots[i], albedo_size, [179, 179, 179, 0]);
        if height_slots[i].is_some() {
            let h_px = load_rgba(height_slots[i], albedo_size, [0, 0, 0, 0]);
            for p in 0..(albedo_size * albedo_size) as usize {
                alb[p * 4 + 3] = h_px[p * 4];
            }
        }
        albedo_slices.push(alb);

        let n_px = load_rgba(normal_slots[i], normal_size, [128, 128, 255, 255]);
        normal_slices.push(n_px);

        let r_px = load_rgba(rough_slots[i], orm_size, [204, 204, 204, 255]);
        let ao_px = load_rgba(ao_slots[i], orm_size, [255, 255, 255, 255]);
        let m_px = load_rgba(metal_slots[i], orm_size, [0, 0, 0, 255]);
        let orm_px_count = (orm_size * orm_size) as usize;
        let mut orm = Vec::with_capacity(orm_px_count * 4);
        for p in 0..orm_px_count {
            orm.extend_from_slice(&[r_px[p * 4], ao_px[p * 4], m_px[p * 4], 255]);
        }
        orm_slices.push(orm);
    }

    TextureBuildResult {
        instance_name,
        input,
        layer_count: count as u32,
        albedo_height: generate_mip_chain(&albedo_slices, albedo_size),
        normal: generate_mip_chain(&normal_slices, normal_size),
        orm: generate_mip_chain(&orm_slices, orm_size),
    }
}

fn resolve_layer_texture<'a>(
    layer: &MaterialLayer,
    overrides: &'a HashMap<String, LayerTextureSlot>,
    channel: &str,
    source: Option<&'a LayerTextureSlot>,
) -> Option<&'a LayerTextureSlot> {
    let override_slot = overrides.get(&layer.texture_parameter_key(channel));
    if let Some(slot) = override_slot.filter(|slot| slot.path.is_some()) {
        return Some(slot);
    }
    source.or(override_slot)
}
