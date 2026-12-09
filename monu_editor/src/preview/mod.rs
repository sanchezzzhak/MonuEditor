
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
        app.add_systems(Startup, setup_preview);
    }
}

fn setup_preview(
    mut images: ResMut<Assets<Image>>,
) {
    let resolution = UVec2::new(1024, 768);

    let image = Image::new_target_texture(
        resolution.x,
        resolution.y,
        TextureFormat::Rgba8UnormSrgb,
        None,
    );

    let _target = images.add(image);

    info!("Preview Render Target создан.");
}

fn setup_preview1(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
) {
    let resolution = UVec2::new(1024, 768);

    // Создаём отдельную текстуру для камеры Preview.
    let image = Image::new_target_texture(
        resolution.x,
        resolution.y,
        TextureFormat::Rgba8UnormSrgb,
        None,
    );

    let target = images.add(image);
    let preview_layer = RenderLayers::layer(PREVIEW_RENDER_LAYER);

    // Камера изначально выключена, пока Preview не открыт.
    let camera = commands.spawn((
        Name::new("Editor Preview Camera"),
        EditorPreviewCamera,
        monu_engine::world::TransientEditorEntity,
        Camera3d::default(),
        Camera {
            is_active: false,
            order: -10,
            ..default()
        },
        RenderTarget::Image(target.clone().into()),
        Transform::from_xyz(3.0, 3.0, 5.0)
        .looking_at(Vec3::ZERO, Vec3::Y),
        preview_layer.clone(),
    )).id();

    // Собственное освещение Preview.
    let light = commands.spawn((
        Name::new("Editor Preview Light"),
        EditorPreviewLight,
        monu_engine::world::TransientEditorEntity,
        DirectionalLight {
            illuminance: 12000.0,
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_rotation(
            Quat::from_euler(
                EulerRot::YXZ,
                -0.7,
                -0.5,
                0.0,
            )
        ),
        preview_layer,
    )).id();

    commands.insert_resource(PreviewManager {
        target,
        camera,
        light,
        resolution,
    });

    info!("Editor Preview Core initialized.");
}
