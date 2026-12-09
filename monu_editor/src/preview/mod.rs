use bevy::prelude::*;
use monu_engine::assets::AssetId;
use monu_engine::prefab::{PrefabDocument, PrefabEntityKind};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use bevy::camera::{visibility::RenderLayers, RenderTarget};
use bevy::window::WindowRef;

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
    pub window: Entity,
    pub camera: Entity,
    pub light: Entity,
    pub resolution: UVec2,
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

fn setup_preview(mut commands: Commands) {
    let resolution = UVec2::new(1024, 768);
    let preview_layer = RenderLayers::layer(PREVIEW_RENDER_LAYER);

    // Отдельное окно Preview.
    let window = commands
        .spawn(Window {
            title: "Monu Preview".into(),
            resolution: (resolution.x, resolution.y).into(),
            ..default()
        })
        .id();

    // Камера находится вне BigSpace и основной иерархии.
    let camera = commands
        .spawn((
            Name::new("Editor Preview Camera"),
            EditorPreviewCamera,
            monu_engine::world::TransientEditorEntity,
            Camera3d::default(),
            Camera {
                is_active: true,
                order: 0,
                ..default()
            },
            RenderTarget::Window(WindowRef::Entity(window)),
            Transform::from_xyz(3.0, 3.0, 5.0)
            .looking_at(Vec3::ZERO, Vec3::Y),
            preview_layer.clone(),
        ))
        .id();

    // Тестовый источник света.
    let light = commands
        .spawn((
            Name::new("Preview Light"),
            EditorPreviewLight,
            monu_engine::world::TransientEditorEntity,
            DirectionalLight::default(),
            Transform::from_rotation(
                Quat::from_euler(
                    EulerRot::XYZ,
                    -0.7,
                    -0.7,
                    0.0,
                ),
            ),
            preview_layer.clone(),
        ))
        .id();

    commands.insert_resource(PreviewManager {
        window,
        camera,
        light,
        resolution,
        preview_root: None,
        preview_key: None,
    });

    info!("Monu Preview window initialized.");
}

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

    let (old_root, layer, should_update) = {
        let mut manager = world.resource_mut::<PreviewManager>();

        if manager.preview_key == new_key {
            return;
        }

        let old_root = manager.preview_root.take();
        manager.preview_key = new_key;

        (
            old_root,
            RenderLayers::layer(PREVIEW_RENDER_LAYER),
            true,
        )
    };

    if !should_update {
        return;
    }

    // Удаляем предыдущую сборку Preview.
    if let Some(root) = old_root {
        world.despawn(root);
    }

    let Some((_, document)) = opened else {
        return;
    };

    let material = world.resource_mut::<Assets<StandardMaterial>>()
        .add(StandardMaterial {
            base_color: Color::srgb(0.2, 0.5, 0.9),
            ..default()
        });

    let mut spawned = HashMap::new();
    let mut parents = Vec::new();

    // Создаём временные сущности Preview.
    for item in &document.entities {
        let transform = Transform {
            translation: Vec3::from_array(item.transform.translation),
            rotation: Quat::from_array(item.transform.rotation),
            scale: Vec3::from_array(item.transform.scale),
        };

        // Создаём Mesh до получения EntityCommands,
        // чтобы не пересекались изменяемые заимствования World.
        let mesh_handle = match &item.kind {
            PrefabEntityKind::Cube { size } => {
                Some(
                    world.resource_mut::<Assets<Mesh>>()
                    .add(Cuboid::new(size[0], size[1], size[2]))
                )
            }
            PrefabEntityKind::Plane { size } => {
                Some(
                    world.resource_mut::<Assets<Mesh>>()
                    .add(Plane3d::default().mesh().size(*size, *size))
                )
            }
            PrefabEntityKind::Empty => None,
            PrefabEntityKind::GltfMesh { .. } => {
                warn!("GLB Preview пока не подключён: {}", item.name);
                None
            }
            PrefabEntityKind::NestedPrefab { .. } => {
                warn!("Nested Prefab Preview пока не подключён: {}", item.name);
                None
            }
        };

        // Загружаем GLB-сцену до создания Entity,
        // чтобы не удерживать mutable borrow от world.spawn().
        let gltf_scene = if let PrefabEntityKind::GltfMesh {
            asset_id,
            scene_index,
        } = &item.kind
        {
            let path = {
                let paths = world.get_resource::<monu_engine::project::ProjectPaths>();
                let registry = world.get_resource::<monu_engine::assets::AssetRegistry>();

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

        let mut entity_commands = world.spawn((
            Name::new(format!("Preview: {}", item.name)),
            crate::preview::EditorPreviewEntity,
            monu_engine::world::TransientEditorEntity,
            transform,
            Visibility::Visible,
            layer.clone(),
        ));

        if let Some(mesh) = mesh_handle {
            entity_commands.insert((
                Mesh3d(mesh),
                MeshMaterial3d(material.clone()),
            ));
        }

        if let Some((asset_id, scene_index, scene_handle)) = gltf_scene {
            entity_commands.insert((
                monu_engine::project::GltfAssetTag {
                    asset_id,
                    scene_index,
                },
                bevy::prelude::WorldAssetRoot(scene_handle),
            ));
        }

        let entity = entity_commands.id();

        spawned.insert(item.local_id, entity);
        parents.push((entity, item.parent));
    }

    // Восстанавливаем иерархию Prefab.
    for (entity, parent_id) in parents {
        if let Some(parent_id) = parent_id {
            if let Some(parent) = spawned.get(&parent_id) {
                world.entity_mut(entity).insert(ChildOf(*parent));
            }
        }
    }

    let root = document.entities
        .iter()
        .find(|item| item.parent.is_none())
        .and_then(|item| spawned.get(&item.local_id))
        .copied();

    world.resource_mut::<PreviewManager>().preview_root = root;
}
