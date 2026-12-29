
use bevy::camera::{visibility::RenderLayers, RenderTarget};
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;

use crate::engine::materials::{
    CompiledMaterialCache,
    GraphMaterial,
    MaterialLibrary,
};

const MATERIAL_PREVIEW_LAYER: usize = 30;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PreviewMeshShape {
    #[default]
    Sphere,
    Cube,
    Plane,
}

#[derive(Resource)]
pub struct MaterialPreviewState {
    pub image: Handle<Image>,
    pub resolution: UVec2,
    pub shape: PreviewMeshShape,
    sphere_mesh: Handle<Mesh>,
    cube_mesh: Handle<Mesh>,
    plane_mesh: Handle<Mesh>,
    active_shape: PreviewMeshShape,
    sphere: Entity,
    ground: Entity,
    current_instance: Option<String>,
    current_material: Option<Handle<GraphMaterial>>,
}


pub struct MaterialPreviewPlugin;

impl Plugin for MaterialPreviewPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup_material_preview)
            .add_systems(PostUpdate, sync_material_preview);
    }
}

fn setup_material_preview(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let resolution = UVec2::new(768, 512);
    let render_layer = RenderLayers::layer(MATERIAL_PREVIEW_LAYER);

    let image = images.add(Image::new_target_texture(
        resolution.x,
        resolution.y,
        TextureFormat::Rgba8UnormSrgb,
        None,
    ));

    commands.spawn((
        Name::new("Material Preview Camera"),
        crate::engine::world::TransientEditorEntity,
        Camera3d::default(),
        Camera {
            is_active: true,
            order: 10,
            ..default()
        },
        RenderTarget::Image(image.clone().into()),
        Transform::from_xyz(2.8, 2.0, 3.8)
        .looking_at(Vec3::new(0.0, 0.55, 0.0), Vec3::Y),
        render_layer.clone(),
    ));

    // Key Light — основной источник света.
    commands.spawn((
        Name::new("Material Preview Key Light"),
        crate::engine::world::TransientEditorEntity,
        DirectionalLight {
            color: Color::srgb(1.0, 0.96, 0.90),
            illuminance: 10000.0,
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_rotation(
            Quat::from_euler(EulerRot::XYZ, -0.75, -0.65, 0.0),
        ),
        render_layer.clone(),
    ));

    // Fill Light — подсвечивает теневую сторону материала.
    commands.spawn((
        Name::new("Material Preview Fill Light"),
        crate::engine::world::TransientEditorEntity,
        DirectionalLight {
            color: Color::srgb(0.78, 0.86, 1.0),
            illuminance: 3500.0,
            shadow_maps_enabled: false,
            ..default()
        },
        Transform::from_rotation(
            Quat::from_euler(EulerRot::XYZ, -0.35, 1.15, 0.0),
        ),
        render_layer.clone(),
    ));

    // Rim Light — подчёркивает силуэт и форму объекта.
    commands.spawn((
        Name::new("Material Preview Rim Light"),
        crate::engine::world::TransientEditorEntity,
        DirectionalLight {
            color: Color::srgb(1.0, 0.88, 0.72),
            illuminance: 5000.0,
            shadow_maps_enabled: false,
            ..default()
        },
        Transform::from_rotation(
            Quat::from_euler(EulerRot::XYZ, -0.9, 2.5, 0.0),
        ),
        render_layer.clone(),
    ));

    let sphere_mesh = meshes.add(Sphere::new(0.78).mesh().uv(48, 32));
    let cube_mesh = meshes.add(Cuboid::new(1.25, 1.25, 1.25));
    let plane_mesh = meshes.add(Plane3d::default().mesh().size(2.4, 2.4).subdivisions(32));
    let ground_mesh = meshes.add(Plane3d::default().mesh().size(2.8, 2.8));

    let sphere = commands
        .spawn((
            Name::new("Material Preview Mesh"),
            crate::engine::world::TransientEditorEntity,
            Mesh3d(sphere_mesh.clone()),
            Transform::from_xyz(0.0, 0.78, 0.0),
            render_layer.clone(),
        ))
        .id();

    let ground = commands
        .spawn((
            Name::new("Material Preview Ground"),
            crate::engine::world::TransientEditorEntity,
            Mesh3d(ground_mesh),
            Transform::from_xyz(0.0, -0.015, 0.0),
            render_layer,
        ))
        .id();

    commands.insert_resource(MaterialPreviewState {
        image,
        resolution,
        shape: PreviewMeshShape::Sphere,
        sphere_mesh,
        cube_mesh,
        plane_mesh,
        active_shape: PreviewMeshShape::Sphere,
        sphere,
        ground,
        current_instance: None,
        current_material: None,
    });

    info!("Material Preview renderer initialized.");
}

fn sync_material_preview(
    mut commands: Commands,
    library: Res<MaterialLibrary>,
    cache: Res<CompiledMaterialCache>,
    mut preview: ResMut<MaterialPreviewState>,
) {
    if preview.shape != preview.active_shape {
        let next_mesh = match preview.shape {
            PreviewMeshShape::Sphere => preview.sphere_mesh.clone(),
            PreviewMeshShape::Cube => preview.cube_mesh.clone(),
            PreviewMeshShape::Plane => preview.plane_mesh.clone(),
        };
        let next_y = match preview.shape {
            PreviewMeshShape::Sphere => 0.78,
            PreviewMeshShape::Cube => 0.65,
            PreviewMeshShape::Plane => 0.02,
        };
        commands
            .entity(preview.sphere)
            .insert((Mesh3d(next_mesh), Transform::from_xyz(0.0, next_y, 0.0)));
        commands.entity(preview.ground).insert(if preview.shape == PreviewMeshShape::Plane {
            Visibility::Hidden
        } else {
            Visibility::Visible
        });
        preview.active_shape = preview.shape;
    }
    
    let mut candidates: Vec<&str> = library.instances
        .values()
        .filter(|instance| {
            instance.parent_graph == library.active_graph_name
        })
        .map(|instance| instance.name.as_str())
        .collect();

    candidates.sort_unstable();

    let selected_instance = candidates.first().copied();

    let next = selected_instance.and_then(|name| {
        cache.instance_handles
        .get(name)
        .cloned()
        .map(|handle| (name.to_owned(), handle))
    });

    let unchanged = match (&preview.current_instance, &preview.current_material, &next) {
        (Some(current_name), Some(current_handle), Some((next_name, next_handle))) => {
            current_name == next_name && current_handle == next_handle
        }
        (None, None, None) => true,
        _ => false,
    };

    if unchanged {
        return;
    }

    match next {
        Some((instance_name, material_handle)) => {
            commands.entity(preview.sphere)
                .insert(MeshMaterial3d(material_handle.clone()));

            commands.entity(preview.ground)
                .insert(MeshMaterial3d(material_handle.clone()));

            preview.current_instance = Some(instance_name);
            preview.current_material = Some(material_handle);
        }

        None => {
            commands.entity(preview.sphere)
                .remove::<MeshMaterial3d<GraphMaterial>>();

            commands.entity(preview.ground)
                .remove::<MeshMaterial3d<GraphMaterial>>();

            preview.current_instance = None;
            preview.current_material = None;
        }
    }
}
