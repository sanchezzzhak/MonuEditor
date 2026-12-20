use bevy::prelude::*;
use crate::engine::assets::AssetId;
use crate::engine::prefab::{PrefabDocument, PrefabEntityKind};
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use bevy::camera::{visibility::RenderLayers, RenderTarget};
use bevy::render::render_resource::TextureFormat;

/// Слой, зарезервированный для объектов предпросмотра.
pub const PREVIEW_RENDER_LAYER: usize = 31;

/// Маркер временной сущности Preview.
#[derive(Component)]
pub struct EditorPreviewEntity;

/// Маркер камеры Preview.
#[derive(Component)]
pub struct EditorPreviewCamera;

/// Маркер источника освещения Preview.
#[derive(Component)]
pub struct EditorPreviewLight;

/// Центральное состояние системы предпросмотра.
#[derive(Resource)]
pub struct PreviewManager {
    pub camera: Entity,
    pub light: Entity,
    pub resolution: UVec2,
    pub image: Handle<Image>,
    pub preview_root: Option<Entity>,
    pub preview_key: Option<(AssetId, u64)>,
}

pub struct EditorPreviewPlugin;

impl Plugin for EditorPreviewPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup_preview)
            .add_systems(Update, debug_editor_cameras);
    }
}

fn debug_editor_cameras(
    cameras: Query<
    (Entity, &Name, &Camera, Option<&RenderTarget>),
    Added<Camera>,
    >,
) {
    for (entity, name, camera, target) in &cameras {
        info!(
            "CAMERA: {:?}, {}, active: {}, order: {}, target: {:?}",
            entity, name, camera.is_active, camera.order, target
        );
    }
}

fn setup_preview(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
) {
    let resolution = UVec2::new(1024, 768);
    let preview_layer = RenderLayers::layer(PREVIEW_RENDER_LAYER);

    // Текстура, в которую будет рендериться Prefab.
    let image = images.add(Image::new_target_texture(
        resolution.x,
        resolution.y,
        TextureFormat::Rgba8UnormSrgb,
        None,
    ));

    // Камера встроенного Preview.
    let camera = commands
        .spawn((
            Name::new("Editor Preview Camera"),
            EditorPreviewCamera,
            crate::engine::world::TransientEditorEntity,
            Camera3d::default(),
            Camera {
                is_active: true,
                order: 0,
                ..default()
            },
            RenderTarget::Image(image.clone().into()),
            Transform::from_xyz(3.0, 3.0, 5.0)
            .looking_at(Vec3::ZERO, Vec3::Y),
            preview_layer.clone(),
        ))
        .id();

    // Освещение Preview.
    let light = commands
        .spawn((
            Name::new("Preview Light"),
            EditorPreviewLight,
            crate::engine::world::TransientEditorEntity,
            DirectionalLight::default(),
            Transform::from_rotation(
                Quat::from_euler(
                    EulerRot::XYZ,
                    -0.7,
                    -0.7,
                    0.0,
                ),
            ),
            preview_layer,
        ))
        .id();

    commands.insert_resource(PreviewManager {
        camera,
        light,
        resolution,
        image,
        preview_root: None,
        preview_key: None,
    });

    info!("Встроенный Preview инициализирован.");
}

/// Обновляет содержимое окна Preview по открытому Prefab.

/// Обновляет содержимое окна Preview по открытому Prefab.
pub fn sync_prefab_preview(
    world: &mut World,
    opened: Option<(AssetId, &PrefabDocument)>,
) {
    let new_key = opened.map(|(asset_id, document)| {
        let serialized = ron::ser::to_string(document).unwrap_or_default();

        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        serialized.hash(&mut hasher);

        (asset_id, hasher.finish())
    });

    let (old_root, layer) = {
        let mut manager = world.resource_mut::<PreviewManager>();

        if manager.preview_key == new_key {
            return;
        }

        let old_root = manager.preview_root.take();
        manager.preview_key = new_key;

        (old_root, RenderLayers::layer(PREVIEW_RENDER_LAYER))
    };

    // Удаляем предыдущую сборку Preview.
    if let Some(root) = old_root {
        world.despawn(root);
    }

    let Some((root_asset_id, document)) = opened else {
        return;
    };

    let material = world
        .resource_mut::<Assets<StandardMaterial>>()
        .add(StandardMaterial {
            base_color: Color::srgb(0.2, 0.5, 0.9),
            ..default()
        });

    // Запоминаем Prefab в текущей цепочке рекурсии.
    let mut prefab_stack = HashSet::new();
    prefab_stack.insert(root_asset_id);

    let root = spawn_prefab_preview_document(
        world,
        document,
        None,
        &layer,
        &material,
        &mut prefab_stack,
    );

    world.resource_mut::<PreviewManager>().preview_root = root;
}

/// Создаёт дерево Preview из PrefabDocument.
///
/// external_parent используется для подключения корня вложенного Prefab
/// к Entity, в которой находится ссылка NestedPrefab.
fn spawn_prefab_preview_document(
    world: &mut World,
    document: &PrefabDocument,
    external_parent: Option<Entity>,
    layer: &RenderLayers,
    material: &Handle<StandardMaterial>,
    prefab_stack: &mut HashSet<AssetId>,
) -> Option<Entity> {
    let mut spawned = HashMap::new();
    let mut parents = Vec::new();
    let mut nested_prefabs = Vec::new();

    // Создаём Entity текущего Prefab.
    for item in &document.entities {
        let transform = Transform {
            translation: Vec3::from_array(item.transform.translation),
            rotation: Quat::from_array(item.transform.rotation),
            scale: Vec3::from_array(item.transform.scale),
        };

        let mesh_handle = match &item.kind {
            PrefabEntityKind::Cube { size } => {
                Some(
                    world
                    .resource_mut::<Assets<Mesh>>()
                    .add(Cuboid::new(size[0], size[1], size[2])),
                )
            }
            PrefabEntityKind::Plane { size } => {
                Some(
                    world
                    .resource_mut::<Assets<Mesh>>()
                    .add(Plane3d::default().mesh().size(*size, *size)),
                )
            }
            PrefabEntityKind::Empty
                | PrefabEntityKind::GltfMesh { .. }
                | PrefabEntityKind::NestedPrefab { .. } => None,
        };

        // Загружаем GLB до создания Entity.
        let gltf_scene = if let PrefabEntityKind::GltfMesh {
            asset_id,
            scene_index,
        } = &item.kind
        {
            let path = {
                let paths =
                    world.get_resource::<crate::engine::project::ProjectPaths>();
                let registry =
                    world.get_resource::<crate::engine::assets::AssetRegistry>();

                match (paths, registry) {
                    (Some(paths), Some(registry)) if paths.active => {
                        registry.resolve(&paths.content_dir, *asset_id)
                    }
                    _ => None,
                }
            };

            path.map(|path| {
                let handle = world
                    .resource::<AssetServer>()
                    .load_builder()
                    .override_unapproved()
                    .load(
                        bevy::gltf::GltfAssetLabel::Scene(*scene_index)
                        .from_asset(path),
                    );

                (*asset_id, *scene_index, handle)
            })
        } else {
            None
        };

        if matches!(&item.kind, PrefabEntityKind::GltfMesh { .. })
            && gltf_scene.is_none()
        {
            warn!("Не удалось загрузить GLB для Preview: {}", item.name);
        }

        let entity = world
            .spawn((
                Name::new(format!("Preview: {}", item.name)),
                crate::editor::preview::EditorPreviewEntity,
                crate::engine::world::TransientEditorEntity,
                transform,
                Visibility::Visible,
                layer.clone(),
            ))
            .id();

        if let Some(mesh) = mesh_handle {
            world.entity_mut(entity).insert((
                Mesh3d(mesh),
                MeshMaterial3d(material.clone()),
            ));
        }

        if let Some((asset_id, scene_index, scene_handle)) = gltf_scene {
            world.entity_mut(entity).insert((
                crate::engine::project::GltfAssetTag {
                    asset_id,
                    scene_index,
                },
                bevy::prelude::WorldAssetRoot(scene_handle),
            ));
        }

        if let PrefabEntityKind::NestedPrefab { asset_id } = &item.kind {
            nested_prefabs.push((entity, *asset_id, item.name.clone()));
        }

        spawned.insert(item.local_id, entity);
        parents.push((entity, item.parent));
    }

    // Восстанавливаем иерархию внутри текущего Prefab.
    for (entity, parent_id) in parents {
        if let Some(parent_id) = parent_id {
            if let Some(parent) = spawned.get(&parent_id) {
                world.entity_mut(entity).insert(ChildOf(*parent));
            }
        } else if let Some(external_parent) = external_parent {
            // Корень вложенного Prefab становится дочерним
            // объектом точки NestedPrefab.
            world
                .entity_mut(entity)
                .insert(ChildOf(external_parent));
        }
    }

    let root = document
        .entities
        .iter()
        .find(|item| item.parent.is_none())
        .and_then(|item| spawned.get(&item.local_id))
        .copied();

    // Рекурсивно загружаем вложенные Prefab.
    for (attachment, asset_id, name) in nested_prefabs {
        if prefab_stack.contains(&asset_id) {
            warn!(
                "Циклическая вложенность Prefab '{}' ({:?}) пропущена",
                name,
                asset_id
            );
            continue;
        }

        // Загружаем документ до следующего изменения World.
        let nested_document = {
            let storage =
                world.get_resource::<crate::engine::assets::AssetStorage>();
            let registry =
                world.get_resource::<crate::engine::assets::AssetRegistry>();

            match (storage, registry) {
                (Some(storage), Some(registry)) => {
                    Some(crate::engine::prefab::PrefabDocument::load_asset(
                        storage,
                        registry,
                        asset_id,
                    ))
                }
                _ => None,
            }
        };

        let Some(nested_document) = nested_document else {
            warn!(
                "Asset Storage или Asset Registry недоступен для Nested Prefab '{}'",
                name
            );
            continue;
        };

        match nested_document {
            Ok(nested_document) => {
                prefab_stack.insert(asset_id);

                spawn_prefab_preview_document(
                    world,
                    &nested_document,
                    Some(attachment),
                    layer,
                    material,
                    prefab_stack,
                );

                prefab_stack.remove(&asset_id);
            }
            Err(error) => {
                warn!(
                    "Не удалось загрузить Nested Prefab '{}': {}",
                    name,
                    error
                );
            }
        }
    }

    root
}

