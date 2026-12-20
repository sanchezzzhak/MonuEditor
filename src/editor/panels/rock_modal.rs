use crate::editor::theme::MonuPalette;
use bevy::prelude::*;
use bevy_egui::egui::{self, Color32, RichText, Stroke};
use crate::engine::commands::EditorCommand;
use crate::engine::generators::{export_rock_to_obj, generate_rock_mesh, RockParams, RockPreset};
use crate::engine::settings::LevelSettings;
use crate::engine::CellCoord;
use super::EditorFrameContext;

#[derive(Resource, Debug, Clone)]
pub struct RockGeneratorModalState {
    pub open: bool,
    pub params: RockParams,
    pub preview_yaw: f32,
    pub preview_pitch: f32,
    pub status_msg: Option<String>,
    cached_mesh: Option<Mesh>,
    last_hash: u64,
}

impl Default for RockGeneratorModalState {
    fn default() -> Self {
        Self {
            open: false,
            params: RockParams::default(),
            preview_yaw: 0.6,
            preview_pitch: 0.35,
            status_msg: None,
            cached_mesh: None,
            last_hash: 0,
        }
    }
}

impl RockGeneratorModalState {
    fn compute_hash(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.params.seed.hash(&mut h);
        (self.params.preset as u8).hash(&mut h);
        self.params.subdivisions.hash(&mut h);
        self.params.scale.x.to_bits().hash(&mut h);
        self.params.scale.y.to_bits().hash(&mut h);
        self.params.scale.z.to_bits().hash(&mut h);
        self.params.voronoi_strength.to_bits().hash(&mut h);
        self.params.voronoi_cells.hash(&mut h);
        self.params.noise_strength.to_bits().hash(&mut h);
        self.params.noise_frequency.to_bits().hash(&mut h);
        self.params.flat_bottom.to_bits().hash(&mut h);
        h.finish()
    }

    fn ensure_preview_mesh(&mut self) -> &Mesh {
        let h = self.compute_hash();
        if self.cached_mesh.is_none() || self.last_hash != h {
            self.cached_mesh = Some(generate_rock_mesh(&self.params));
            self.last_hash = h;
        }
        self.cached_mesh.as_ref().unwrap()
    }
}

pub(super) fn draw_rock_generator_modal(
    ctx: &egui::Context,
    frame: &mut EditorFrameContext,
) {
    let state = &mut frame.rock_modal;
    let settings = &frame.settings;
    let cam_tf = frame.cam_tf;
    let cam_cell = frame.cam_cell;
    let cmds = &mut frame.pending_cmds;
    
    if !state.open {
        return;
    }

    let mut is_open = state.open;
    egui::Window::new("🪨 Генератор камней и скал")
        .open(&mut is_open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .fixed_size(egui::vec2(540.0, 340.0))
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Пресет:");
                for (preset, label) in [
                    (RockPreset::Boulder, "🪨 Валун"),
                    (RockPreset::Cliff, "⛰ Скала"),
                    (RockPreset::SharpRock, "💎 Осколок"),
                    (RockPreset::FlatSlab, "▬ Плита"),
                ] {
                    if ui.selectable_label(state.params.preset == preset, label).clicked() {
                        state.params.apply_preset(preset);
                    }
                }
            });
            ui.separator();

            ui.columns(2, |cols| {
                let left = &mut cols[0];
                left.horizontal(|ui| {
                    ui.label("Seed:");
                    ui.add(egui::DragValue::new(&mut state.params.seed).speed(1.0));
                    if ui.button("🎲").on_hover_text("Случайный Seed").clicked() {
                        state.params.seed =
                            state.params.seed.wrapping_mul(1664525).wrapping_add(1013904223);
                    }
                });

                left.add(egui::Slider::new(&mut state.params.subdivisions, 1..=4).text("Детализация"));
                left.add_space(4.0);
                left.label(RichText::new("Размеры (м):").small().color(MonuPalette::TEXT_MUTED));
                left.add(egui::Slider::new(&mut state.params.scale.x, 0.5..=25.0).text("Ширина X"));
                left.add(egui::Slider::new(&mut state.params.scale.y, 0.5..=35.0).text("Высота Y"));
                left.add(egui::Slider::new(&mut state.params.scale.z, 0.5..=25.0).text("Глубина Z"));

                left.add_space(4.0);
                left.label(RichText::new("Сколы и рельеф:").small().color(MonuPalette::TEXT_MUTED));
                left.add(egui::Slider::new(&mut state.params.voronoi_strength, 0.0..=1.0).text("Сила сколов"));
                left.add(egui::Slider::new(&mut state.params.voronoi_cells, 4..=32).text("Кол-во граней"));
                left.add(egui::Slider::new(&mut state.params.noise_strength, 0.0..=0.45).text("Шероховатость"));
                left.add(egui::Slider::new(&mut state.params.flat_bottom, 0.0..=0.8).text("Плоское дно"));

                let right = &mut cols[1];
                let (rect, resp) =
                    right.allocate_exact_size(egui::vec2(240.0, 210.0), egui::Sense::drag());
                if resp.dragged() {
                    state.preview_yaw += resp.drag_delta().x * 0.015;
                    state.preview_pitch =
                        (state.preview_pitch + resp.drag_delta().y * 0.015).clamp(-1.3, 1.3);
                }

                let painter = right.painter_at(rect);
                painter.rect_filled(rect, 4.0, MonuPalette::BG_DARKEST);
                painter.rect_stroke(
                    rect,
                    4.0,
                    Stroke::new(1.0, MonuPalette::BORDER),
                    egui::StrokeKind::Inside,
                );

                let yaw = state.preview_yaw;
                let pitch = state.preview_pitch;
                let max_dim = state.params.scale.max_element().max(0.1);
                let mesh = state.ensure_preview_mesh();
                draw_mesh_wireframe(&painter, rect, mesh, yaw, pitch, max_dim);

                right.add_space(4.0);
                right.weak("Тяните мышью для вращения");
            });

            ui.separator();
            if let Some(msg) = &state.status_msg {
                ui.label(RichText::new(msg).small().color(MonuPalette::ACCENT));
            }

            ui.horizontal(|ui| {
                if ui
                    .button(RichText::new("➕ Разместить в сцене").strong().color(Color32::WHITE))
                    .clicked()
                {
                    let spawn_render = cam_tf.translation + *cam_tf.forward() * (state.params.scale.max_element() * 2.5 + 8.0);
                    let world_pos = settings.space.to_world_pos(cam_cell, spawn_render);
                    cmds.push(EditorCommand::SpawnGeneratedRock {
                        params: state.params.clone(),
                        world_pos,
                    });
                    state.status_msg = Some("Скала добавлена на сцену!".into());
                }

                if ui.button("💾 Сохранить меш (.obj)...").clicked() {
                    let default_name = format!("rock_{}.obj", state.params.seed);
                    if let Some(path) = rfd::FileDialog::new()
                        .set_file_name(&default_name)
                        .add_filter("Wavefront OBJ", &["obj"])
                        .save_file()
                    {
                        match export_rock_to_obj(&state.params, &path) {
                            Ok(()) => {
                                state.status_msg = Some(format!("Сохранено: {}", path.display()));
                            }
                            Err(err) => {
                                state.status_msg = Some(format!("Ошибка: {err}"));
                            }
                        }
                    }
                }
            });
        });

    state.open = is_open;
}

fn draw_mesh_wireframe(
    painter: &egui::Painter,
    rect: egui::Rect,
    mesh: &Mesh,
    yaw: f32,
    pitch: f32,
    max_dim: f32,
) {
    let Some(bevy::mesh::VertexAttributeValues::Float32x3(positions)) =
        mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            return;
        };
    let Some(bevy::mesh::Indices::U32(indices)) = mesh.indices() else {
        return;
    };

    let rot = Quat::from_euler(EulerRot::YXZ, yaw, pitch, 0.0);
    let scale = (rect.width().min(rect.height()) * 0.42) / max_dim;
    let center = rect.center();

    let project = |idx: u32| -> egui::Pos2 {
        let p = Vec3::from(positions[idx as usize]);
        let rp = rot * p;
        egui::pos2(center.x + rp.x * scale, center.y - rp.y * scale)
    };

    let stroke = Stroke::new(0.8, Color32::from_rgba_unmultiplied(130, 195, 240, 140));
    for tri in indices.chunks_exact(3) {
        let p0 = project(tri[0]);
        let p1 = project(tri[1]);
        let p2 = project(tri[2]);
        painter.line_segment([p0, p1], stroke);
        painter.line_segment([p1, p2], stroke);
        painter.line_segment([p2, p0], stroke);
    }
}
