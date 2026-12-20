use super::cave_mc::CaveVolume;
use crate::engine::app::WorldGridRoot;
use crate::engine::camera::FlyCamera;
use crate::engine::gizmos::EditorGizmos;
use crate::engine::interaction::{ActiveViewportTool, ViewportInteraction};
use crate::engine::settings::LevelSettings;
use crate::engine::world::LevelObject;
use bevy::math::DVec3;
use bevy::picking::mesh_picking::ray_cast::{MeshRayCast, MeshRayCastSettings, RayCastVisibility};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CaveBrushMode {
    #[default]
    InflateSphere, // 🎈 Надуть шарик (грот / зал)
    CarveTunnel,   // 🖌 Пробить неровный тоннель
    AddRock,       // 🧱 Нарастить породу / сталактиты
}

#[derive(Resource, Debug, Clone)]
pub struct CaveSculptTool {
    pub mode: CaveBrushMode,
    pub brush_radius: f32,
    pub wall_roughness: f32,
    pub carve_depth: f32,
    inflate_start: Option<(Vec3, f32, f32)>,
    /// Позиция предыдущего мазка кисти (чтобы не наслаивать вырезы на одном месте)
    last_stroke_pos: Option<Vec3>,
    /// Зафиксированная дистанция от камеры на время одного мазка ЛКМ
    stroke_depth: Option<f32>,
}

impl Default for CaveSculptTool {
    fn default() -> Self {
        Self {
            mode: CaveBrushMode::InflateSphere,
            brush_radius: 4.5,
            wall_roughness: 0.35,
            carve_depth: 18.0,
            inflate_start: None,
            last_stroke_pos: None,
            stroke_depth: None,
        }
    }
}

#[derive(Message, Debug, Clone)]
pub enum CaveCommand {
    SpawnNewCave {
        world_pos: DVec3,
        dims: UVec3,
        voxel_size: f32,
        initial_radius: f32,
    },
    ExportActiveCaveObj {
        path: std::path::PathBuf,
    },
}

pub struct CaveGeneratorPlugin;

impl Plugin for CaveGeneratorPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CaveSculptTool>()
            .add_message::<CaveCommand>()
            .add_systems(Update, (handle_cave_commands, update_cave_sculpting));
    }
}

fn handle_cave_commands(
    mut commands: Commands,
    mut reader: MessageReader<CaveCommand>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut history: ResMut<crate::engine::history::EditorHistory>,
    settings: Res<LevelSettings>,
    grid_root: Query<Entity, With<WorldGridRoot>>,
    caves_q: Query<&CaveVolume>,
) {
    let Ok(root_entity) = grid_root.single() else { return };

    for cmd in reader.read() {
        match cmd {
            CaveCommand::SpawnNewCave {
                world_pos,
                dims,
                voxel_size,
                initial_radius,
            } => {
                let mut vol = CaveVolume::new(*dims, *voxel_size);
                apply_sdf_brush(&mut vol, Vec3::ZERO, *initial_radius, 0.35, true);

                let mesh = meshes.add(vol.build_mesh());
                let mat = materials.add(StandardMaterial {
                    base_color: Color::WHITE,
                    perceptual_roughness: 0.92,
                    reflectance: 0.08,
                    double_sided: true,
                    cull_mode: None,
                    ..default()
                });

                let (cell, local_pos) = settings.space.from_world_pos(*world_pos);
                let tf = Transform::from_translation(local_pos);
                let ent = commands
                    .spawn((
                        Name::new("CaveVolume"),
                        LevelObject,
                        vol.clone(),
                        Mesh3d(mesh),
                        MeshMaterial3d(mat),
                        tf,
                        Visibility::default(),
                        cell,
                    ))
                    .id();
                commands.entity(root_entity).add_child(ent);

                // Записываем создание пещеры в историю
                history.push(crate::engine::history::UndoAction::Spawned(vec![
                    crate::engine::history::EntitySnapshot {
                        orig_entity: ent,
                        name: "CaveVolume".into(),
                        cell,
                        transform: tf,
                        hidden: false,
                        kind: crate::engine::history::SavedEntityKind::Cave(vol),
                        children: Vec::new(),
                    },
                ]));
            }

            CaveCommand::ExportActiveCaveObj { path } => {
                if let Some(vol) = caves_q.iter().next() {
                    if let Err(err) = export_cave_to_obj(vol, path) {
                        error!("Ошибка экспорта пещеры: {err}");
                    } else {
                        info!("Пещера сохранена в {:?}", path);
                    }
                }
            }
        }
    }
}

fn update_cave_sculpting(
    mouse: Res<ButtonInput<MouseButton>>,
    interaction: Res<ViewportInteraction>,
    mut history: ResMut<crate::engine::history::EditorHistory>,
    mut tool: ResMut<CaveSculptTool>,
    mut commands: Commands,
    window_q: Query<&Window, With<PrimaryWindow>>,
    cam_q: Query<(&Camera, &GlobalTransform), With<FlyCamera>>,
    mut caves_q: Query<(Entity, &mut CaveVolume, &GlobalTransform, &Mesh3d)>,
    mut ray_cast: MeshRayCast,
    mut gizmos: Gizmos<EditorGizmos>,
) {
    if interaction.active_tool != ActiveViewportTool::CaveSculpt {
        if let Some((ent, vol, _, _)) = caves_q.iter().next() {
            history.commit_cave(ent, vol);
        }
        tool.inflate_start = None;
        tool.last_stroke_pos = None;
        tool.stroke_depth = None;
        return;
    }

    let Ok(window) = window_q.single() else { return };
    let Ok((camera, cam_gtf)) = cam_q.single() else { return };

    let Some((cave_ent, mut vol, cave_gtf, mesh_handle)) = caves_q.iter_mut().next() else {
        return;
    };

    let cave_origin = cave_gtf.translation();
    let half = vol.half_extents();

    gizmos.cube(
        Transform::from_translation(cave_origin).with_scale(half * 2.0),
        Color::srgba(0.35, 0.75, 1.0, 0.35),
    );

    if !interaction.is_tool_active(ActiveViewportTool::CaveSculpt, &mouse) {
        return;
    }

    // Сбрасываем состояние мазка и фиксируем историю при отпускании ЛКМ
    if !mouse.pressed(MouseButton::Left) {
        tool.last_stroke_pos = None;
        tool.stroke_depth = None;
        history.commit_cave(cave_ent, &vol);
    }

    let Some(cursor_pos) = window.cursor_position() else { return };
    let Ok(ray) = camera.viewport_to_world(cam_gtf, cursor_pos) else { return };

    // 1. Надувание шарика (InflateSphere)
    if let Some((local_center, start_x, cur_r)) = tool.inflate_start {
        let delta_px = (cursor_pos.x - start_x).max(-20.0);
        let new_radius = (tool.brush_radius + delta_px * 0.08).clamp(1.5, 25.0);
        tool.inflate_start = Some((local_center, start_x, new_radius));

        let world_center = cave_origin + local_center;
        gizmos.sphere(
            Isometry3d::from_translation(world_center),
            new_radius,
            Color::srgb(1.0, 0.75, 0.2),
        );

        if !mouse.pressed(MouseButton::Left) {
            tool.inflate_start = None;
            history.begin_cave(cave_ent, &vol);
            apply_sdf_brush(&mut vol, local_center, cur_r, tool.wall_roughness, true);
            history.commit_cave(cave_ent, &vol);
            rebuild_cave_mesh_queued(&mut commands, &vol, &mesh_handle.0);
        }
        return;
    }

    // 2. Определяем точку приложения кисти (если мазок уже идёт — держим зафиксированную глубину)
    let hit_world = if let Some(locked_dist) = tool.stroke_depth {
        ray.get_point(locked_dist)
    } else {
        let filter = |entity: Entity| entity == cave_ent;
        let cast_settings = MeshRayCastSettings::default()
            .with_filter(&filter)
            .with_visibility(RayCastVisibility::Any);

        if let Some((_, hit)) = ray_cast.cast_ray(ray, &cast_settings).first() {
            hit.point
        } else {
            ray.get_point(tool.carve_depth)
        }
    };

    let local_hit =
        (hit_world - cave_origin).clamp(-half + Vec3::splat(2.0), half - Vec3::splat(2.0));
    let snapped_world = cave_origin + local_hit;

    let gizmo_color = match tool.mode {
        CaveBrushMode::InflateSphere => Color::srgb(1.0, 0.75, 0.2),
        CaveBrushMode::CarveTunnel => Color::srgb(0.25, 0.85, 1.0),
        CaveBrushMode::AddRock => Color::srgb(0.95, 0.4, 0.25),
    };

    gizmos.sphere(
        Isometry3d::from_translation(snapped_world),
        tool.brush_radius,
        gizmo_color,
    );

    match tool.mode {
        CaveBrushMode::InflateSphere => {
            if mouse.just_pressed(MouseButton::Left) {
                tool.inflate_start = Some((local_hit, cursor_pos.x, tool.brush_radius));
            }
        }
        CaveBrushMode::CarveTunnel | CaveBrushMode::AddRock => {
            if mouse.just_pressed(MouseButton::Left) {
                history.begin_cave(cave_ent, &vol);
                let dist_from_cam = ray.origin.distance(snapped_world);
                tool.stroke_depth = Some(dist_from_cam);
                tool.last_stroke_pos = Some(local_hit);

                let carve = tool.mode == CaveBrushMode::CarveTunnel;
                apply_sdf_brush(&mut vol, local_hit, tool.brush_radius, tool.wall_roughness, carve);
                rebuild_cave_mesh_queued(&mut commands, &vol, &mesh_handle.0);
            } else if mouse.pressed(MouseButton::Left) {
                // Делаем новый шаг тоннеля только при сдвиге курсора на 45% радиуса
                let min_step = (tool.brush_radius * 0.45).max(0.8);
                let should_step = tool
                    .last_stroke_pos
                    .map(|prev| prev.distance(local_hit) >= min_step)
                    .unwrap_or(true);

                if should_step {
                    tool.last_stroke_pos = Some(local_hit);
                    let carve = tool.mode == CaveBrushMode::CarveTunnel;
                    apply_sdf_brush(&mut vol, local_hit, tool.brush_radius, tool.wall_roughness, carve);
                    rebuild_cave_mesh_queued(&mut commands, &vol, &mesh_handle.0);
                }
            }
        }
    }
}

fn rebuild_cave_mesh_queued(commands: &mut Commands, vol: &CaveVolume, handle: &Handle<Mesh>) {
    let built_mesh = vol.build_mesh();
    let h = handle.clone();
    commands.queue(move |world: &mut World| {
        if let Some(mut meshes) = world.get_resource_mut::<Assets<Mesh>>() {
            if let Some(mut m) = meshes.get_mut(&h) {
                *m = built_mesh;
            }
        }
    });
}

/// Модифицирует 3D-поле плотности (вырезает полость или наращивает породу) с природным шумом стенок
pub fn apply_sdf_brush(
    vol: &mut CaveVolume,
    local_center: Vec3,
    radius: f32,
    roughness: f32,
    carve: bool,
) {
    let half = vol.half_extents();
    let vs = vol.voxel_size;
    let margin = radius * (1.0 + roughness * 0.6) + vs * 2.0;

    let min_v = ((local_center - Vec3::splat(margin) + half) / vs)
        .floor()
        .max(Vec3::ONE)
        .as_uvec3();
    let max_v = ((local_center + Vec3::splat(margin) + half) / vs)
        .ceil()
        .min((vol.dims - UVec3::splat(2)).as_vec3())
        .as_uvec3();

    for y in min_v.y..=max_v.y {
        for z in min_v.z..=max_v.z {
            for x in min_v.x..=max_v.x {
                let wp = Vec3::new(x as f32, y as f32, z as f32) * vs - half;
                let dist = wp.distance(local_center);

                // Детерминированный 3D-шум для неровных каменных стен
                let n = ((wp.x * 0.37).sin() * (wp.z * 0.41).cos() + (wp.y * 0.53).sin()) * 0.5;
                let eff_radius = radius * (1.0 + n * roughness);
                let sdf = dist - eff_radius;

                let cur = vol.get(x, y, z);
                let next = if carve {
                    cur.min(sdf)
                } else {
                    cur.max(-sdf)
                };
                vol.set(x, y, z, next);
            }
        }
    }
}

pub fn export_cave_to_obj(vol: &CaveVolume, path: &Path) -> Result<(), String> {
    let mesh = vol.build_mesh();
    let Some(bevy::mesh::VertexAttributeValues::Float32x3(positions)) =
        mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            return Err("Пустой меш пещеры".into());
        };
    let Some(bevy::mesh::VertexAttributeValues::Float32x3(normals)) =
        mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
        else {
            return Err("Отсутствуют нормали".into());
        };
    let Some(bevy::mesh::Indices::U32(indices)) = mesh.indices() else {
        return Err("Отсутствуют индексы".into());
    };

    let mut out = String::with_capacity(positions.len() * 56 + indices.len() * 14);
    out.push_str("# MonuEngine Voxel Cave OBJ Export\no CaveMesh\n");
    for p in positions {
        out.push_str(&format!("v {:.4} {:.4} {:.4}\n", p[0], p[1], p[2]));
    }
    for n in normals {
        out.push_str(&format!("vn {:.4} {:.4} {:.4}\n", n[0], n[1], n[2]));
    }
    for tri in indices.chunks_exact(3) {
        let (a, b, c) = (tri[0] + 1, tri[1] + 1, tri[2] + 1);
        out.push_str(&format!("f {a}//{a} {b}//{b} {c}//{c}\n"));
    }
    std::fs::write(path, out).map_err(|e| format!("Ошибка записи OBJ: {e}"))
}

