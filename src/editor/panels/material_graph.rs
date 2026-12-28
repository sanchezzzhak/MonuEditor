use crate::editor::theme::MonuPalette;
use crate::engine::materials::compiler::compile_master_material;
use crate::engine::materials::storage::{load_material_graph, save_material_graph};
use crate::engine::materials::*;
use bevy::prelude::Resource;
use bevy_egui::egui::{self, Color32, CornerRadius, Pos2, Rect, RichText, Stroke, Vec2};
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Resource, Debug, Clone)]
pub struct MaterialGraphEditorState {
    pub pan_offset: Vec2,
    pub selected_node: Option<NodeId>,
    pub dragging_pin: Option<(NodeId, PinId, bool)>,
    pub show_wgsl: bool,
    pub new_graph_name: String,
    pub new_inst_name: String,
    pub compile_status: String,
    pub graph_file: Option<PathBuf>,
    pub selected_layer: Option<MaterialLayerId>,
    pub new_layer_name: String,
}

impl Default for MaterialGraphEditorState {
    fn default() -> Self {
        Self {
            pan_offset: Vec2::new(20.0, 20.0),
            selected_node: None,
            dragging_pin: None,
            show_wgsl: false,
            new_graph_name: "M_CustomMaterial".into(),
            new_inst_name: "MI_Custom01".into(),
            compile_status: "Готов к компиляции".into(),
            graph_file: None,
            new_layer_name: "Layer".into(),
            selected_layer: None,
        }
    }
}

pub fn draw_exclusive(
    ui: &mut egui::Ui,
    lib: &mut MaterialLibrary,
    state: &mut MaterialGraphEditorState,
) {
    // 1. Верхняя панель управления графом
    ui.horizontal(|ui| {
        egui::ComboBox::from_id_salt("mg_graph_select")
            .selected_text(&lib.active_graph_name)
            .show_ui(ui, |ui| {
                let names: Vec<String> = lib.graphs.keys().cloned().collect();
                for name in names {
                    ui.selectable_value(&mut lib.active_graph_name, name.clone(), name);
                }
            });

        // Сохранение текущего Material Graph.
        if ui
            .button("Save")
            .on_hover_text("Сохранить текущий граф")
            .clicked()
        {
            let active = lib.active_graph_name.clone();

            if let Some(path) = state.graph_file.clone() {
                if let Some(graph) = lib.graphs.get(&active) {
                    match save_material_graph(&path, graph) {
                        Ok(()) => {
                            state.compile_status = format!("Сохранено: {}", path.display());
                        }
                        Err(error) => {
                            state.compile_status = format!("Ошибка сохранения: {error:#}");
                        }
                    }
                }
            } else if let Some(path) = rfd::FileDialog::new()
                .add_filter("Monu Material Graph", &["mgraph"])
                .set_file_name(format!("{active}.mgraph"))
                .save_file()
            {
                if let Some(graph) = lib.graphs.get(&active) {
                    match save_material_graph(&path, graph) {
                        Ok(()) => {
                            state.graph_file = Some(path.clone());
                            state.compile_status = format!("Сохранено: {}", path.display());
                        }
                        Err(error) => {
                            state.compile_status = format!("Ошибка сохранения: {error:#}");
                        }
                    }
                }
            }
        }

        // Сохранить граф в другой файл.
        if ui.button("Save As").clicked() {
            let active = lib.active_graph_name.clone();

            if let Some(path) = rfd::FileDialog::new()
                .add_filter("Monu Material Graph", &["mgraph"])
                .set_file_name(format!("{active}.mgraph"))
                .save_file()
            {
                if let Some(graph) = lib.graphs.get(&active) {
                    match save_material_graph(&path, graph) {
                        Ok(()) => {
                            state.graph_file = Some(path.clone());
                            state.compile_status = format!("Сохранено как: {}", path.display());
                        }
                        Err(error) => {
                            state.compile_status = format!("Ошибка сохранения: {error:#}");
                        }
                    }
                }
            }
        }

        // Загрузить граф из файла.
        if ui.button("Load").clicked() {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("Monu Material Graph", &["mgraph"])
                .pick_file()
            {
                match load_material_graph(&path) {
                    Ok(graph) => {
                        let diagnostics = graph.validate();

                        let errors: Vec<_> = diagnostics
                            .iter()
                            .filter(|d| d.severity == GraphDiagnosticSeverity::Error)
                            .collect();

                        if !errors.is_empty() {
                            state.compile_status =
                                format!("Граф содержит ошибки: {}", errors[0].message);
                        } else {
                            let name = graph.name.clone();

                            lib.graphs.insert(name.clone(), graph);
                            lib.active_graph_name = name.clone();

                            if !lib.dirty_graphs.contains(&name) {
                                lib.dirty_graphs.push(name.clone());
                            }

                            state.graph_file = Some(path.clone());
                            state.selected_node = None;
                            state.dragging_pin = None;

                            state.compile_status = format!("Загружен граф: {}", path.display());
                        }
                    }
                    Err(error) => {
                        state.compile_status = format!("Ошибка загрузки: {error:#}");
                    }
                }
            }
        }

        ui.separator();

        if ui
            .button("▶ Compile & Apply")
            .on_hover_text("Скомпилировать граф материала")
            .clicked()
        {
            let active = lib.active_graph_name.clone();

            if let Some(g) = lib.graphs.get(&active) {
                // Сначала проверяем структуру графа.
                let diagnostics = g.validate();

                let errors: Vec<_> = diagnostics
                    .iter()
                    .filter(|d| d.severity == GraphDiagnosticSeverity::Error)
                    .collect();

                let warnings_count = diagnostics
                    .iter()
                    .filter(|d| d.severity == GraphDiagnosticSeverity::Warning)
                    .count();

                if !errors.is_empty() {
                    let first_error = &errors[0];

                    state.compile_status = format!(
                        "Ошибка графа: {} (ещё ошибок: {})",
                        first_error.message,
                        errors.len() - 1
                    );
                } else {
                    // Граф прошёл проверку — запускаем компиляцию.
                    match compile_master_material(g) {
                        Ok(compiled) => {
                            state.compile_status = format!(
                                "OK: {} строк WESL | Warnings: {}",
                                compiled.wesl_source.lines().count(),
                                warnings_count,
                            );

                            if !lib.dirty_graphs.contains(&active) {
                                lib.dirty_graphs.push(active);
                            }
                        }
                        Err(error) => {
                            state.compile_status = format!(
                                "Ошибка компиляции: {error:?}"
                            );
                        }
                    }
                }
            }
        }

        ui.separator();
        ui.add(egui::TextEdit::singleline(&mut state.new_inst_name).desired_width(110.0));
        if ui
            .button("➕ Instance")
            .on_hover_text("Создать настраиваемый инстанс этого материала")
            .clicked()
        {
            let inst_name = state.new_inst_name.trim().to_string();
            let parent = lib.active_graph_name.clone();
            if !inst_name.is_empty() && lib.graphs.contains_key(&parent) {
                lib.instances.insert(
                    inst_name.clone(),
                    MaterialInstanceAsset {
                        name: inst_name.clone(),
                        parent_graph: parent,
                        scalar_overrides: HashMap::new(),
                        vector_overrides: HashMap::new(),
                        texture_overrides: HashMap::new(),
                    },
                );
                lib.dirty_instances.push(inst_name.clone());
                state.compile_status = format!("Создан инстанс {inst_name}");
            }
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.toggle_value(&mut state.show_wgsl, "📜 Shader");
            ui.label(
                RichText::new(&state.compile_status)
                    .small()
                    .color(MonuPalette::TEXT_MUTED),
            );
        });
    });
    ui.separator();

    let active_name = lib.active_graph_name.clone();
    let Some(graph) = lib.graphs.get_mut(&active_name) else {
        ui.weak("Выберите или создайте граф материала");
        return;
    };

    if state.show_wgsl {
        match compile_master_material(graph) {
            Ok(compiled) => {
                let mut source = compiled.wesl_source;

                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut source)
                        .code_editor()
                        .desired_width(f32::INFINITY),
                    );
                });
            }
            Err(error) => {
                ui.colored_label(
                    Color32::LIGHT_RED,
                    format!("Ошибка компиляции WESL: {error:?}"),
                );
            }
        }

        return;
    }

    let layers_changed = egui::Panel::left("material_layers_panel")
        .resizable(true)
        .default_size(250.0)
        .min_size(190.0)
        .max_size(380.0)
        .show(ui, |ui| {
            draw_material_layers_panel(ui, graph, state)
        })
        .inner;

    if layers_changed && !lib.dirty_graphs.contains(&active_name) {
        lib.dirty_graphs.push(active_name.clone());
    }
    
    // 2. Полотно нодового редактора
    let (canvas_rect, canvas_resp) =
        ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());
    ui.painter()
        .rect_filled(canvas_rect, 0.0, MonuPalette::BG_DARKEST);
    draw_grid(ui.painter(), canvas_rect, state.pan_offset);

    if canvas_resp.dragged_by(egui::PointerButton::Middle) {
        state.pan_offset += canvas_resp.drag_delta();
    }

    // Контекстное меню добавления нод по ПКМ
    canvas_resp.context_menu(|ui| {
        ui.label(RichText::new("➕ Добавить ноду").strong());
        ui.separator();
        let spawn_pos = [140.0 - state.pan_offset.x, 140.0 - state.pan_offset.y];
        for (label, kind) in [
            (
                "Param: Float (Scalar)",
                MaterialNodeKind::ScalarParam {
                    name: "Param".into(),
                    default: 0.5,
                    min: 0.0,
                    max: 1.0,
                },
            ),
            (
                "Param: Color (Vec3)",
                MaterialNodeKind::VectorParam {
                    name: "Tint".into(),
                    default: [1.0, 1.0, 1.0],
                },
            ),
            (
                "Param: Texture Slot",
                MaterialNodeKind::TextureSlotParam {
                    name: "Layer".into(),
                },
            ),
            (
                "Triplanar Layer Sample",
                MaterialNodeKind::TriplanarSample { sharpness: 4.0 },
            ),
            (
                "Texture2D Sample",
                MaterialNodeKind::Texture2DSample { uv_scale: 1.0 },
            ),
            ("LayerBlend (N-Layers)", MaterialNodeKind::LayerBlend),
            ("SlopeMask (Уклон)", MaterialNodeKind::SlopeMask),
            (
                "HeightMask (Высота)",
                MaterialNodeKind::HeightMask {
                    min_h: 20.0,
                    max_h: 80.0,
                },
            ),
            (
                "Smoothstep",
                MaterialNodeKind::Smoothstep {
                    edge0: 0.2,
                    edge1: 0.8,
                },
            ),
            ("Multiply", MaterialNodeKind::Multiply),
            ("Add", MaterialNodeKind::Add),
        ] {
            if ui.button(label).clicked() {
                graph.add_node(spawn_pos, kind);
                ui.close();
            }
        }
    });

    // Сбор координат всех пинов и отрисовка нод
    let mut pin_positions: HashMap<PinId, (Pos2, bool)> = HashMap::new();
    let mut link_to_add: Option<MaterialLink> = None;

    for node in &mut graph.nodes {
        let node_w = 195.0;
        let rows = node.inputs.len().max(node.outputs.len()).max(1) as f32;
        let node_h = 34.0 + rows * 22.0 + 24.0;
        let pos = canvas_rect.min + state.pan_offset + Vec2::new(node.pos[0], node.pos[1]);
        let rect = Rect::from_min_size(pos, Vec2::new(node_w, node_h));

        let drag_resp = ui.interact(
            Rect::from_min_size(pos, Vec2::new(node_w, 26.0)),
            egui::Id::new(("mg_node", node.id)),
            egui::Sense::click_and_drag(),
        );
        if drag_resp.dragged() {
            node.pos[0] += drag_resp.drag_delta().x;
            node.pos[1] += drag_resp.drag_delta().y;
        }
        if drag_resp.clicked() {
            state.selected_node = Some(node.id);
        }

        let is_sel = state.selected_node == Some(node.id);
        ui.painter().rect(
            rect,
            CornerRadius::same(6),
            MonuPalette::BG_PANEL,
            Stroke::new(
                if is_sel { 2.0 } else { 1.0 },
                if is_sel {
                    MonuPalette::ACCENT
                } else {
                    MonuPalette::BORDER
                },
            ),
            egui::StrokeKind::Inside,
        );
        ui.painter().rect_filled(
            Rect::from_min_size(pos, Vec2::new(node_w, 24.0)),
            CornerRadius::same(6),
            if matches!(node.kind, MaterialNodeKind::Output) {
                Color32::from_rgb(130, 55, 45)
            } else {
                MonuPalette::BG_WIDGET_HOVER
            },
        );
        ui.painter().text(
            pos + Vec2::new(8.0, 5.0),
            egui::Align2::LEFT_TOP,
            &node.title,
            egui::FontId::proportional(12.0),
            MonuPalette::TEXT_PRIMARY,
        );

        // Входные и выходные пины
        for (i, pin) in node.inputs.iter().enumerate() {
            let p_pos = pos + Vec2::new(10.0, 36.0 + i as f32 * 22.0);
            pin_positions.insert(pin.id, (p_pos, false));
            draw_pin(ui, p_pos, pin, node.id, state, &mut link_to_add);
        }
        for (i, pin) in node.outputs.iter().enumerate() {
            let p_pos = pos + Vec2::new(node_w - 10.0, 36.0 + i as f32 * 22.0);
            pin_positions.insert(pin.id, (p_pos, true));
            draw_pin(ui, p_pos, pin, node.id, state, &mut link_to_add);
        }

        // Встроенные настройки внутри ноды
        let body_rect = Rect::from_min_size(
            pos + Vec2::new(8.0, node_h - 24.0),
            Vec2::new(node_w - 16.0, 20.0),
        );
        ui.scope_builder(egui::UiBuilder::new().max_rect(body_rect), |ui| {
            draw_node_inline_editor(ui, node);
        });
    }

    if let Some(new_link) = link_to_add {
        match graph.try_connect(
            new_link.from_node,
            new_link.from_pin,
            new_link.to_node,
            new_link.to_pin,
        ) {
            Ok(()) => {
                state.compile_status = "Соединение добавлено".into();
            }
            Err(error) => {
                state.compile_status = format!("Ошибка соединения: {error:?}");
            }
        }
    }

    if ui.input(|i| i.pointer.any_released()) {
        state.dragging_pin = None;
    }

    // Отрисовка связей Безье
    for link in &graph.links {
        if let (Some(&(p0, _)), Some(&(p1, _))) = (
            pin_positions.get(&link.from_pin),
            pin_positions.get(&link.to_pin),
        ) {
            draw_bezier_wire(ui.painter(), p0, p1, MonuPalette::ACCENT);
        }
    }
    if let Some((_, from_pin, _)) = state.dragging_pin {
        if let (Some(&(p0, _)), Some(cursor)) = (
            pin_positions.get(&from_pin),
            ui.input(|i| i.pointer.hover_pos()),
        ) {
            draw_bezier_wire(ui.painter(), p0, cursor, Color32::WHITE);
        }
    }
}

fn draw_material_layers_panel(
    ui: &mut egui::Ui,
    graph: &mut MaterialGraphAsset,
    state: &mut MaterialGraphEditorState,
) -> bool {
    ui.add_space(4.0);
    ui.heading("Material Layers");
    ui.add_space(8.0);

    let mut changed = draw_layer_list(ui, graph, state);

    ui.add_space(12.0);
    ui.separator();
    ui.add_space(8.0);

    changed |= draw_selected_layer_properties(ui, graph, state);

    if changed {
        state.compile_status = "Материал изменён".into();
    }

    changed
}

fn draw_layer_list(
    ui: &mut egui::Ui,
    graph: &mut MaterialGraphAsset,
    state: &mut MaterialGraphEditorState,
) -> bool {
    let mut changed = false;
    let mut remove = None;
    let mut move_layer = None;

    // Create layer.
    ui.horizontal(|ui| {
        let button_width = 32.0;
        let name_width = (ui.available_width() - button_width - 6.0).max(60.0);

        ui.add_sized(
            [name_width, 28.0],
            egui::TextEdit::singleline(&mut state.new_layer_name)
            .hint_text("New layer name"),
        );

        let can_add = graph.layer_stack.layers.len() < MAX_MATERIAL_LAYERS;

        if ui
            .add_enabled(
                can_add,
                egui::Button::new("+").min_size(egui::vec2(28.0, 28.0)),
            )
            .on_hover_text("Create material layer")
            .clicked()
        {
            match graph.add_material_layer(state.new_layer_name.trim()) {
                Ok(id) => {
                    state.selected_layer = Some(id);
                    state.new_layer_name.clear();
                    changed = true;
                }
                Err(error) => {
                    state.compile_status = format!("Add layer: {error:?}");
                }
            }
        }
    });

    ui.add_space(8.0);

    // List header.
    ui.horizontal(|ui| {
        ui.strong("Layers");

        ui.with_layout(
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| {
                ui.weak(format!(
                    "{}/{}",
                    graph.layer_stack.layers.len(),
                    MAX_MATERIAL_LAYERS
                ));
            },
        );
    });

    ui.add_space(4.0);

    let layer_count = graph.layer_stack.layers.len();

    let layer_count = graph.layer_stack.layers.len();

    egui::ScrollArea::vertical()
        .id_salt("material_layer_list")
        .max_height(240.0)
        .show(ui, |ui| {
            let row_height = 27.0;
            let action_width = 26.0;
            let spacing = 4.0;

            // Фиксированная геометрия всех строк.
            let row_width = ui.available_width();
            let name_width =
                (row_width - action_width * 3.0 - spacing * 3.0).max(0.0);

            for (index, layer) in graph.layer_stack.layers.iter().enumerate() {
                let selected = state.selected_layer == Some(layer.id);
                let layer_id = layer.id;

                // Резервируем одну строку фиксированной ширины.
                let (_, row_rect) =
                    ui.allocate_space(egui::vec2(row_width, row_height));

                let y = row_rect.min.y;
                let mut x = row_rect.min.x;

                // 1. Название — вся оставшаяся ширина.
                let name_rect = egui::Rect::from_min_size(
                    egui::pos2(x, y),
                    egui::vec2(name_width, row_height),
                );

                let icon = if layer.enabled { "●" } else { "○" };
                let label = format!("{icon}  {}", layer.name);

                let response = ui.interact(
                    name_rect,
                    egui::Id::new(("material_layer_select", layer_id)),
                    egui::Sense::click(),
                );

                if response.clicked() {
                    state.selected_layer = Some(layer_id);
                }

                let text_color = ui.visuals().text_color();
                let text_rect = name_rect.shrink2(egui::vec2(8.0, 0.0));
                let visuals = ui.style().interact_selectable(&response, selected);

                ui.painter().rect(
                    name_rect,
                    visuals.corner_radius,
                    visuals.bg_fill,
                    visuals.bg_stroke,
                    egui::StrokeKind::Inside,
                );

                ui.painter().text(
                    egui::pos2(text_rect.left(), text_rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    label,
                    egui::FontId::proportional(14.0),
                    text_color,
                );

                x += name_width + spacing;

                // 2. Перемещение вверх.
                let can_move_up = index > 0;
                let up_rect = egui::Rect::from_min_size(
                    egui::pos2(x, y),
                    egui::vec2(action_width, row_height),
                );

                let up_text = egui::RichText::new("↑").color(
                    if can_move_up {
                        ui.visuals().text_color()
                    } else {
                        ui.visuals().weak_text_color()
                    },
                );

                let up_response = ui.put(
                    up_rect,
                    egui::Button::new(up_text)
                    .sense(if can_move_up {
                        egui::Sense::click()
                    } else {
                        egui::Sense::hover()
                    }),
                );

                if up_response.on_hover_text("Move up").clicked() {
                    move_layer = Some((layer_id, index - 1));
                }

                x += action_width + spacing;

                // 3. Перемещение вниз.
                let can_move_down = index + 1 < layer_count;
                let down_rect = egui::Rect::from_min_size(
                    egui::pos2(x, y),
                    egui::vec2(action_width, row_height),
                );

                let down_text = egui::RichText::new("↓").color(
                    if can_move_down {
                        ui.visuals().text_color()
                    } else {
                        ui.visuals().weak_text_color()
                    },
                );

                let down_response = ui.put(
                    down_rect,
                    egui::Button::new(down_text)
                    .sense(if can_move_down {
                        egui::Sense::click()
                    } else {
                        egui::Sense::hover()
                    }),
                );

                if down_response.on_hover_text("Move down").clicked() {
                    move_layer = Some((layer_id, index + 1));
                }

                x += action_width + spacing;

                // 4. Удаление — всегда последняя фиксированная колонка.
                let remove_rect = egui::Rect::from_min_size(
                    egui::pos2(x, y),
                    egui::vec2(action_width, row_height),
                );

                if ui
                    .put(remove_rect, egui::Button::new("×"))
                    .on_hover_text("Remove layer")
                    .clicked()
                {
                    remove = Some(layer_id);
                }

                ui.add_space(2.0);
            }
        });
    
    // Apply structural changes after iteration.
    if let Some(id) = remove {
        if graph.remove_material_layer(id).is_ok() {
            if state.selected_layer == Some(id) {
                state.selected_layer =
                    graph.layer_stack.layers.first().map(|layer| layer.id);
            }
            changed = true;
        }
    }

    if let Some((id, index)) = move_layer {
        changed |= graph.move_material_layer(id, index).is_ok();
    }

    changed
}

fn draw_selected_layer_properties(
    ui: &mut egui::Ui,
    graph: &mut MaterialGraphAsset,
    state: &mut MaterialGraphEditorState,
) -> bool {
    let Some(id) = state.selected_layer else {
        ui.weak("Select a material layer");
        return false;
    };

    let Some(layer) = graph.layer_stack.get_layer_mut(id) else {
        state.selected_layer = None;
        return false;
    };

    ui.separator();
    draw_layer_general_properties(ui, layer)
}


fn draw_layer_general_properties(
    ui: &mut egui::Ui,
    layer: &mut MaterialLayer,
) -> bool {
    let mut changed = false;

    ui.horizontal(|ui| {
        ui.heading("Layer Properties");
        ui.with_layout(
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| {
                ui.weak(format!("#{}", layer.id));
            },
        );
    });

    ui.add_space(8.0);

    changed |= ui.checkbox(&mut layer.enabled, "Enabled").changed();

    ui.separator();

    egui::Grid::new(("material_layer_properties", layer.id))
        .num_columns(2)
        .spacing([12.0, 10.0])
        .min_col_width(75.0)
        .show(ui, |ui| {
            // Name
            ui.label("Name");
            changed |= ui
                .add(
                    egui::TextEdit::singleline(&mut layer.name)
                    .id(egui::Id::new(("material_layer_name", layer.id)))
                    .desired_width(f32::INFINITY),
                )
                .changed();
            ui.end_row();

            // Blend mode
            ui.label("Blend Mode");

            egui::ComboBox::from_id_salt(("layer_blend", layer.id))
                .selected_text(format!("{:?}", layer.blend_mode))
                .width(ui.available_width())
                .show_ui(ui, |ui| {
                    for (mode, label) in [
                        (LayerBlendMode::Normal, "Normal"),
                        (LayerBlendMode::Add, "Add"),
                        (LayerBlendMode::Multiply, "Multiply"),
                        (LayerBlendMode::Height, "Height"),
                    ] {
                        changed |= ui
                            .selectable_value(&mut layer.blend_mode, mode, label)
                            .changed();
                    }
                });
            ui.end_row();

            // UV Scale
            ui.label("UV Scale");

            ui.horizontal(|ui| {
                ui.label("X");
                changed |= ui
                    .add_sized(
                        [55.0, 22.0],
                        egui::DragValue::new(&mut layer.uv_scale[0])
                        .speed(0.05)
                        .range(0.01..=100.0),
                    )
                    .changed();

                ui.label("Y");
                changed |= ui
                    .add_sized(
                        [55.0, 22.0],
                        egui::DragValue::new(&mut layer.uv_scale[1])
                        .speed(0.05)
                        .range(0.01..=100.0),
                    )
                    .changed();
            });
            ui.end_row();

            // Triplanar
            ui.label("Triplanar");
            changed |= ui.checkbox(&mut layer.triplanar, "").changed();
            ui.end_row();

            if layer.triplanar {
                ui.label("Sharpness");
                changed |= ui
                    .add(
                        egui::DragValue::new(&mut layer.triplanar_sharpness)
                        .speed(0.1)
                        .range(0.1..=64.0),
                    )
                    .changed();
                ui.end_row();
            }

            // Paintable
            ui.label("Paintable Mask");
            changed |= ui.checkbox(&mut layer.paintable, "").changed();
            ui.end_row();
        });

    changed
}

fn draw_grid(painter: &egui::Painter, rect: Rect, offset: Vec2) {
    let step = 28.0;
    let stroke = Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 10));
    let mut x = rect.left() + (offset.x % step);
    while x < rect.right() {
        painter.line_segment(
            [Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())],
            stroke,
        );
        x += step;
    }
    let mut y = rect.top() + (offset.y % step);
    while y < rect.bottom() {
        painter.line_segment(
            [Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)],
            stroke,
        );
        y += step;
    }
}

fn draw_pin(
    ui: &mut egui::Ui,
    pos: Pos2,
    pin: &NodePin,
    node_id: NodeId,
    state: &mut MaterialGraphEditorState,
    link_to_add: &mut Option<MaterialLink>,
) {
    let col = match pin.value_type {
        PinValueType::MaterialAttributes => {
            Color32::from_rgb(190, 130, 240)
        }
        PinValueType::Float => Color32::from_rgb(130, 215, 130),
        PinValueType::Vec2 => Color32::from_rgb(120, 180, 240),
        PinValueType::Vec3 | PinValueType::Vec4 => Color32::from_rgb(240, 200, 95),
        PinValueType::TextureSlot => Color32::from_rgb(220, 110, 160),
    };
    ui.painter().circle_filled(pos, 5.0, col);
    let align = if pin.is_output {
        egui::Align2::RIGHT_CENTER
    } else {
        egui::Align2::LEFT_CENTER
    };
    let text_pos = pos + Vec2::new(if pin.is_output { -9.0 } else { 9.0 }, 0.0);
    ui.painter().text(
        text_pos,
        align,
        &pin.name,
        egui::FontId::proportional(11.0),
        MonuPalette::TEXT_MUTED,
    );

    let hit = Rect::from_center_size(pos, Vec2::splat(16.0));
    let resp = ui.interact(
        hit,
        egui::Id::new(("mg_pin", pin.id)),
        egui::Sense::click_and_drag(),
    );
    if resp.drag_started() {
        state.dragging_pin = Some((node_id, pin.id, pin.is_output));
    }
    if ui.input(|i| i.pointer.any_released()) && resp.hovered() {
        if let Some((src_node, src_pin, src_is_out)) = state.dragging_pin {
            if src_node != node_id && src_is_out != pin.is_output {
                *link_to_add = Some(if src_is_out {
                    MaterialLink {
                        from_node: src_node,
                        from_pin: src_pin,
                        to_node: node_id,
                        to_pin: pin.id,
                    }
                } else {
                    MaterialLink {
                        from_node: node_id,
                        from_pin: pin.id,
                        to_node: src_node,
                        to_pin: src_pin,
                    }
                });
            }
        }
    }
}

fn draw_node_inline_editor(ui: &mut egui::Ui, node: &mut MaterialNode) {
    match &mut node.kind {
        MaterialNodeKind::ScalarParam { name, default, .. } => {
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(name).desired_width(75.0));
                ui.add(egui::DragValue::new(default).speed(0.02));
            });
        }
        MaterialNodeKind::TextureSlotParam { name } => {
            ui.add(
                egui::TextEdit::singleline(name)
                .desired_width(110.0),
            );
        }
        MaterialNodeKind::Smoothstep { edge0, edge1 } => {
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(edge0).speed(0.02));
                ui.add(egui::DragValue::new(edge1).speed(0.02));
            });
        }
        MaterialNodeKind::HeightMask { min_h, max_h } => {
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(min_h).speed(1.0));
                ui.add(egui::DragValue::new(max_h).speed(1.0));
            });
        }
        _ => {}
    }
}

fn draw_bezier_wire(painter: &egui::Painter, p0: Pos2, p1: Pos2, color: Color32) {
    let dx = ((p1.x - p0.x).abs() * 0.5).max(40.0);
    let shape = egui::epaint::CubicBezierShape::from_points_stroke(
        [p0, p0 + Vec2::new(dx, 0.0), p1 - Vec2::new(dx, 0.0), p1],
        false,
        Color32::TRANSPARENT,
        Stroke::new(2.0, color),
    );
    painter.add(shape);
}
