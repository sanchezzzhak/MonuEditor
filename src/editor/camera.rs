//! Камера редактора: свободный полёт (WASD + зажатая ПКМ).

use crate::engine::settings::LevelSettings;
use crate::editor::commands::EditorCommand;

use bevy::input::mouse::MouseWheel;
use bevy::prelude::*;
use bevy::window::CursorMoved;
use big_space::prelude::CellCoord;

use std::f32::consts::FRAC_PI_2;

pub struct EditorCameraPlugin;

impl Plugin for EditorCameraPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            (
                fly_camera_movement,
                fly_camera_look,
                handle_camera_commands,
            ),
        )
            .register_type::<FlyCamera>();
    }
}

#[derive(Component, Reflect)]
#[reflect(Component)]
pub struct FlyCamera {
    pub speed: f32,
    pub sprint_multiplier: f32,
    pub sensitivity: f32,
    pub pitch: f32,
    pub yaw: f32,
}

impl Default for FlyCamera {
    fn default() -> Self {
        Self {
            speed: 5.0,
            sprint_multiplier: 3.0,
            sensitivity: 0.0022,
            pitch: 0.0,
            yaw: 0.0,
        }
    }
}

fn axis(pressed_pos: bool, pressed_neg: bool) -> f32 {
    pressed_pos as i8 as f32 - pressed_neg as i8 as f32
}

fn fly_camera_movement(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut query: Query<(&mut Transform, &mut FlyCamera), With<FlyCamera>>,
    mut wheel_events: MessageReader<MouseWheel>,
) {
    let wheel_delta: f32 = wheel_events.read().map(|event| event.y).sum();

    if mouse.pressed(MouseButton::Right) && wheel_delta != 0.0 {
        for (_, mut camera) in &mut query {
            let factor = if wheel_delta > 0.0 { 1.25 } else { 0.8 };
            camera.speed = (camera.speed * factor).clamp(0.5, 2000.0);
        }
    }

    let forward = axis(
        keys.pressed(KeyCode::KeyW),
        keys.pressed(KeyCode::KeyS),
    );
    let right = axis(
        keys.pressed(KeyCode::KeyD),
        keys.pressed(KeyCode::KeyA),
    );
    let up = axis(
        keys.pressed(KeyCode::Space),
        keys.pressed(KeyCode::ControlLeft),
    );

    if forward == 0.0 && right == 0.0 && up == 0.0 {
        return;
    }

    for (mut transform, camera) in &mut query {
        if !mouse.pressed(MouseButton::Right) {
            continue;
        }

        let sprint = if keys.pressed(KeyCode::ShiftLeft) {
            camera.sprint_multiplier
        } else {
            1.0
        };

        let direction =
            transform.rotation * Vec3::new(right, up, -forward).normalize_or_zero();

        transform.translation +=
            direction * camera.speed * sprint * time.delta_secs();
    }
}

fn fly_camera_look(
    mouse: Res<ButtonInput<MouseButton>>,
    mut events: MessageReader<CursorMoved>,
    mut query: Query<(&mut Transform, &mut FlyCamera), With<FlyCamera>>,
) {
    if !mouse.pressed(MouseButton::Right) {
        return;
    }

    let Some(delta) = events.read().last().and_then(|event| event.delta) else {
        return;
    };

    for (mut transform, mut camera) in &mut query {
        camera.yaw -= delta.x * camera.sensitivity;
        camera.pitch -= delta.y * camera.sensitivity;

        camera.pitch = camera
            .pitch
            .clamp(-FRAC_PI_2 + 0.01, FRAC_PI_2 - 0.01);

        transform.rotation =
            Quat::from_euler(EulerRot::YXZ, camera.yaw, camera.pitch, 0.0);
    }
}

fn handle_camera_commands(
    mut reader: MessageReader<EditorCommand>,
    settings: Res<LevelSettings>,
    mut camera_query: Query<(&mut Transform, &mut CellCoord, &mut FlyCamera)>,
) {
    let Ok((mut transform, mut cell, mut camera)) = camera_query.single_mut() else {
        return;
    };

    for command in reader.read() {
        match command {
            EditorCommand::SetCameraWorldPos(world_pos) => {
                let (new_cell, new_local) =
                    settings.space.from_world_pos(*world_pos);

                *cell = new_cell;
                transform.translation = new_local;
            }

            EditorCommand::SetCameraTransform {
                world_pos,
                rotation,
            } => {
                let (new_cell, new_local) =
                    settings.space.from_world_pos(*world_pos);

                *cell = new_cell;
                transform.translation = new_local;
                transform.rotation = *rotation;

                let (yaw, pitch, _) = rotation.to_euler(EulerRot::YXZ);
                camera.yaw = yaw;
                camera.pitch = pitch;
            }

            _ => {}
        }
    }
}
