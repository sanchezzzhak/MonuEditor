use bevy::prelude::*;
use bevy::math::DVec3;
use egui_dock::DockState;
use std::collections::HashMap;

#[derive(Debug, Clone, Copy)]
pub struct CameraBookmark {
    pub world_pos: DVec3,
    pub rotation: Quat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum EditorMode {
    #[default]
    Terrain,
    Blueprint,
    Materials,
    Animation,
    Vfx,
    Plugins,
}

impl EditorMode {
    pub const ALL: [EditorMode; 6] = [
        EditorMode::Terrain,
        EditorMode::Blueprint,
        EditorMode::Materials,
        EditorMode::Animation,
        EditorMode::Vfx,
        EditorMode::Plugins,
    ];

    pub fn loc_key(self) -> &'static str {
        match self {
            EditorMode::Terrain => "mode.terrain",
            EditorMode::Blueprint => "mode.blueprint",
            EditorMode::Materials => "mode.materials",
            EditorMode::Animation => "mode.animation",
            EditorMode::Vfx => "mode.vfx",
            EditorMode::Plugins => "mode.plugins",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            EditorMode::Terrain => "Terrain",
            EditorMode::Blueprint => "Blueprint",
            EditorMode::Materials => "Materials",
            EditorMode::Animation => "Animation",
            EditorMode::Vfx => "VFX",
            EditorMode::Plugins => "Plugins",
        }
    }

    pub fn icon(self) -> bevy_egui::egui::ImageSource<'static> {
        use crate::editor::theme::icons::EditorIcons;
        match self {
            EditorMode::Terrain => EditorIcons::TERRAIN,
            EditorMode::Blueprint => EditorIcons::BLUEPRINT,
            EditorMode::Materials => EditorIcons::MATERIALS,
            EditorMode::Animation => EditorIcons::ANIMATION,
            EditorMode::Vfx => EditorIcons::VFX,
            EditorMode::Plugins => EditorIcons::PLUGINS,
        }
    }
}


#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EditorTab {
    Viewport,
    Tools,
    PrefabStage,
    TerrainManager,
    CaveEditor,
    LevelOutliner,
    LevelDetails,
    MaterialDetails,
    PrefabOutliner,
    PrefabDetails,
    WorldSettings,
    ContentBrowser,
    MaskEditor,
    HeightmapPreview,
    Minimap,
    BlueprintGraph,
    MaterialGraph,
    LevelManager,
}


impl EditorTab {
    pub const ALL: [EditorTab; 18] = [
        EditorTab::Viewport,
        EditorTab::PrefabStage,
        EditorTab::Tools,
        EditorTab::CaveEditor,
        EditorTab::LevelOutliner,
        EditorTab::LevelDetails,
        EditorTab::MaterialDetails,
        EditorTab::PrefabOutliner,
        EditorTab::PrefabDetails,
        EditorTab::WorldSettings,
        EditorTab::ContentBrowser,
        EditorTab::MaskEditor,
        EditorTab::HeightmapPreview,
        EditorTab::Minimap,
        EditorTab::BlueprintGraph,
        EditorTab::MaterialGraph,
        EditorTab::TerrainManager,
        EditorTab::LevelManager,
    ];

    pub fn label(self) -> &'static str {
        match self {
            EditorTab::Viewport => "Viewport",
            EditorTab::Tools => "Tools",
            EditorTab::PrefabStage => "Prefab Stage",
            EditorTab::CaveEditor => "Cave Sculptor",
            EditorTab::LevelOutliner => "World Outliner",
            EditorTab::LevelDetails => "Details",
            EditorTab::MaterialDetails => "Material Details",
            EditorTab::PrefabOutliner => "Prefab Outliner",
            EditorTab::PrefabDetails => "Prefab Details",
            EditorTab::WorldSettings => "World Settings",
            EditorTab::ContentBrowser => "Content / Textures",
            EditorTab::MaskEditor => "Mask Editor",
            EditorTab::HeightmapPreview => "Heightmap Preview",
            EditorTab::Minimap => "Navigation",
            EditorTab::BlueprintGraph => "Blueprint Graph",
            EditorTab::MaterialGraph => "Material Graph",
            EditorTab::TerrainManager => "Terrain Manager",
            EditorTab::LevelManager => "Level Manager",
        }
    }

    pub fn loc_key(self) -> &'static str {
        match self {
            EditorTab::Viewport => "panel.viewport",
            EditorTab::Tools => "panel.tools",
            EditorTab::PrefabStage => "Prefab Stage",
            EditorTab::CaveEditor => "panel.cave_editor",
            EditorTab::LevelOutliner => "panel.outliner",
            EditorTab::LevelDetails => "panel.details",
            EditorTab::MaterialDetails => "material.details",
            EditorTab::PrefabOutliner => "Prefab Outliner",
            EditorTab::PrefabDetails => "Prefab Details",
            EditorTab::WorldSettings => "panel.world_settings",
            EditorTab::ContentBrowser => "panel.content_browser",
            EditorTab::MaskEditor => "panel.mask_editor",
            EditorTab::HeightmapPreview => "panel.heightmap_preview",
            EditorTab::Minimap => "panel.navigation",
            EditorTab::BlueprintGraph => "panel.blueprint_graph",
            EditorTab::MaterialGraph => "panel.material_graph",
            EditorTab::TerrainManager => "panel.terrain_manager",
            EditorTab::LevelManager => "panel.level_manager",
        }
    }


}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WorkspaceKind {
    #[default]
    Level,
    Prefab,
}

#[derive(Resource)]
pub struct EditorUiState {
    pub active_mode: EditorMode,
    pub workspaces: HashMap<EditorMode, DockState<EditorTab>>,
    pub pointer_over_ui: bool,
    pub bookmarks: [Option<CameraBookmark>; 10],
    pub show_create_level_dialog: bool,
    pub new_level_name: String,
    pub active_workspace: WorkspaceKind,
    pub prefab_workspace: DockState<EditorTab>,
    pub level_camera: Option<CameraBookmark>,
    pub prefab_camera: Option<CameraBookmark>,
}

impl Default for EditorUiState {
    fn default() -> Self {
        let mut workspaces = HashMap::new();
        let default_mode = EditorMode::default();
        workspaces.insert(
            default_mode,
            crate::editor::workspaces::build_default_workspace(default_mode),
        );

        Self {
            active_mode: default_mode,
            workspaces,
            pointer_over_ui: false,
            bookmarks: [None; 10],
            show_create_level_dialog: false,
            new_level_name: String::new(),
            active_workspace: WorkspaceKind::Level,
            prefab_workspace: crate::editor::workspaces::build_prefab_workspace(),
            level_camera: None,
            prefab_camera: None,
        }
    }
}

impl EditorUiState {
    pub fn current_dock_mut(&mut self) -> &mut DockState<EditorTab> {
        match self.active_workspace {
            WorkspaceKind::Level => {
                let mode = self.active_mode;
                self.workspaces
                .entry(mode)
                .or_insert_with(|| crate::editor::workspaces::build_default_workspace(mode))
            }
            WorkspaceKind::Prefab => &mut self.prefab_workspace,
        }
    }

    pub fn switch_workspace(
        &mut self,
        dock: &mut DockState<EditorTab>,
        target: WorkspaceKind,
        current_camera: CameraBookmark,
    ) -> Option<CameraBookmark> {
        if self.active_workspace == target {
            return None;
        }

        // Сохраняем камеру текущего рабочего пространства.
        match self.active_workspace {
            WorkspaceKind::Level => {
                self.level_camera = Some(current_camera);
            }
            WorkspaceKind::Prefab => {
                self.prefab_camera = Some(current_camera);
            }
        }

        // Восстанавливаем камеру целевого пространства.
        let target_camera = match target {
            WorkspaceKind::Level => {
                let camera = self.level_camera.unwrap_or(current_camera);
                self.level_camera = Some(camera);
                camera
            }
            WorkspaceKind::Prefab => {
                let camera = self.prefab_camera.unwrap_or(current_camera);
                self.prefab_camera = Some(camera);
                camera
            }
        };

        let mode = self.active_mode;

        match target {
            WorkspaceKind::Prefab => {
                let level_slot = self.workspaces
                    .entry(mode)
                    .or_insert_with(|| crate::editor::workspaces::build_default_workspace(mode));

                let prefab_dock = std::mem::replace(
                    &mut self.prefab_workspace,
                    DockState::new(vec![]),
                );

                *level_slot = std::mem::replace(dock, prefab_dock);
            }
            WorkspaceKind::Level => {
                let level_slot = self.workspaces
                    .entry(mode)
                    .or_insert_with(|| crate::editor::workspaces::build_default_workspace(mode));

                let level_dock = std::mem::replace(
                    level_slot,
                    DockState::new(vec![]),
                );

                self.prefab_workspace = std::mem::replace(dock, level_dock);
            }
        }

        self.active_workspace = target;

        Some(target_camera)
    }

    pub fn open_or_focus_in_dock(dock: &mut DockState<EditorTab>, tab: EditorTab) {
        if let Some(location) = dock.find_tab(&tab) {
            let _ = dock.set_active_tab(location);
            return;
        }

        // Prefab Stage открываем рядом с Viewport.
        if tab == EditorTab::PrefabStage {
            if let Some(location) = dock.find_tab(&EditorTab::Viewport) {
                dock.set_focused_node_and_surface(location.node_path());
                dock.push_to_focused_leaf(tab);
                return;
            }
        }

        // Остальные вкладки открываем по старым правилам.
        dock.push_to_first_leaf(tab);
    }
}
