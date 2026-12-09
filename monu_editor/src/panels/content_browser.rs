use crate::theme::MonuPalette;
use monu_engine::commands::EditorCommand;
use monu_engine::interaction::ViewportInteraction;
use monu_engine::project::ProjectCommand;
use monu_engine::settings::LevelSettings;
use monu_engine::terrain::TerrainCommand;
use monu_engine::CellCoord;
use monu_engine::assets::{
    detect_asset_kind, AssetId, AssetKind, AssetRegistry,
};
use monu_engine::prefab::{
    PrefabDocument, PrefabEntity, PrefabEntityKind,
    PrefabTransform, PREFAB_FORMAT_VERSION,
};
use std::fs;
use std::path::{Path, PathBuf};
use bevy::gltf::Gltf;
use std::collections::HashMap;
use bevy::prelude::*;
use bevy_egui::egui::{self, Color32, CornerRadius, RichText, Stroke};


#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AssetFilter {
    #[default]
    All,
    Meshes,
    Images,
    Projects,
}

#[derive(Debug, Clone)]
struct BrowserItem {
    name: String,
    path: PathBuf,
    is_dir: bool,
    ext: String,
}

#[derive(Resource, Debug, Clone)]
pub struct ContentBrowserState {
    pub root_dir: PathBuf,
    pub current_dir: PathBuf,
    pub search: String,
    pub filter: AssetFilter,
    pub selected: Option<PathBuf>,
    /// Открыт ли выдвижной ящик (Content Drawer)
    pub drawer_open: bool,
    /// Закреплён ли в интерфейсе (не закрывается при клике во Viewport)
    pub pinned: bool,
    items_cache: Vec<BrowserItem>,
    dirty: bool,
    pub status_message: Option<String>,
    /// Загруженные метаданные GLB по AssetId.
    gltf_handles: HashMap<AssetId, Handle<Gltf>>,
    /// Выбранная сцена для каждого GLB.
    selected_scenes: HashMap<AssetId, usize>,
}

impl Default for ContentBrowserState {
    fn default() -> Self {
        let root = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        Self {
            current_dir: root.clone(),
            root_dir: root,
            search: String::new(),
            filter: AssetFilter::All,
            selected: None,
            drawer_open: false,
            pinned: false,
            items_cache: Vec::new(),
            dirty: true,
            status_message: None,
            gltf_handles: HashMap::new(),
            selected_scenes: HashMap::new(),
        }
    }
}

impl ContentBrowserState {
    fn refresh_if_needed(&mut self) {
        if !self.dirty {
            return;
        }
        self.dirty = false;
        self.items_cache.clear();

        let Ok(entries) = fs::read_dir(&self.current_dir) else {
            return;
        };

        for entry in entries.flatten() {
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|n| n.to_str()).map(String::from) else {
                continue;
            };
            if name.starts_with('.') || name == "target" {
                continue;
            }
            let is_dir = path.is_dir();
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.to_ascii_lowercase())
                .unwrap_or_default();

            self.items_cache.push(BrowserItem {
                name,
                path,
                is_dir,
                ext,
            });
        }

        self.items_cache.sort_by(|a, b| {
            b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
    }

    pub fn navigate_to(&mut self, dir: PathBuf) {
        self.current_dir = dir;
        self.selected = None;
        self.dirty = true;
    }
}

#[allow(clippy::too_many_arguments)]
pub fn draw_exclusive(
    ui: &mut egui::Ui,
    state: &mut ContentBrowserState,
    interaction: &ViewportInteraction,
    settings: &LevelSettings,
    cam_tf: Transform,
    cam_cell: CellCoord,
    cmds: &mut Vec<EditorCommand>,
    terrain_cmds: &mut Vec<TerrainCommand>,
    project_cmds: &mut Vec<ProjectCommand>,
    show_drawer_controls: bool,
    content_dir: Option<&Path>,
    registry: Option<&mut AssetRegistry>,
    asset_server: Option<&AssetServer>,
    gltf_assets: Option<&Assets<Gltf>>,
) {
    state.refresh_if_needed();
    let mut import_clicked = false;
    let mut create_prefab_clicked = false;
    let mut registry = registry;

    // Верхняя панель: навигация, фильтры, поиск и кнопка закрепления
    ui.horizontal(|ui| {
        let can_up = state.current_dir != state.root_dir && state.current_dir.parent().is_some();
        if ui.add_enabled(can_up, egui::Button::new("⬆")).on_hover_text("Назад").clicked() {
            if let Some(parent) = state.current_dir.parent() {
                state.navigate_to(parent.to_path_buf());
            }
        }
        if ui.button("🔄").on_hover_text("Обновить").clicked() {
            state.dirty = true;
        }
        if ui.button("📁 Папка...").on_hover_text("Выбрать корневую папку").clicked() {
            if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                state.root_dir = dir.clone();
                state.navigate_to(dir);
            }
        }

        ui.separator();

        if ui
            .add_enabled(
                content_dir.is_some() && registry.is_some(),
                egui::Button::new("⬇ Импортировать"),
            )
            .on_hover_text("Импортировать файлы в Content проекта")
            .clicked()
        {
            import_clicked = true;
        }

        if ui
            .add_enabled(
                content_dir.is_some() && registry.is_some(),
                egui::Button::new("＋ Prefab"),
            )
            .on_hover_text("Создать новый Prefab")
            .clicked()
        {
            create_prefab_clicked = true;
        }

        ui.separator();
        for (f, label) in [
            (AssetFilter::All, "Все"),
            (AssetFilter::Meshes, "🪨 Модели"),
            (AssetFilter::Images, "🖼 Карты"),
            (AssetFilter::Projects, "🗺 .ron"),
        ] {
            if ui.selectable_label(state.filter == f, label).clicked() {
                state.filter = f;
            }
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if show_drawer_controls {
                if ui.button("✖").on_hover_text("Скрыть (Ctrl+Space)").clicked() {
                    state.drawer_open = false;
                }
                let pin_label = if state.pinned { "📌 Закреплено" } else { "📍 Закрепить" };
                if ui.selectable_label(state.pinned, pin_label).clicked() {
                    state.pinned = !state.pinned;
                }
            }

            if !state.search.is_empty() && ui.small_button("×").clicked() {
                state.search.clear();
            }
            ui.add(
                egui::TextEdit::singleline(&mut state.search)
                .hint_text("🔍 Поиск...")
                .desired_width(140.0),
            );
        });
    });

    if import_clicked {
        state.status_message = Some("Открываю окно выбора файлов...".to_string());

        if let (Some(content_dir), Some(registry)) =
            (content_dir, registry.as_deref_mut())
        {
            info!("Импорт: Content = {}", content_dir.display());

            match rfd::FileDialog::new().pick_files() {
                Some(files) => {
                    let mut imported = 0usize;
                    let mut errors = Vec::new();

                    info!("Импорт: выбрано файлов: {}", files.len());

                    for source in files {
                        let kind = detect_asset_kind(&source);

                        info!(
                            "Импорт: файл = {}, тип = {:?}",
                            source.display(),
                            kind
                        );

                        match registry.import_file(content_dir, &source, kind) {
                            Ok(id) => {
                                imported += 1;
                                info!("Импортирован Asset: {:?}", id);
                            }
                            Err(error) => {
                                error!("Ошибка импорта: {error}");
                                errors.push(error);
                            }
                        }
                    }

                    if imported > 0 {
                        state.root_dir = content_dir.to_path_buf();
                        state.navigate_to(content_dir.to_path_buf());
                    }

                    let mut message = format!("Импортировано ресурсов: {imported}");

                    if !errors.is_empty() {
                        message.push_str(&format!(
                            "\nОшибок: {}\n{}",
                            errors.len(),
                            errors.join("\n")
                        ));
                    }

                    state.status_message = Some(message);
                }

                None => {
                    state.status_message =
                        Some("Выбор файлов отменён или окно не вернуло результат.".to_string());

                    warn!("Импорт: FileDialog вернул None");
                }
            }
        } else {
            state.status_message =
                Some("Ошибка: проект или Asset Registry недоступен.".to_string());

            error!("Импорт: отсутствует Content или AssetRegistry");
        }
    }

    if create_prefab_clicked {
        if let (Some(content_dir), Some(registry)) =
            (content_dir, registry.as_deref_mut())
        {
            match create_empty_prefab(content_dir, registry) {
                Ok((path, id)) => {
                    let prefab_dir = path.parent()
                        .unwrap_or(content_dir)
                        .to_path_buf();

                    state.root_dir = content_dir.to_path_buf();
                    state.navigate_to(prefab_dir);

                    state.status_message = Some(format!(
                        "Создан Prefab: {} (ID: {:?})",
                        path.file_name()
                        .and_then(|name| name.to_str())
                        .unwrap_or("Prefab"),
                        id
                    ));
                }
                Err(error) => {
                    state.status_message =
                        Some(format!("Ошибка создания Prefab: {error}"));
                }
            }
        }
    }

    if let Some(message) = &state.status_message {
        ui.label(
            RichText::new(message)
            .small()
            .color(MonuPalette::TEXT_PRIMARY),
        );
    }

    let rel_display = state
        .current_dir
        .strip_prefix(&state.root_dir)
        .unwrap_or(&state.current_dir)
        .display()
        .to_string();
    ui.label(
        RichText::new(format!("📂 ./{}", rel_display.replace('\\', "/")))
        .small()
        .color(MonuPalette::TEXT_MUTED),
    );
    ui.separator();

    let query = state.search.trim().to_ascii_lowercase();
    let mut nav_target: Option<PathBuf> = None;

    egui::ScrollArea::vertical().show(ui, |ui| {
        let card_w = 114.0;
        let card_h = 112.0;
        let spacing = 8.0;
        let cols = ((ui.available_width() + spacing) / (card_w + spacing))
            .floor()
            .max(1.0) as usize;

        let visible_items: Vec<&BrowserItem> = state
            .items_cache
            .iter()
            .filter(|item| {
                (query.is_empty() || item.name.to_ascii_lowercase().contains(&query))
                && (item.is_dir || matches_filter(&item.ext, state.filter))
            })
            .collect();

        for row in visible_items.chunks(cols) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(spacing, spacing);
                for item in row {

                    let asset_id = content_dir
                        .and_then(|root| item.path.strip_prefix(root).ok())
                        .and_then(|relative_path| {
                            registry
                            .as_deref()
                            .and_then(|r| r.id_for_path(relative_path))
                        });

                    let mut scene_options: Option<Vec<(usize, String)>> = None;
                    let mut selected_scene_index = 0usize;

                    if !item.is_dir && matches!(item.ext.as_str(), "glb" | "gltf") {
                        if let (Some(asset_id), Some(asset_server)) = (asset_id, asset_server) {
                            let handle = state
                                .gltf_handles
                                .entry(asset_id)
                                .or_insert_with(|| {
                                    asset_server
                                    .load_builder()
                                    .override_unapproved()
                                    .load::<Gltf>(item.path.clone())
                                })
                                .clone();

                            if let Some(gltf) = gltf_assets.and_then(|assets| assets.get(&handle)) {
                                let options: Vec<(usize, String)> = gltf
                                    .scenes
                                    .iter()
                                    .enumerate()
                                    .map(|(index, scene_handle)| {
                                        let name = gltf
                                            .named_scenes
                                            .iter()
                                            .find(|(_, named_handle)| {
                                                named_handle.id() == scene_handle.id()
                                            })
                                            .map(|(name, _)| name.to_string())
                                            .unwrap_or_else(|| format!("Scene {index}"));

                                        (index, name)
                                    })
                                    .collect();

                                scene_options = Some(options);
                            }

                            selected_scene_index = *state
                                .selected_scenes
                                .entry(asset_id)
                                .or_insert(0);

                            if let Some(options) = &scene_options {
                                if selected_scene_index >= options.len() {
                                    selected_scene_index = 0;
                                    state.selected_scenes.insert(asset_id, 0);
                                }
                            }
                        }
                    }

                    let is_sel = state.selected.as_ref() == Some(&item.path);
                    let (icon, accent) = asset_badge(item);

                    let (rect, resp) =
                        ui.allocate_exact_size(egui::vec2(card_w, card_h), egui::Sense::click());

                    let bg = if is_sel {
                        MonuPalette::BG_WIDGET_HOVER
                    } else if resp.hovered() {
                        MonuPalette::BG_PANEL
                    } else {
                        MonuPalette::BG_DARKEST
                    };
                    let border = if is_sel || resp.hovered() {
                        MonuPalette::ACCENT
                    } else {
                        MonuPalette::BORDER
                    };

                    ui.painter().rect(
                        rect,
                        CornerRadius::same(5),
                        bg,
                        Stroke::new(1.0, border),
                        egui::StrokeKind::Inside,
                    );

                    ui.scope_builder(
                        egui::UiBuilder::new()
                        .max_rect(rect.shrink(6.0))
                        .layout(egui::Layout::top_down(egui::Align::Center)),

                        |ui| {
                            ui.label(RichText::new(icon).size(22.0).color(accent));
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&item.name)
                                    .small()
                                    .color(MonuPalette::TEXT_PRIMARY),
                                )
                                .truncate(),
                            );

                            draw_item_action(
                                ui,
                                item,
                                interaction,
                                settings,
                                cam_tf,
                                cam_cell,
                                cmds,
                                terrain_cmds,
                                project_cmds,
                                &mut nav_target,
                                asset_id,
                                scene_options.as_deref(),
                                &mut selected_scene_index,
                            );

                            if let Some(asset_id) = asset_id {
                                state.selected_scenes.insert(asset_id, selected_scene_index);
                            }

                        },
                    );

                    if resp.clicked() {
                        state.selected = Some(item.path.clone());
                        if item.is_dir {
                            nav_target = Some(item.path.clone());
                        }
                    }
                    if resp.double_clicked() && !item.is_dir {
                        trigger_asset_open(
                            item,
                            interaction,
                            settings,
                            cam_tf,
                            cam_cell,
                            cmds,
                            project_cmds,
                            asset_id,
                            selected_scene_index,
                        );
                    }
                }
            });
            ui.add_space(spacing);
        }
    });


    if let Some(dir) = nav_target {
        state.navigate_to(dir);
    }
}

fn matches_filter(ext: &str, filter: AssetFilter) -> bool {
    match filter {
        AssetFilter::All => true,
        AssetFilter::Meshes => {
            matches!(ext, "obj" | "fbx" | "gltf" | "glb")
        }
        AssetFilter::Images => matches!(ext, "png" | "jpg" | "jpeg"),
        AssetFilter::Projects => ext == "ron",
    }
}

fn asset_badge(item: &BrowserItem) -> (&'static str, Color32) {
    if item.is_dir {
        return ("📁", Color32::from_rgb(230, 180, 75));
    }
    match item.ext.as_str() {
        "prefab" => ("🧩", Color32::from_rgb(180, 145, 230)),
        "obj" | "fbx" | "gltf" | "glb" => {
            ("🪨", Color32::from_rgb(110, 195, 245))
        }
        "png" | "jpg" | "jpeg" => ("🖼", Color32::from_rgb(120, 215, 145)),
        "ron" => ("🗺", MonuPalette::ACCENT),
        _ => ("📄", MonuPalette::TEXT_MUTED),
    }
}

#[allow(clippy::too_many_arguments)]
fn trigger_asset_open(
    item: &BrowserItem,
    interaction: &ViewportInteraction,
    settings: &LevelSettings,
    cam_tf: Transform,
    cam_cell: CellCoord,
    cmds: &mut Vec<EditorCommand>,
    project_cmds: &mut Vec<ProjectCommand>,
    asset_id: Option<AssetId>,
    scene_index: usize,
) {
    match item.ext.as_str() {
        "glb" | "gltf" => {
            let wp = interaction.resolve_spawn_pos(
                settings,
                cam_tf,
                cam_cell,
                15.0,
            );

            let Some(asset_id) = asset_id else {
                warn!("У GLB отсутствует AssetId в Registry");
                return;
            };

            cmds.push(EditorCommand::SpawnGltfAsset {
                asset_id,
                scene_index,
                world_pos: wp,
            });
        }
        "obj" => {
            let wp = interaction.resolve_spawn_pos(settings, cam_tf, cam_cell, 15.0);
            cmds.push(EditorCommand::SpawnObjAsset {
                path: item.path.clone(),
                world_pos: wp,
            });
        }
        "ron" => {
            project_cmds.push(ProjectCommand::LoadProjectFrom(item.path.clone()));
        },
        _ => {} 
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_item_action(
    ui: &mut egui::Ui,
    item: &BrowserItem,
    interaction: &ViewportInteraction,
    settings: &LevelSettings,
    cam_tf: Transform,
    cam_cell: CellCoord,
    cmds: &mut Vec<EditorCommand>,
    terrain_cmds: &mut Vec<TerrainCommand>,
    project_cmds: &mut Vec<ProjectCommand>,
    nav_target: &mut Option<PathBuf>,
    asset_id: Option<AssetId>,
    scene_options: Option<&[(usize, String)]>,
    selected_scene_index: &mut usize,
) {
    if item.is_dir {
        if ui.small_button("Открыть").clicked() {
            *nav_target = Some(item.path.clone());
        }
        return;
    }
    match item.ext.as_str() {
        "glb" | "gltf" => {
            if let Some(options) = scene_options {
                if options.len() > 1 {
                    let selected_name = options
                        .iter()
                        .find(|(index, _)| index == selected_scene_index)
                        .map(|(_, name)| name.as_str())
                        .unwrap_or("Scene 0");

                    egui::ComboBox::from_id_salt(("gltf_scene", asset_id))
                        .selected_text(selected_name)
                        .width(100.0)
                        .show_ui(ui, |ui| {
                            for (index, name) in options {
                                ui.selectable_value(
                                    selected_scene_index,
                                    *index,
                                    name,
                                );
                            }
                        });
                }
            } else {
                ui.weak("Загрузка сцен...");
            }

            if ui.small_button("➕ В сцену").clicked() {
                if let Some(asset_id) = asset_id {
                    let wp = interaction.resolve_spawn_pos(
                        settings,
                        cam_tf,
                        cam_cell,
                        15.0,
                    );

                    cmds.push(EditorCommand::SpawnGltfAsset {
                        asset_id,
                        scene_index: *selected_scene_index,
                        world_pos: wp,
                    });
                } else {
                    warn!("У GLB отсутствует AssetId в Registry");
                }
            }
        }
        "png" | "jpg" | "jpeg" => {
            if ui.small_button("🎭 В штамп").clicked() {
                let name = Path::new(&item.name)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("Stamp")
                    .to_string();
                terrain_cmds.push(TerrainCommand::ImportBrushStamp {
                    name,
                    path: item.path.clone(),
                });
            }
        }
        "ron" => {
            if ui.small_button("📂 Открыть").clicked() {
                trigger_asset_open(
                    item,
                    interaction,
                    settings,
                    cam_tf,
                    cam_cell,
                    cmds,
                    project_cmds,
                    asset_id,
                    0
                );
            }
        }
        _ => {
            ui.weak(format!(".{}", item.ext));
        }
    }
}

/// Создаёт пустой Prefab и регистрирует его в Content.
fn create_empty_prefab(
    content_dir: &Path,
    registry: &mut AssetRegistry,
) -> Result<(PathBuf, AssetId), String> {
    let prefab_dir = content_dir.join("Prefabs");

    fs::create_dir_all(&prefab_dir)
        .map_err(|e| format!("Не удалось создать папку Prefabs: {e}"))?;

    let mut index = 0u32;

    let path = loop {
        let name = if index == 0 {
            "NewPrefab.prefab".to_string()
        } else {
            format!("NewPrefab_{index}.prefab")
        };

        let candidate = prefab_dir.join(name);

        let mut metadata_path = candidate.as_os_str().to_os_string();
        metadata_path.push(".meta.ron");

        if !candidate.exists() && !PathBuf::from(metadata_path).exists() {
            break candidate;
        }

        index += 1;
    };

    let name = path.file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("NewPrefab")
        .to_string();

    let document = PrefabDocument {
        version: PREFAB_FORMAT_VERSION,
        name,
        entities: vec![
            PrefabEntity {
                local_id: 1,
                parent: None,
                name: "Root".to_string(),
                transform: PrefabTransform::default(),
                hidden: false,
                kind: PrefabEntityKind::Empty,
            }
        ],
    };

    document.save(&path)?;

    let relative_path = path.strip_prefix(content_dir)
        .map_err(|e| e.to_string())?;

    match registry.register(
        content_dir,
        relative_path,
        AssetKind::Prefab,
    ) {
        Ok(id) => Ok((path, id)),
        Err(error) => {
            let _ = fs::remove_file(&path);
            Err(error)
        }
    }
}
