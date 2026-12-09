
use bevy::camera::{
    visibility::RenderLayers,
    RenderTarget,
};
use bevy::prelude::*;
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
    /// Текстура, в которую рендерится Preview.
    pub target: Handle<Image>,
    /// Камера предпросмотра.
    pub camera: Entity,
    /// Освещение предпросмотра.
    pub light: Entity,
    /// Размер текстуры.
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
    cameras: Query<(Entity, &Name, &Camera, Option<&RenderTarget>)>,
    preview: Query<Entity, With<EditorPreviewCamera>>,
) {
    for (entity, name, camera, target) in &cameras {
        info!(
            "CAMERA: {:?}, {}, active: {}, order: {}, target: {:?}",
            entity,
            name,
            camera.is_active,
            camera.order,
            target
        );
    }

    for entity in &preview {
        info!("PREVIEW MARKER EXISTS: {:?}", entity);
    }
}

fn setup_preview(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
) {
    let resolution = UVec2::new(1024, 768);

    let image = Image::new_target_texture(
        resolution.x,
        resolution.y,
        TextureFormat::Rgba8UnormSrgb,
        None,
    );

    let target = images.add(image);
    let preview_layer = RenderLayers::layer(PREVIEW_RENDER_LAYER);

    let camera = Entity::PLACEHOLDER;
   /* let camera = commands
        .spawn((
            Name::new("Editor Preview Camera"),
            EditorPreviewCamera,
            monu_engine::world::TransientEditorEntity,
            Camera3d::default(),
            Transform::from_xyz(3.0, 3.0, 5.0)
            .looking_at(Vec3::ZERO, Vec3::Y),
            preview_layer,
        ))
        .insert(Camera {
            is_active: false,
            order: 1,
            ..default()
        })
        .insert(RenderTarget::Image(target.clone().into()))
        .id();*/
    
    commands.insert_resource(PreviewManager {
        target,
        camera,
        light: Entity::PLACEHOLDER,
        resolution,
    });

    info!("Editor Preview Camera initialized.");
    info!("Preview camera entity: {:?}", camera);
}

