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
use bevy::prelude::*;
use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey};
use bevy::render::render_resource::{
    AsBindGroup, Extent3d, RenderPipelineDescriptor, ShaderType,
    SpecializedMeshPipelineError, TextureDimension, TextureFormat,
    TextureUsages, TextureViewDescriptor, TextureViewDimension,
};
use bevy::asset::RenderAssetUsages;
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

    pub active_layers: [UVec4; 8],
    pub active_layer_count: u32,
    pub layer_count: u32,
    pub _padding0: u32,
    pub _padding1: u32,
}

impl Default for InstanceParams {
    fn default() -> Self {
        Self {
            scalars: [Vec4::ZERO; 8],
            vectors: [Vec4::ONE; 16],
            active_layers: [UVec4::ZERO; 8],
            active_layer_count: 0,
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
    #[sampler(102)]
    pub layer_tex_array: Handle<Image>,

    #[texture(103, dimension = "2d_array", sample_type = "float")]
    #[sampler(104)]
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
        false
    }

    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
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

#[derive(Resource, Default)]
pub struct CompiledMaterialCache {
    pub compiled: HashMap<String, CompiledGraph>,
    pub shader_handles: HashMap<String, Handle<Shader>>,
    pub instance_handles: HashMap<String, Handle<GraphMaterial>>,
    pub instance_texture_slots: HashMap<String, TextureBuildInput>,
    pub instance_texture_handles: HashMap<String, Handle<Image>>,
}

#[derive(Clone, Debug, PartialEq)]
struct TextureBuildInput {
    layers: Vec<MaterialLayer>,
    overrides: HashMap<String, LayerTextureSlot>,
}

struct TextureBuildJob {
    instance_name: String,
    input: TextureBuildInput,
}

struct TextureBuildResult {
    instance_name: String,
    input: TextureBuildInput,
    data: Vec<u8>,
    size: u32,
    count: u32,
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
                (
                    init_default_material_library,
                    init_texture_workers,
                ),
            )
            .add_systems(
                Update,
                (
                    sync_project_material_library,
                    process_completed_textures,
                    process_dirty_materials,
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

    let mut default_pbr_textures = HashMap::new();

    if let Some(layer) = g_pbr.layer_stack.layers.first() {
        default_pbr_textures.insert(
            layer.texture_parameter_key("base_color"),
            LayerTextureSlot {
                label: "BaseTex".into(),
                path: None,
                fallback_tint: [0.75, 0.75, 0.78],
            },
        );
    }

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
            texture_overrides: default_pbr_textures,
        });

    lib.instances
        .entry("MI_OpenWorldLandscape".into())
        .or_insert(
        MaterialInstanceAsset {
            name: "MI_OpenWorldLandscape".into(),
            parent_graph: g_ow.name.clone(),
            scalar_overrides: HashMap::new(),
            vector_overrides: HashMap::new(),
            texture_overrides: landscape_textures,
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

    let Some(project_path) = project_path else {
        *last_project = None;
        return;
    };

    let graphs = match load_material_graph_directory(&paths.material_graphs_dir) {
        Ok(graphs) => graphs,
        Err(error) => {
            warn!("Не удалось загрузить Material Graph проекта: {error}");
            *last_project = Some(project_path);
            return;
        }
    };

    let instances = match load_material_instance_directory(&paths.material_instances_dir) {
        Ok(instances) => instances,
        Err(error) => {
            warn!("Не удалось загрузить Material Instance проекта: {error}");
            *last_project = Some(project_path);
            return;
        }
    };

    let mut graph_names = HashSet::new();

    for graph in &graphs {
        if !graph_names.insert(graph.name.clone()) {
            warn!("Повторяющееся имя Material Graph: {}", graph.name);
            *last_project = Some(project_path);
            return;
        }
    }

    for graph in graphs {
        library.graphs.insert(graph.name.clone(), graph.clone());
        library.dirty_graphs.push(graph.name);
    }

    let mut instance_names = HashSet::new();

    for instance in &instances {
        if !instance_names.insert(instance.name.clone()) {
            warn!("Повторяющееся имя Material Instance: {}", instance.name);
            *last_project = Some(project_path);
            return;
        }

        let Some(parent) = library.graphs.get(&instance.parent_graph) else {
            warn!(
                "Material Instance '{}' ссылается на отсутствующий граф '{}'",
                instance.name,
                instance.parent_graph
            );
            *last_project = Some(project_path);
            return;
        };

        let diagnostics = validate_material_instance(instance, parent);

        if !diagnostics.is_empty() {
            warn!(
                "Material Instance '{}' не прошёл проверку",
                instance.name
            );
            *last_project = Some(project_path);
            return;
        }
    }

    for instance in instances {
        library.instances.insert(instance.name.clone(), instance.clone());
        library.dirty_instances.push(instance.name);
    }

    info!(
        "Материалы проекта загружены: {} графов, {} инстансов",
        graph_names.len(),
        instance_names.len()
    );

    *last_project = Some(project_path);
}

fn init_texture_workers(mut queue: ResMut<TextureBuildQueue>) {
    let (sender, receiver) = std::sync::mpsc::channel::<TextureBuildJob>();
    let receiver = Arc::new(Mutex::new(receiver));

    for worker_index in 0..2 {
        let receiver = Arc::clone(&receiver);
        let completed = Arc::clone(&queue.completed);

        let result = std::thread::Builder::new()
            .name(format!("monu-texture-worker-{worker_index}"))
            .spawn(move || loop {
                let job = {
                    let Ok(receiver) = receiver.lock() else {
                        break;
                    };

                    match receiver.recv() {
                        Ok(job) => job,
                        Err(_) => break,
                    }
                };

                let size = 128u32;
                let count = (job.input.layers.len().clamp(1, 32) * 2) as u32;

                let data = build_instance_texture_data(
                    &job.input.layers,
                    &job.input.overrides,
                    size,
                    count,
                );

                let result = TextureBuildResult {
                    instance_name: job.instance_name,
                    input: job.input,
                    data,
                    size,
                    count,
                };

                let Ok(mut completed) = completed.lock() else {
                    break;
                };

                completed.push(result);
            });

        if let Err(error) = result {
            warn!("Failed to start texture worker {}: {}", worker_index, error);
        }
    }

    queue.sender = Some(sender);
}

fn texture_result_is_current(
    pending_input: &TextureBuildInput,
    current_input: &TextureBuildInput,
    result_input: &TextureBuildInput,
) -> bool {
    pending_input == result_input && current_input == result_input
}

fn process_completed_textures(
    lib: Res<MaterialLibrary>,
    mut queue: ResMut<TextureBuildQueue>,
    mut cache: ResMut<CompiledMaterialCache>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<GraphMaterial>>,
) {
    let completed = {
        let Ok(mut results) = queue.completed.lock() else {
            return;
        };

        std::mem::take(&mut *results)
    };

    for result in completed {
        info!(
            "Material texture worker completed: instance='{}', size={}x{}, array_layers={}, bytes={}",
            result.instance_name,
            result.size,
            result.size,
            result.count,
            result.data.len()
        );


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

        let current_input = TextureBuildInput {
            layers: graph.layer_stack.layers.clone(),
            overrides: instance.texture_overrides.clone(),
        };

        if !texture_result_is_current(
            &result.input,
            &current_input,
            &result.input,
        ) {
            queue.pending.remove(&result.instance_name);
            continue;
        }

        let image_handle = create_layer_texture_array_image(
            result.data,
            result.size,
            result.count,
            &mut images,
        );

        if let Some(material_handle) =
            cache.instance_handles.get(&result.instance_name)
        {
            if let Some(mut material) = materials.get_mut(material_handle) {
                material.layer_tex_array = image_handle.clone();
                info!(
                    "Material texture array applied: instance='{}'",
                    result.instance_name
                );
            }
        }

        cache.instance_texture_slots.insert(
            result.instance_name.clone(),
            result.input,
        );

        cache.instance_texture_handles.insert(
            result.instance_name.clone(),
            image_handle,
        );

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
        let Some(graph) = lib.graphs.get(&graph_name) else {
            warn!("Material Graph '{}' is missing", graph_name);
            continue;
        };

        let compiled = match compile_master_material(graph) {
            Ok(compiled) => compiled,
            Err(error) => {
                warn!(
                    "Failed to compile Material Graph '{}': {:?}",
                    graph_name,
                    error
                );
                failed_graphs.insert(graph_name.clone());
                lib.dirty_graphs.push(graph_name);
                continue;
            }
        };

        register_graph_shader(
            &graph_name,
            compiled.wesl_source.clone(),
            &mut shaders,
            &mut cache,
        );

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
        let Some(instance) = lib.instances.get(&instance_name) else {
            continue;
        };

        if failed_graphs.contains(&instance.parent_graph) {
            retry_instances.push(instance_name);
            continue;
        }

        let Some(graph) = lib.graphs.get(&instance.parent_graph) else {
            warn!(
                "Parent Material Graph '{}' for Instance '{}' is missing",
                instance.parent_graph,
                instance_name
            );
            continue;
        };

        let Some(_compiled) = cache.compiled.get(&instance.parent_graph) else {
            retry_graphs.push(instance.parent_graph.clone());
            retry_instances.push(instance_name);
            continue;
        };

        let Some(shader_handle) = cache.shader_handles.get(&instance.parent_graph).cloned() else {
            retry_graphs.push(instance.parent_graph.clone());
            retry_instances.push(instance_name);
            continue;
        };

        let resolved = match resolve_material_instance(instance, graph) {
            Ok(parameters) => parameters,
            Err(diagnostics) => {
                for diagnostic in diagnostics {
                    warn!(
                        "Invalid Material Instance '{}': {}",
                        instance_name,
                        diagnostic.message
                    );
                }
                continue;
            }
        };

        let params = build_instance_params(instance, graph, &resolved);

        let texture_input = TextureBuildInput {
            layers: graph.layer_stack.layers.clone(),
            overrides: instance.texture_overrides.clone(),
        };

        info!(
            "Material texture input: instance='{}', layers={}, base_color={:?}",
            instance_name,
            texture_input.layers.len(),
            texture_input.layers.iter().map(|layer| {
                layer.textures.base_color.as_ref()
                .and_then(|slot| slot.path.as_ref())
                .map(|path| path.display().to_string())
            }).collect::<Vec<_>>()
        );


        let texture_changed = cache
            .instance_texture_slots
            .get(&instance_name)
            .map_or(true, |cached| cached != &texture_input);

        let layer_tex_array = if texture_changed {
            let already_pending = queue
                .pending
                .get(&instance_name)
                .is_some_and(|pending| pending == &texture_input);

            if !already_pending {
                let job = TextureBuildJob {
                    instance_name: instance_name.clone(),
                    input: texture_input.clone(),
                };

                queue.pending.insert(
                    instance_name.clone(),
                    texture_input.clone(),
                );

                match queue.sender.as_ref().map(|sender| sender.send(job)) {
                    Some(Ok(())) => {}
                    Some(Err(error)) => {
                        queue.pending.remove(&instance_name);

                        warn!(
                            "Failed to queue texture build for '{}': {}",
                            instance_name,
                            error
                        );
                    }
                    None => {
                        queue.pending.remove(&instance_name);

                        warn!(
                            "Texture workers are not initialized for '{}'",
                            instance_name
                        );
                    }
                }
            }

            if let Some(handle) = cache.instance_texture_handles.get(&instance_name) {
                handle.clone()
            } else {
                let handle = build_placeholder_layer_texture_array(
                    &graph.layer_stack.layers,
                    &instance.texture_overrides,
                    &mut images,
                );

                cache.instance_texture_handles.insert(
                    instance_name.clone(),
                    handle.clone(),
                );

                handle
            }
        } else if let Some(handle) = cache.instance_texture_handles.get(&instance_name) {
            handle.clone()
        } else {
            let handle = build_placeholder_layer_texture_array(
                &graph.layer_stack.layers,
                &instance.texture_overrides,
                &mut images,
            );

            cache.instance_texture_handles.insert(
                instance_name.clone(),
                handle.clone(),
            );

            handle
        };

        let weightmap = build_default_weightmap_array(&mut images);

        let material_data = GraphMaterial {
            params,
            layer_tex_array,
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

fn build_instance_params(
    instance: &MaterialInstanceAsset,
    graph: &MaterialGraphAsset,
    resolved: &ResolvedMaterialParameters,
) -> InstanceParams {
    let mut params = InstanceParams {
        layer_count: graph.layer_stack.layers.len().clamp(1, 32) as u32,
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
            params.vectors[slot] = Vec4::new(
                value[0],
                value[1],
                value[2],
                1.0,
            );
        }
    }

    for layer in graph.layer_stack.layers.iter().filter(|layer| layer.enabled) {
        let slot = params.active_layer_count as usize;

        if slot >= 32 {
            break;
        }

        params.active_layers[slot / 4][slot % 4] = layer.id;
        params.active_layer_count += 1;
    }

    let _ = instance;
    params
}

fn apply_assigned_materials(
    mut commands: Commands,
    cache: Res<CompiledMaterialCache>,
    query: Query<
    (
        Entity,
        &AssignedMaterial,
        Option<&MeshMaterial3d<StandardMaterial>>,
        Option<&MeshMaterial3d<GraphMaterial>>,
    ),
    Or<(
        With<MeshMaterial3d<StandardMaterial>>,
        With<MeshMaterial3d<GraphMaterial>>,
    )>,
    >,
) {
    for (entity, assigned, _standard_material, graph_material) in &query {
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

fn build_placeholder_layer_texture_array(
    layers: &[MaterialLayer],
    overrides: &HashMap<String, LayerTextureSlot>,
    images: &mut Assets<Image>,
) -> Handle<Image> {
    let layer_count = layers.len().clamp(1, 32);
    let mut data = Vec::with_capacity(layer_count * 2 * 4);

    for layer_index in 0..layer_count {
        let Some(layer) = layers.get(layer_index) else {
            // Пустой слой: Base Color RGB + Height A.
            data.extend_from_slice(&[179, 179, 179, 0]);

            // Normal RG + Roughness B + AO A.
            data.extend_from_slice(&[128, 128, 204, 255]);

            continue;
        };

        let base_color = resolve_layer_texture(
            layer,
            overrides,
            "base_color",
            layer.textures.base_color.as_ref(),
        );

        let height = resolve_layer_texture(
            layer,
            overrides,
            "height",
            layer.textures.height.as_ref(),
        );

        let normal = resolve_layer_texture(
            layer,
            overrides,
            "normal",
            layer.textures.normal.as_ref(),
        );

        let roughness = resolve_layer_texture(
            layer,
            overrides,
            "roughness",
            layer.textures.roughness.as_ref(),
        );

        let ao = resolve_layer_texture(
            layer,
            overrides,
            "ao",
            layer.textures.ao.as_ref(),
        );

        let tint = base_color
            .map(|slot| slot.fallback_tint)
            .unwrap_or([0.7, 0.7, 0.7]);

        // Height хранится в красном канале отдельного Height Slot.
        // Без него используется прежний fallback — 0.0.
        let height_value = height
            .map(|slot| slot.fallback_tint[0])
            .unwrap_or(0.0);

        data.extend_from_slice(&[
            (tint[0].clamp(0.0, 1.0) * 255.0) as u8,
            (tint[1].clamp(0.0, 1.0) * 255.0) as u8,
            (tint[2].clamp(0.0, 1.0) * 255.0) as u8,
            (height_value.clamp(0.0, 1.0) * 255.0) as u8,
        ]);

        // Slice 1: Normal RG + Roughness B + AO A.
        let normal_rg = normal
            .map(|slot| {
                [
                    (slot.fallback_tint[0].clamp(0.0, 1.0) * 255.0) as u8,
                    (slot.fallback_tint[1].clamp(0.0, 1.0) * 255.0) as u8,
                ]
            })
            .unwrap_or([128, 128]);

        let roughness_value = roughness
            .map(|slot| slot.fallback_tint[0])
            .unwrap_or(0.8);

        let ao_value = ao
            .map(|slot| slot.fallback_tint[0])
            .unwrap_or(1.0);

        data.extend_from_slice(&[
            normal_rg[0],
            normal_rg[1],
            (roughness_value.clamp(0.0, 1.0) * 255.0) as u8,
            (ao_value.clamp(0.0, 1.0) * 255.0) as u8,
        ]);
    }

    create_layer_texture_array_image(
        data,
        1,
        (layer_count * 2) as u32,
        images,
    )
}

fn create_layer_texture_array_image(
    data: Vec<u8>,
    size: u32,
    count: u32,
    images: &mut Assets<Image>,
) -> Handle<Image> {
    let mut image = Image::new(
        Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: count,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );

    image.texture_descriptor.usage |= TextureUsages::TEXTURE_BINDING;
    image.texture_view_descriptor = Some(TextureViewDescriptor {
        dimension: Some(TextureViewDimension::D2Array),
        ..default()
    });

    images.add(image)
}

fn build_default_weightmap_array(images: &mut Assets<Image>) -> Handle<Image> {
    let mut data = vec![0u8; 32];
    data[0] = 255;

    let mut image = Image::new(
        Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 32,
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

    images.add(image)
}

fn build_instance_texture_data(
    layers: &[MaterialLayer],
    overrides: &HashMap<String, LayerTextureSlot>,
    size: u32,
    count: u32,
) -> Vec<u8> {
    let pixel_count = (size * size) as usize;
    let slice_size = pixel_count * 4;
    let mut data = Vec::with_capacity(slice_size * count as usize);

    let load_channel = |slot: Option<&LayerTextureSlot>,
        fallback: [u8; 4]| -> Vec<u8> {
            let Some(slot) = slot else {
                return fallback.repeat(pixel_count);
            };

            let Some(path) = slot.path.as_ref() else {
                return [
                    (slot.fallback_tint[0].clamp(0.0, 1.0) * 255.0) as u8,
                    (slot.fallback_tint[1].clamp(0.0, 1.0) * 255.0) as u8,
                    (slot.fallback_tint[2].clamp(0.0, 1.0) * 255.0) as u8,
                    fallback[3],
                ]
                    .repeat(pixel_count);
            };

            match image::open(path) {
                Ok(image) => image
                    .resize_exact(
                        size,
                        size,
                        image::imageops::FilterType::Triangle,
                    )
                    .to_rgba8()
                    .into_raw(),

                Err(error) => {
                    warn!(
                        "Material texture load failed: '{}' — {}",
                        path.display(),
                        error
                    );

                    [
                        (slot.fallback_tint[0].clamp(0.0, 1.0) * 255.0) as u8,
                        (slot.fallback_tint[1].clamp(0.0, 1.0) * 255.0) as u8,
                        (slot.fallback_tint[2].clamp(0.0, 1.0) * 255.0) as u8,
                        fallback[3],
                    ]
                    .repeat(pixel_count)
                }
            }
        };

    for layer_index in 0..count.div_ceil(2) as usize {
        let layer = layers.get(layer_index);

        let Some(layer) = layer else {
            data.extend_from_slice(&[179, 179, 179, 0].repeat(pixel_count));
            data.extend_from_slice(&[128, 128, 204, 255].repeat(pixel_count));
            continue;
        };


        let base_color = resolve_layer_texture(
            layer,
            overrides,
            "base_color",
            layer.textures.base_color.as_ref(),
        );
        let height = resolve_layer_texture(
            layer,
            overrides,
            "height",
            layer.textures.height.as_ref(),
        );
        let normal = resolve_layer_texture(
            layer,
            overrides,
            "normal",
            layer.textures.normal.as_ref(),
        );
        let roughness = resolve_layer_texture(
            layer,
            overrides,
            "roughness",
            layer.textures.roughness.as_ref(),
        );
        let ao = resolve_layer_texture(
            layer,
            overrides,
            "ao",
            layer.textures.ao.as_ref(),
        );
        // Slice 0: Base Color RGB + Height A.
        let mut albedo_pixels = load_channel(
            base_color,
            [179, 179, 179, 0],
        );

        if height.is_some() {
            // Height использует R-канал отдельной текстуры.
            // RGB Base Color остаётся нетронутым.
            let height_pixels = load_channel(
                height,
                [0, 0, 0, 0],
            );

            for pixel in 0..pixel_count {
                let offset = pixel * 4;
                albedo_pixels[offset + 3] = height_pixels[offset];
            }
        }

        data.extend_from_slice(&albedo_pixels);

        // Slice 1: Normal RG + Roughness B + AO A.
        let normal_pixels = load_channel(
            normal,
            [128, 128, 255, 255],
        );

        let roughness_pixels = load_channel(
            roughness,
            [204, 204, 204, 255],
        );

        let ao_pixels = load_channel(
            ao,
            [255, 255, 255, 255],
        );

        let mut packed_pixels = Vec::with_capacity(slice_size);

        for pixel in 0..pixel_count {
            let normal_offset = pixel * 4;
            let roughness_offset = pixel * 4;
            let ao_offset = pixel * 4;

            packed_pixels.extend_from_slice(&[
                normal_pixels[normal_offset],
                normal_pixels[normal_offset + 1],
                roughness_pixels[roughness_offset],
                ao_pixels[ao_offset],
            ]);
        }

        data.extend_from_slice(&packed_pixels);
    }

    data.truncate(slice_size * count as usize);
    data
}

fn resolve_layer_texture<'a>(
    layer: &MaterialLayer,
    overrides: &'a HashMap<String, LayerTextureSlot>,
    channel: &str,
    source: Option<&'a LayerTextureSlot>,
) -> Option<&'a LayerTextureSlot> {
    let override_slot = overrides.get(&layer.texture_parameter_key(channel));

    // Explicit instance texture has priority.
    if let Some(slot) = override_slot.filter(|slot| slot.path.is_some()) {
        return Some(slot);
    }

    // Otherwise use the texture assigned directly to the graph layer.
    source.or(override_slot)
}
