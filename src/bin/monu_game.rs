use bevy::core_pipeline::prepass::DepthPrepass;
use bevy::prelude::*;
use monu::engine::environment::EnvironmentCamera;
use monu::engine::{app::AppConfig, MonuApp};

fn main() {
    let mut app = MonuApp::new(AppConfig::Game);
    app.add_systems(Startup, spawn_demo_objects);
    app.run();
}

fn spawn_demo_objects(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    monu::engine::ecs::Primitives::plane(&mut commands, &mut meshes, &mut materials, 40.0);
    monu::engine::ecs::Primitives::cube(
        &mut commands,
        &mut meshes,
        &mut materials,
        "Cube",
        Vec3::ONE,
        Vec3::new(0.0, 0.5, 0.0),
    );
    commands.spawn((
        Camera3d::default(),
        EnvironmentCamera,
        DepthPrepass,
        Transform::from_xyz(0.0, 2.0, 8.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
}
