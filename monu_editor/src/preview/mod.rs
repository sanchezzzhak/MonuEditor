use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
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
}

impl PreviewManager {
    pub fn target(&self) -> &Handle<Image> {
        &self.target
    }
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
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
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
            preview_layer,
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
            preview_layer,
        ))
        .id();

    // Временный тестовый куб.
    commands.spawn((
        Name::new("Preview Test Cube"),
        EditorPreviewEntity,
        monu_engine::world::TransientEditorEntity,
        Mesh3d(meshes.add(Cuboid::new(1.0, 1.0, 1.0))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgb(0.2, 0.5, 0.9),
            ..default()
        })),
        Transform::default(),
        preview_layer,
    ));

    commands.insert_resource(PreviewManager {
        window,
        camera,
        light,
        resolution,
    });

    info!("Monu Preview window initialized.");
}

