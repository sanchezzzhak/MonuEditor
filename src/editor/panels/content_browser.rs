use crate::editor::theme::MonuPalette;
use bevy::math::DVec3;
use crate::engine::commands::EditorCommand;
use crate::engine::interaction::ViewportInteraction;
use crate::engine::project::ProjectCommand;
use crate::engine::settings::LevelSettings;
use crate::engine::terrain::TerrainCommand;
use crate::engine::CellCoord;
use crate::engine::assets::{
    detect_asset_kind, AssetId, AssetKind, AssetRegistry,
};
use crate::engine::prefab::{
    PrefabDocument, PrefabEntity, PrefabEntityKind,
    PrefabTransform, PREFAB_FORMAT_VERSION,
};
use std::fs;
use std::path::{Path, PathBuf};
use bevy::gltf::Gltf;
use std::collections::HashMap;
use bevy::prelude::*;
use bevy_egui::egui::{self, Color32, CornerRadius, RichText, Stroke};


#[derive(Clone, Copy)]
pub struct SpawnContext<'a> {
    pub interaction: &'a ViewportInteraction,
    pub settings: &'a LevelSettings,
    pub cam_tf: Transform,
    pub cam_cell: CellCoord,
}

impl<'a> SpawnContext<'a> {
    pub fn resolve_pos(&self) -> DVec3 {
        self.interaction
        .resolve_spawn_pos(self.settings, self.cam_tf, self.cam_cell, 15.0)
    }
}

pub struct BrowserProps<'a> {
    pub show_drawer_controls: bool,
    pub spawn: SpawnContext<'a>,
    pub cmds: &'a mut Vec<EditorCommand>,
    pub terrain_cmds: &'a mut Vec<TerrainCommand>,
    pub project_cmds: &'a mut Vec<ProjectCommand>,
    pub content_dir: Option<&'a Path>,
    pub registry: Option<&'a mut AssetRegistry>,
    pub asset_server: Option<&'a AssetServer>,
    pub gltf_assets: Option<&'a Assets<Gltf>>,
}

struct CardProps<'a> {
    item: &'a BrowserItem,
    asset_id: Option<AssetId>,
    scene_options: Option<&'a [(usize, String)]>,
    selected_scene_index: &'a mut usize,
    nav_target: &'a mut Option<PathBuf>,
}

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
    /// AssetId Prefab, который запросили открыть.
    pub open_prefab: Option<AssetId>,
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
            open_prefab: None,
        }
    }
}

impl ContentBrowserState {

    fn draw_grid(&mut self, ui: &mut egui::Ui, props: &mut BrowserProps) {
        let query = self.search.trim().to_ascii_lowercase();
        let mut nav_target: Option<PathBuf> = None;

        let visible_items: Vec<BrowserItem> = self
            .items_cache
            .iter()
            .filter(|item| {
                (query.is_empty() || item.name.to_ascii_lowercase().contains(&query))
                && (item.is_dir || matches_filter(&item.ext, self.filter))
            })
            .cloned()
            .collect();

        egui::ScrollArea::vertical().show(ui, |ui| {
            let card_w = 114.0;
            let card_h = 112.0;
            let spacing = 8.0;
            let cols = ((ui.available_width() + spacing) / (card_w + spacing))
                .floor()
                .max(1.0) as usize;

            for row in visible_items.chunks(cols) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(spacing, spacing);
                    for item in row {
                        self.draw_card(
                            ui,
                            item,
                            props,
                            &mut nav_target,
                            egui::vec2(card_w, card_h),
                        );
                    }
                });
                ui.add_space(spacing);
            }
        });

        if let Some(dir) = nav_target {
            self.navigate_to(dir);
        }
    }

    fn draw_card(
        &mut self,
        ui: &mut egui::Ui,
        item: &BrowserItem,
        props: &mut BrowserProps,
        nav_target: &mut Option<PathBuf>,
        size: egui::Vec2,
    ) {
        let asset_id = props
            .content_dir
            .and_then(|root| item.path.strip_prefix(root).ok())
            .and_then(|rel| props.registry.as_deref().and_then(|r| r.id_for_path(rel)));

        let scene_options = self.resolve_gltf_scenes(item, asset_id, props);
        let mut selected_scene_index = asset_id
            .map(|id| *self.selected_scenes.entry(id).or_insert(0))
            .unwrap_or(0);

        if let (Some(id), Some(options)) = (asset_id, &scene_options) {
            if selected_scene_index >= options.len() {
                selected_scene_index = 0;
                self.selected_scenes.insert(id, 0);
            }
        }

        let is_sel = self.selected.as_ref() == Some(&item.path);
        let (icon, accent) = asset_badge(item);
        let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());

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

                let mut card = CardProps {
                    item,
                    asset_id,
                    scene_options: scene_options.as_deref(),
                    selected_scene_index: &mut selected_scene_index,
                    nav_target,
                };

                draw_item_action(ui, props, &mut card);

                if let Some(id) = asset_id {
                    self.selected_scenes.insert(id, selected_scene_index);
                }
            },
        );

        if resp.clicked() {
            self.selected = Some(item.path.clone());
            if item.is_dir {
                *nav_target = Some(item.path.clone());
            }
        }

        if resp.double_clicked() && !item.is_dir {
            if item.ext == "prefab" {
                if let Some(id) = asset_id {
                    self.open_prefab = Some(id);
                } else {
                    warn!("У Prefab отсутствует AssetId в Registry");
                }
            } else {
                trigger_asset_open(item, props, asset_id, selected_scene_index);
            }
        }

    }

    fn resolve_gltf_scenes(
        &mut self,
        item: &BrowserItem,
        asset_id: Option<AssetId>,
        props: &BrowserProps,
    ) -> Option<Vec<(usize, String)>> {
        if item.is_dir || !matches!(item.ext.as_str(), "glb" | "gltf") {
            return None;
        }
        let (asset_id, asset_server) = (asset_id?, props.asset_server?);

        let handle = self
            .gltf_handles
            .entry(asset_id)
            .or_insert_with(|| {
                asset_server
                .load_builder()
                .override_unapproved()
                .load::<Gltf>(item.path.clone())
            })
            .clone();

        let gltf = props.gltf_assets?.get(&handle)?;
        let options = gltf
            .scenes
            .iter()
            .enumerate()
            .map(|(index, scene_handle)| {
                let name = gltf
                    .named_scenes
                    .iter()
                    .find(|(_, named_handle)| named_handle.id() == scene_handle.id())
                    .map(|(name, _)| name.to_string())
                    .unwrap_or_else(|| format!("Scene {index}"));
                (index, name)
            })
            .collect();

        Some(options)
    }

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

    fn draw_top_bar(&mut self, ui: &mut egui::Ui, props: &BrowserProps) -> (bool, bool) {
        let mut import_clicked = false;
        let mut create_prefab_clicked = false;
        let has_project = props.content_dir.is_some() && props.registry.is_some();

        ui.horizontal(|ui| {
            let can_up = self.current_dir != self.root_dir && self.current_dir.parent().is_some();
            if ui.add_enabled(can_up, egui::Button::new("⬆")).on_hover_text("Назад").clicked() {
                if let Some(parent) = self.current_dir.parent() {
                    self.navigate_to(parent.to_path_buf());
                }
            }
            if ui.button("🔄").on_hover_text("Обновить").clicked() {
                self.dirty = true;
            }
            if ui.button("📁 Папка...").on_hover_text("Выбрать корневую папку").clicked() {
                if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                    self.root_dir = dir.clone();
                    self.navigate_to(dir);
                }
            }

            ui.separator();

            if ui
                .add_enabled(has_project, egui::Button::new("⬇ Импортировать"))
                .on_hover_text("Импортировать файлы в Content проекта")
                .clicked()
            {
                import_clicked = true;
            }

            if ui
                .add_enabled(has_project, egui::Button::new("＋ Prefab"))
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
                if ui.selectable_label(self.filter == f, label).clicked() {
                    self.filter = f;
                }
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if props.show_drawer_controls {
                    if ui.button("✖").on_hover_text("Скрыть (Ctrl+Space)").clicked() {
                        self.drawer_open = false;
                    }
                    let pin_label = if self.pinned { "📌 Закреплено" } else { "📍 Закрепить" };
                    if ui.selectable_label(self.pinned, pin_label).clicked() {
                        self.pinned = !self.pinned;
                    }
                }

                if !self.search.is_empty() && ui.small_button("×").clicked() {
                    self.search.clear();
                }
                ui.add(
                    egui::TextEdit::singleline(&mut self.search)
                    .hint_text("🔍 Поиск...")
                    .desired_width(140.0),
                );
            });
        });

        (import_clicked, create_prefab_clicked)
    }

    fn handle_import(&mut self, content_dir: Option<&Path>, registry: Option<&mut AssetRegistry>) {
        self.status_message = Some("Открываю окно выбора файлов...".to_string());

        let (Some(content_dir), Some(registry)) = (content_dir, registry) else {
            self.status_message = Some("Ошибка: проект или Asset Registry недоступен.".to_string());
            error!("Импорт: отсутствует Content или AssetRegistry");
            return;
        };

        info!("Импорт: Content = {}", content_dir.display());

        match rfd::FileDialog::new().pick_files() {
            Some(files) => {
                let mut imported = 0usize;
                let mut errors = Vec::new();
                info!("Импорт: выбрано файлов: {}", files.len());

                for source in files {
                    let kind = detect_asset_kind(&source);
                    info!("Импорт: файл = {}, тип = {:?}", source.display(), kind);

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
                    self.root_dir = content_dir.to_path_buf();
                    self.navigate_to(content_dir.to_path_buf());
                }

                let mut message = format!("Импортировано ресурсов: {imported}");
                if !errors.is_empty() {
                    message.push_str(&format!("\nОшибок: {}\n{}", errors.len(), errors.join("\n")));
                }
                self.status_message = Some(message);
            }
            None => {
                self.status_message =
                    Some("Выбор файлов отменён или окно не вернуло результат.".to_string());
                warn!("Импорт: FileDialog вернул None");
            }
        }
    }

    fn handle_create_prefab(
        &mut self,
        content_dir: Option<&Path>,
        registry: Option<&mut AssetRegistry>,
    ) {
        let (Some(content_dir), Some(registry)) = (content_dir, registry) else {
            return;
        };

        match create_empty_prefab(content_dir, registry) {
            Ok((path, id)) => {
                let prefab_dir = path.parent().unwrap_or(content_dir).to_path_buf();
                self.root_dir = content_dir.to_path_buf();
                self.navigate_to(prefab_dir);

                self.status_message = Some(format!(
                    "Создан Prefab: {} (ID: {:?})",
                    path.file_name().and_then(|n| n.to_str()).unwrap_or("Prefab"),
                    id
                ));
            }
            Err(error) => {
                self.status_message = Some(format!("Ошибка создания Prefab: {error}"));
            }
        }
    }

    fn draw_status_and_breadcrumbs(&self, ui: &mut egui::Ui) {
        if let Some(message) = &self.status_message {
            ui.label(
                RichText::new(message)
                .small()
                .color(MonuPalette::TEXT_PRIMARY),
            );
        }

        let rel_display = self
            .current_dir
            .strip_prefix(&self.root_dir)
            .unwrap_or(&self.current_dir)
            .display()
            .to_string();

        ui.label(
            RichText::new(format!("📂 ./{}", rel_display.replace('\\', "/")))
            .small()
            .color(MonuPalette::TEXT_MUTED),
        );
    }
}

#[allow(clippy::too_many_arguments)]
pub fn draw_exclusive(
    ui: &mut egui::Ui,
    state: &mut ContentBrowserState,
    mut props: BrowserProps,
) {
    state.refresh_if_needed();

    let (import_clicked, create_prefab_clicked) = state.draw_top_bar(ui, &props);

    if import_clicked {
        state.handle_import(props.content_dir, props.registry.as_deref_mut());
    }
    if create_prefab_clicked {
        state.handle_create_prefab(props.content_dir, props.registry.as_deref_mut());
    }

    state.draw_status_and_breadcrumbs(ui);
    ui.separator();

    state.draw_grid(ui, &mut props);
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
        "mmat" | "mmi" => ("🎨", Color32::from_rgb(235, 140, 95)),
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
    props: &mut BrowserProps,
    asset_id: Option<AssetId>,
    scene_index: usize,
) {
    match item.ext.as_str() {
        "glb" | "gltf" => {
            let Some(asset_id) = asset_id else {
                warn!("У GLB отсутствует AssetId в Registry");
                return;
            };
            props.cmds.push(EditorCommand::SpawnGltfAsset {
                asset_id,
                scene_index,
                world_pos: props.spawn.resolve_pos(),
            });
        }
        "obj" => {
            props.cmds.push(EditorCommand::SpawnObjAsset {
                path: item.path.clone(),
                world_pos: props.spawn.resolve_pos(),
            });
        }
        "ron" => {
            props
                .project_cmds
                .push(ProjectCommand::LoadProjectFrom(item.path.clone()));
        }
        _ => {}
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_item_action(ui: &mut egui::Ui, props: &mut BrowserProps, card: &mut CardProps) {
    if card.item.is_dir {
        if ui.small_button("Открыть").clicked() {
            *card.nav_target = Some(card.item.path.clone());
        }
        return;
    }

    match card.item.ext.as_str() {
        "glb" | "gltf" => {
            if let Some(options) = card.scene_options {
                if options.len() > 1 {
                    let selected_name = options
                        .iter()
                        .find(|(index, _)| index == card.selected_scene_index)
                        .map(|(_, name)| name.as_str())
                        .unwrap_or("Scene 0");

                    egui::ComboBox::from_id_salt(("gltf_scene", card.asset_id))
                        .selected_text(selected_name)
                        .width(100.0)
                        .show_ui(ui, |ui| {
                            for (index, name) in options {
                                ui.selectable_value(card.selected_scene_index, *index, name);
                            }
                        });
                }
            } else {
                ui.weak("Загрузка сцен...");
            }

            if ui.small_button("➕ В сцену").clicked() {
                trigger_asset_open(card.item, props, card.asset_id, *card.selected_scene_index);
            }
        }
        "png" | "jpg" | "jpeg" => {
            if ui.small_button("🎭 В штамп").clicked() {
                let name = Path::new(&card.item.name)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("Stamp")
                    .to_string();
                props.terrain_cmds.push(TerrainCommand::ImportBrushStamp {
                    name,
                    path: card.item.path.clone(),
                });
            }
        }
        "mmat" => {
            ui.weak("Master Mat");
        }
        "mmi" => {
            ui.weak("Mat Instance");
        }
        "ron" => {
            if ui.small_button("📂 Открыть").clicked() {
                trigger_asset_open(card.item, props, card.asset_id, 0);
            }
        }
        _ => {
            ui.weak(format!(".{}", card.item.ext));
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
