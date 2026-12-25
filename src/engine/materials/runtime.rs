use super::compiler::{
    assemble_material_shader,
    try_compile_graph_to_wgsl_with_index,
    CompiledGraph,
};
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
use bevy::prelude::*;
use bevy::render::render_resource::{
    AsBindGroup, Extent3d, ShaderType, TextureDimension, TextureFormat, TextureUsages,
    TextureViewDescriptor, TextureViewDimension,
};

use bevy::shader::{Shader, ShaderRef};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::path::PathBuf;

const GRAPH_DYNAMIC_SHADER_HANDLE: Handle<Shader> =
    bevy::asset::uuid_handle!("b3a71d42-9c64-4a81-8e53-2d7f0a6c1b90");

const GRAPH_DYNAMIC_SHADER_PATH: &str =
    "monu_internal/materials/graph_dynamic.wesl";

// pub type GraphMaterial = ExtendedMaterial<StandardMaterial, GraphMaterialExt>;

#[derive(Clone, Copy, Debug, ShaderType, Reflect)]
pub struct InstanceUniforms {
    pub scalars: [Vec4; 8],
    pub vectors: [Vec4; 16],
    /// Индекс скомпилированной функции Material Graph в общем WGSL.
    pub graph_index: u32,
    pub layer_count: u32,
    /// 1 = читать высоту/нормаль/вырезы из текстуры террейна, 0 = обычный меш.
    pub use_gpu_heightmap: u32,
    pub _pad1: u32,
}

impl Default for InstanceUniforms {
    fn default() -> Self {
        Self {
            scalars: [Vec4::ZERO; 8],
            vectors: [Vec4::ONE; 16],
            graph_index: 0,
            layer_count: 1,
            use_gpu_heightmap: 0,
            _pad1: 0,
        }
    }
}

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
pub struct GraphMaterial {
    #[uniform(100)]
    pub uniforms: InstanceUniforms,
    #[texture(101, dimension = "2d_array")]
    #[sampler(102)]
    pub texture_array: Handle<Image>,
    /// R = height (м), G = normal.x, B = normal.z, A = hole_mask (0 или 1)
    #[texture(103, sample_type = "float", filterable = false)]
    pub terrain_height_tex: Handle<Image>,
    /// Веса 4 слоёв покраски [w0, w1, w2, w3]
    #[texture(104)]
    #[sampler(105)]
    pub terrain_splat_tex: Handle<Image>,
}

impl Material for GraphMaterial {
    fn vertex_shader() -> ShaderRef {
        GRAPH_DYNAMIC_SHADER_HANDLE.clone().into()
    }

    fn fragment_shader() -> ShaderRef {
        GRAPH_DYNAMIC_SHADER_HANDLE.clone().into()
    }
}

#[derive(Resource, Default)]
pub struct CompiledMaterialCache {
    pub compiled: HashMap<String, CompiledGraph>,
    /// Стабильное соответствие имени графа индексу функции в общем шейдере.
    pub graph_indices: HashMap<String, u32>,
    /// Следующий свободный индекс. Уже выданные индексы не переиспользуются.
    pub next_graph_index: u32,
    pub instance_handles: HashMap<String, Handle<GraphMaterial>>,

    // Последнее состояние текстурных слотов каждого Instance.
    pub instance_texture_slots: HashMap<String, Vec<LayerTextureSlot>>,

    // Уже созданные GPU Texture Array.
    pub instance_texture_handles: HashMap<String, Handle<Image>>,
}

struct TextureBuildJob {
    instance_name: String,
    slots: Vec<LayerTextureSlot>,
}

/// Результат подготовки текстур в фоновом потоке.
struct TextureBuildResult {
    instance_name: String,
    slots: Vec<LayerTextureSlot>,
    data: Vec<u8>,
    size: u32,
    count: u32,
}

/// Очередь фоновой обработки текстур.
///
/// В потоках хранятся только обычные Rust-данные.
/// Bevy Assets изменяются исключительно в ECS-системах.
#[derive(Resource, Default)]
pub struct TextureBuildQueue {
    completed: Arc<Mutex<Vec<TextureBuildResult>>>,
    pending: HashMap<String, Vec<LayerTextureSlot>>,
    sender: Option<std::sync::mpsc::Sender<TextureBuildJob>>,
}

pub struct UniversalMaterialPlugin;

impl Plugin for UniversalMaterialPlugin {
    fn build(&self, app: &mut App) {
        let initial_wgsl = try_compile_graph_to_wgsl_with_index(
            &MaterialGraphAsset::preset_openworld_triplanar(),
            0,
        )
            .expect("Failed to compile the built-in OpenWorld material graph")
            .wgsl_source;

        app.init_resource::<MaterialLibrary>()
            .init_resource::<CompiledMaterialCache>()
            .init_resource::<TextureBuildQueue>()
            .add_plugins(MaterialPlugin::<GraphMaterial>::default());

        // ShaderPlugin (в составе DefaultPlugins) регистрирует Assets<Shader>.
        // Используем стабильный UUID handle, чтобы обновлять один и тот же asset,
        // а не перезаписывать WGSL-файл на диске.
        {
            let mut shaders = app.world_mut().resource_mut::<Assets<Shader>>();

            shaders
                .insert(
                    GRAPH_DYNAMIC_SHADER_HANDLE.id(),
                    Shader::from_wesl(initial_wgsl, GRAPH_DYNAMIC_SHADER_PATH),
                )
                .expect("Failed to register Monu dynamic material shader");
        }

        app.add_systems(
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

fn update_dynamic_shader(
    shaders: &mut Assets<Shader>,
    source: String,
) {
    shaders
        .insert(
            GRAPH_DYNAMIC_SHADER_HANDLE.id(),
            Shader::from_wgsl(source, GRAPH_DYNAMIC_SHADER_PATH),
        )
        .expect("Failed to update Monu dynamic material shader");
}

fn init_default_material_library(mut lib: ResMut<MaterialLibrary>) {
    if !lib.graphs.is_empty() {
        return;
    }
    let g_pbr = MaterialGraphAsset::preset_default_pbr();
    let g_ow = MaterialGraphAsset::preset_openworld_triplanar();
    let g_terrain_solid = MaterialGraphAsset::preset_terrain_solid();

    lib.instances.insert(
        "MI_Terrain_Solid".into(),
        MaterialInstanceAsset {
            name: "MI_Terrain_Solid".into(),
            parent_graph: g_terrain_solid.name.clone(),
            scalar_overrides: HashMap::new(),
            vector_overrides: HashMap::new(),
            textures: Vec::new(),
        },
    );

    lib.instances.insert(
        "MI_DefaultPbr".into(),
        MaterialInstanceAsset {
            name: "MI_DefaultPbr".into(),
            parent_graph: g_pbr.name.clone(),
            scalar_overrides: HashMap::new(),
            vector_overrides: HashMap::new(),
            textures: vec![LayerTextureSlot {
                label: "BaseTex".into(),
                path: None,
                fallback_tint: [0.75, 0.75, 0.78],
            }],
        },
    );

    lib.instances.insert(
        "MI_OpenWorldLandscape".into(),
        MaterialInstanceAsset {
            name: "MI_OpenWorldLandscape".into(),
            parent_graph: g_ow.name.clone(),
            scalar_overrides: HashMap::new(),
            vector_overrides: HashMap::new(),
            textures: vec![
                LayerTextureSlot { label: "Grass".into(), path: None, fallback_tint: [0.30, 0.48, 0.22] },
                LayerTextureSlot { label: "Rock".into(), path: None, fallback_tint: [0.44, 0.42, 0.40] },
            ],
        },
    );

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

    lib.graphs.insert(g_pbr.name.clone(), g_pbr);
    lib.graphs.insert(g_ow.name.clone(), g_ow);
    lib.graphs.insert(g_terrain_solid.name.clone(), g_terrain_solid);
}

/// Загружает материалы активного проекта в библиотеку.
///
/// Встроенные материалы остаются резервной основой.
/// Материалы проекта могут переопределять встроенные с теми же именами.
fn sync_project_material_library(
    paths: Res<crate::engine::project::ProjectPaths>,
    mut library: ResMut<MaterialLibrary>,
    mut base_library: Local<Option<MaterialLibrary>>,
    mut last_project: Local<Option<PathBuf>>,
) {
    // Сохраняем встроенную библиотеку один раз.
    if base_library.is_none() {
        *base_library = Some(library.clone());
    }

    let project_path = paths.active.then(|| paths.root_dir.clone());

    if *last_project == project_path {
        return;
    }

    // При переключении сначала возвращаем встроенные материалы.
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

    let instances =
        match load_material_instance_directory(&paths.material_instances_dir) {
            Ok(instances) => instances,
            Err(error) => {
                warn!("Не удалось загрузить Material Instance проекта: {error}");
                *last_project = Some(project_path);
                return;
            }
        };

    // Проверяем графы и переопределяем одноимённые встроенные материалы.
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

    // Проверяем инстансы уже относительно объединённой библиотеки.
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
    let (sender, receiver) =
        std::sync::mpsc::channel::<TextureBuildJob>();

    let receiver = Arc::new(Mutex::new(receiver));

    const WORKER_COUNT: usize = 2;

    for worker_index in 0..WORKER_COUNT {
        let receiver = Arc::clone(&receiver);
        let completed = Arc::clone(&queue.completed);

        let result = std::thread::Builder::new()
            .name(format!("monu-texture-worker-{worker_index}"))
            .spawn(move || {
                loop {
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
                    let count = job.slots.len().clamp(2, 32) as u32;

                    let data = build_instance_texture_data(
                        &job.slots,
                        size,
                        count,
                    );

                    let result = TextureBuildResult {
                        instance_name: job.instance_name,
                        slots: job.slots,
                        data,
                        size,
                        count,
                    };

                    let Ok(mut completed) = completed.lock() else {
                        break;
                    };

                    completed.push(result);
                }
            });

        if let Err(error) = result {
            warn!(
                "Failed to start texture worker {}: {}",
                worker_index,
                error
            );
        }
    }

    queue.sender = Some(sender);
}

/// Проверяет, что результат фоновой сборки относится к актуальному набору слотов.
///
/// Worker может завершить старую задачу уже после того, как пользователь
/// изменил текстуры Material Instance. Такой результат нельзя устанавливать.
fn texture_result_is_current(
    pending_slots: &[LayerTextureSlot],
    current_instance_slots: &[LayerTextureSlot],
    result_slots: &[LayerTextureSlot],
) -> bool {
    pending_slots == result_slots && current_instance_slots == result_slots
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
        let Some(pending_slots) = queue.pending.get(&result.instance_name) else {
            continue;
        };

        let Some(instance) = lib.instances.get(&result.instance_name) else {
            // Удаляем только ту задачу, которая действительно завершилась.
            if pending_slots == &result.slots {
                queue.pending.remove(&result.instance_name);
            }
            continue;
        };

        // Игнорируем результат, если задача была заменена или Instance уже
        // ссылается на другой набор текстур. Не удаляем более новую задачу.
        if !texture_result_is_current(
            pending_slots,
            &instance.textures,
            &result.slots,
        ) {
            if pending_slots == &result.slots {
                queue.pending.remove(&result.instance_name);
            }
            continue;
        }

        let image_handle = create_texture_array_image(
            result.data,
            result.size,
            result.count,
            &mut images,
        );

        if let Some(material_handle) =
            cache.instance_handles.get(&result.instance_name)
        {
            if let Some(mut material) = materials.get_mut(material_handle) {
                material.texture_array = image_handle.clone();
            }
        }

        cache.instance_texture_slots.insert(
            result.instance_name.clone(),
            result.slots,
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
    // Графы компилируются первыми. При ошибке сохраняем предыдущую
    // рабочую версию шейдера и возвращаем граф в очередь.
    let mut dirty_g: Vec<String> = lib.dirty_graphs.drain(..).collect();
    dirty_g.sort();
    let mut failed_graphs = HashSet::new();
    let mut shader_changed = false;

    for g_name in &dirty_g {
        let Some(graph) = lib.graphs.get(g_name) else {
            warn!("Material graph '{}' is missing; compilation skipped", g_name);
            continue;
        };

        // Индекс уже скомпилированного графа не меняется при его обновлении.
        // Новый индекс резервируется только после успешной компиляции.
        let existing_index = cache.graph_indices.get(g_name).copied();
        let graph_index = existing_index.unwrap_or(cache.next_graph_index);

        if existing_index.is_none() && graph_index.checked_add(1).is_none() {
            warn!(
                "Material Graph index space is exhausted; '{}' was not compiled",
                g_name
            );
            lib.dirty_graphs.push(g_name.clone());
            failed_graphs.insert(g_name.clone());
            continue;
        }

        let compiled = match try_compile_graph_to_wgsl_with_index(graph, graph_index) {
            Ok(compiled) => compiled,
            Err(error) => {
                warn!(
                    "Failed to compile Material Graph '{}': {:?}",
                    g_name,
                    error
                );
                lib.dirty_graphs.push(g_name.clone());
                failed_graphs.insert(g_name.clone());
                continue;
            }
        };

        if existing_index.is_none() {
            cache.graph_indices.insert(g_name.clone(), graph_index);
            // checked_add was verified above.
            cache.next_graph_index = graph_index + 1;
        }

        cache.compiled.insert(g_name.clone(), compiled);
        shader_changed = true;

        let to_mark: Vec<String> = lib
            .instances
            .iter()
            .filter(|(inst_name, inst)| {
                inst.parent_graph == *g_name
                && !lib.dirty_instances.contains(inst_name)
            })
            .map(|(inst_name, _)| inst_name.clone())
            .collect();

        lib.dirty_instances.extend(to_mark);
    }

    // Bevy использует один fragment shader на весь тип MaterialExtension.
    // Поэтому объединяем все готовые функции графов в один WGSL-файл.
    // Ошибочно скомпилированные графы остаются в cache со своей прошлой
    // рабочей функцией и не ломают остальные материалы.
    if shader_changed {
        let mut graph_functions: Vec<(u32, String)> = cache
            .compiled
            .iter()
            .filter_map(|(name, compiled)| {
                cache
                .graph_indices
                .get(name)
                .map(|&index| (index, compiled.wgsl_function.clone()))
            })
            .collect();

        graph_functions.sort_by_key(|(index, _)| *index);
        let combined_wgsl = assemble_material_shader(&graph_functions);
        update_dynamic_shader(&mut shaders, combined_wgsl);
    }

    let dirty_i: Vec<String> = lib.dirty_instances.drain(..).collect();
    let mut retry_instances = Vec::new();
    let mut retry_graphs = Vec::new();

    for inst_name in dirty_i {
        let Some(inst) = lib.instances.get(&inst_name) else {
            continue;
        };

        // Нельзя обновлять Instance через старый граф, если новая
        // версия родительского графа не прошла компиляцию.
        if failed_graphs.contains(&inst.parent_graph) {
            retry_instances.push(inst_name);
            continue;
        }

        let Some(graph) = lib.graphs.get(&inst.parent_graph) else {
            warn!(
                "Parent Material Graph '{}' for Instance '{}' is missing",
                inst.parent_graph,
                inst_name
            );
            continue;
        };

        let Some(compiled) = cache.compiled.get(&inst.parent_graph) else {
            // Например, граф ещё не был скомпилирован после загрузки.
            // Возвращаем и Instance, и граф в очередь.
            retry_graphs.push(inst.parent_graph.clone());
            retry_instances.push(inst_name);
            continue;
        };

        let Some(&graph_index) = cache.graph_indices.get(&inst.parent_graph) else {
            retry_graphs.push(inst.parent_graph.clone());
            retry_instances.push(inst_name);
            continue;
        };
        
        let resolved = match resolve_material_instance(inst, graph) {
            Ok(parameters) => parameters,
            Err(diagnostics) => {
                for diagnostic in diagnostics {
                    warn!(
                        "Invalid Material Instance '{}': {}",
                        inst_name,
                        diagnostic.message
                    );
                }

                continue;
            }
        };

        let uniforms = build_instance_uniforms(
            inst,
            compiled,
            &resolved,
            graph_index,
        );

        let texture_changed = cache
            .instance_texture_slots
            .get(&inst_name)
            .map_or(true, |cached| cached != &inst.textures);

        let tex_array = if texture_changed {
            // Не запускаем повторную задачу для тех же слотов.
            let already_pending = queue
                .pending
                .get(&inst_name)
                .is_some_and(|pending| pending == &inst.textures);

            if !already_pending {
                let slots = inst.textures.clone();
                let instance_name = inst_name.clone();

                queue.pending.insert(
                    instance_name.clone(),
                    slots.clone(),
                );

                let job = TextureBuildJob {
                    instance_name: instance_name.clone(),
                    slots: slots.clone(),
                };

                let send_result = queue
                    .sender
                    .as_ref()
                    .map(|sender| sender.send(job));

                match send_result {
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

            // Пока новая Texture Array готовится,
            // оставляем предыдущую текстуру.
            if let Some(handle) = cache
                .instance_texture_handles
                .get(&inst_name)
            {
                handle.clone()
            } else {
                // При первом создании материала используем
                // временную текстуру.
                let handle = build_placeholder_texture_array(
                    &inst.textures,
                    &mut images,
                );

                cache.instance_texture_handles.insert(
                    inst_name.clone(),
                    handle.clone(),
                );

                handle
            }
        } else if let Some(handle) = cache
            .instance_texture_handles
            .get(&inst_name)
        {
            handle.clone()
        } else {
            let handle = build_placeholder_texture_array(
                &inst.textures,
                &mut images,
            );

            cache.instance_texture_handles.insert(
                inst_name.clone(),
                handle.clone(),
            );

            handle
        };

        /*
        let mat_data = ExtendedMaterial {
            base: StandardMaterial {
                base_color: Color::WHITE,
                perceptual_roughness: 0.85,
                reflectance: 0.12,
                ..default()
            },
            extension: GraphMaterialExt {
                uniforms,
                texture_array: tex_array,
            },
        };
        */
        let (default_h_tex, default_s_tex) = build_default_terrain_textures(&mut images);
        let mat_data = GraphMaterial {
            uniforms,
            texture_array: tex_array,
            terrain_height_tex: default_h_tex,
            terrain_splat_tex: default_s_tex,
        };

        if let Some(existing_mat) = cache.instance_handles.get(&inst_name) {
            let _ = materials.insert(existing_mat.id(), mat_data);
        } else {
            let h = materials.add(mat_data);
            cache.instance_handles.insert(inst_name, h);
        }
    }

    // Не теряем Instance, которые ожидали успешной компиляции графа.
    lib.dirty_graphs.extend(retry_graphs);
    lib.dirty_instances.extend(retry_instances);
}

fn apply_assigned_materials(
    mut commands: Commands,
    cache: Res<CompiledMaterialCache>,
    q: Query<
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
    for (
        entity,
        assigned,
         _standard_material,
         graph_material
    ) in &q {
        let Some(material_handle) =
            cache.instance_handles.get(&assigned.instance_name)
            else {
                continue;
            };

        // Не создаём лишние изменения ECS каждый кадр.
        if graph_material.is_some_and(|current| current.0 == *material_handle) {
            continue;
        }

        commands
            .entity(entity)
            .remove::<MeshMaterial3d<StandardMaterial>>()
            .insert(MeshMaterial3d(material_handle.clone()));
    }
}

fn build_instance_uniforms(
    inst: &MaterialInstanceAsset,
    compiled: &CompiledGraph,
    resolved: &ResolvedMaterialParameters,
    graph_index: u32,
) -> InstanceUniforms {
    let mut uniforms = InstanceUniforms {
        graph_index,
        layer_count: inst.textures.len().clamp(1, 32) as u32,
        ..default()
    };

    // Scalar parameters.
    for (name, &slot) in &compiled.scalar_slots {
        let Some(&value) = resolved.scalars.get(name) else {
            continue;
        };

        if slot < 32 {
            uniforms.scalars[slot / 4][slot % 4] = value;
        }
    }

    // Vector parameters.
    for (name, &slot) in &compiled.vector_slots {
        let Some(value) = resolved.vectors.get(name) else {
            continue;
        };

        if slot < 16 {
            uniforms.vectors[slot] = Vec4::new(
                value[0],
                value[1],
                value[2],
                1.0,
            );
        }
    }

    uniforms
}

/// Создаёт дешёвую временную Texture Array.
/// Настоящие текстуры будут установлены после фоновой обработки.
fn build_placeholder_texture_array(
    slots: &[LayerTextureSlot],
    images: &mut Assets<Image>,
) -> Handle<Image> {
    let count = slots.len().clamp(2, 32) as u32;

    let fallback_tint = [0.7, 0.7, 0.7];
    let mut data = Vec::with_capacity((count * 4) as usize);

    for index in 0..count as usize {
        let tint = slots
            .get(index)
            .map(|slot| slot.fallback_tint)
            .unwrap_or(fallback_tint);

        data.push((tint[0].clamp(0.0, 1.0) * 255.0) as u8);
        data.push((tint[1].clamp(0.0, 1.0) * 255.0) as u8);
        data.push((tint[2].clamp(0.0, 1.0) * 255.0) as u8);
        data.push(255);
    }

    create_texture_array_image(
        data,
        1,
        count,
        images,
    )
}

fn create_texture_array_image(
    data: Vec<u8>,
    size: u32,
    count: u32,
    images: &mut Assets<Image>,
) -> Handle<Image> {
    let mut img = Image::new(
        Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: count,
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

    images.add(img)
}

/// Подготавливает пиксели Texture Array.
///
/// Функция не обращается к Bevy Assets и может выполняться
/// в отдельном рабочем потоке.
fn build_instance_texture_data(
    slots: &[LayerTextureSlot],
    size: u32,
    count: u32,
) -> Vec<u8> {
    let mut data = Vec::with_capacity(
        (size * size * 4 * count) as usize,
    );

    let fallback = LayerTextureSlot {
        label: "Fallback".into(),
        path: None,
        fallback_tint: [0.7, 0.7, 0.7],
    };

    for idx in 0..count as usize {
        let slot = slots.get(idx).unwrap_or(&fallback);

        let tile = slot
            .path
            .as_ref()
            .and_then(|path| image::open(path).ok())
            .map(|img| {
                // fallback_tint используется только если исходная текстура
                // недоступна. Загруженный albedo нельзя неожиданно затемнять
                // или перекрашивать этим fallback-значением.
                img.resize_exact(
                    size,
                    size,
                    image::imageops::FilterType::Triangle,
                )
                .to_rgba8()
                .into_raw()
            })
            .unwrap_or_else(|| {
                let mut buf = vec![
                    0u8;
                    (size * size * 4) as usize
                ];

                for y in 0..size {
                    for x in 0..size {
                        let fx =
                            (x as f32 / size as f32)
                            * std::f32::consts::TAU;

                        let fy =
                            (y as f32 / size as f32)
                            * std::f32::consts::TAU;

                        let m = (
                            1.0
                            + (
                                (fx * 4.0 + idx as f32).sin()
                                * (fy * 4.0).cos()
                            ) * 0.08
                        ).clamp(0.8, 1.2);

                        let i = ((y * size + x) * 4) as usize;

                        buf[i] = (
                            slot.fallback_tint[0] * m * 255.0
                        ).clamp(0.0, 255.0) as u8;

                        buf[i + 1] = (
                            slot.fallback_tint[1] * m * 255.0
                        ).clamp(0.0, 255.0) as u8;

                        buf[i + 2] = (
                            slot.fallback_tint[2] * m * 255.0
                        ).clamp(0.0, 255.0) as u8;

                        buf[i + 3] = 255;
                    }
                }

                buf
            });

        data.extend_from_slice(&tile);
    }

    data
}


fn build_default_terrain_textures(images: &mut Assets<Image>) -> (Handle<Image>, Handle<Image>) {
    let mut h_bytes = Vec::with_capacity(16);
    for v in [0.0f32, 0.0f32, 0.0f32, 0.0f32] {
        h_bytes.extend_from_slice(&v.to_le_bytes());
    }
    let mut h_img = Image::new(
        Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
        TextureDimension::D2,
        h_bytes,
        TextureFormat::Rgba32Float,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );
    h_img.texture_descriptor.usage |= TextureUsages::TEXTURE_BINDING;

    let mut s_img = Image::new(
        Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
        TextureDimension::D2,
        vec![255, 0, 0, 0],
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );
    s_img.texture_descriptor.usage |= TextureUsages::TEXTURE_BINDING;

    (images.add(h_img), images.add(s_img))
}


#[cfg(test)]
#[path = "runtime_tests.rs"]
mod runtime_tests;
