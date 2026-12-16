pub use super::content_browser::{
    ContentBrowserInstance,
    GlobalEditorWindows,
};

pub use super::workspace_state::{
    EditorTab,
    WorkspaceDock,
    WorkspaceKind,
    WorkspaceManager,
};
use std::collections::BTreeMap;
use std::path::PathBuf;

use bevy::prelude::Resource;
use egui_dock::{DockState, NodeIndex};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum WorkspaceKind {
    Level,
    Terrain,
    Material,
    Prefab,
    Animation,
}

impl WorkspaceKind {
    pub fn title(self) -> &'static str {
        match self {
            Self::Level => "Level",
            Self::Terrain => "Terrain",
            Self::Material => "Materials",
            Self::Prefab => "Prefab",
            Self::Animation => "Animation",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EditorTab {
    Viewport,
    Output,

    LevelManager,
    TerrainTools,
    TerrainManager,
    CaveEditor,

    WorldOutliner,
    Details,
    WorldSettings,

    MaskEditor,
    HeightmapPreview,
    Navigation,

    PrefabStage,
    PrefabOutliner,
    PrefabDetails,

    MaterialGraph,
    MaterialParameters,
    MaterialPreview,
    MaterialOutput,

    AnimationGraph,
    AnimationTimeline,
    Skeleton,
}

impl EditorTab {
    pub fn title(self) -> &'static str {
        match self {
            Self::Viewport => "Viewport",
            Self::Output => "Output",

            Self::LevelManager => "Level Manager",
            Self::TerrainTools => "Terrain Tools",
            Self::TerrainManager => "Terrain Manager",
            Self::CaveEditor => "Cave Sculptor",

            Self::WorldOutliner => "World Outliner",
            Self::Details => "Details",
            Self::WorldSettings => "World Settings",

            Self::MaskEditor => "Mask Editor",
            Self::HeightmapPreview => "Heightmap Preview",
            Self::Navigation => "Navigation",

            Self::PrefabStage => "Prefab Stage",
            Self::PrefabOutliner => "Prefab Outliner",
            Self::PrefabDetails => "Prefab Details",

            Self::MaterialGraph => "Material Graph",
            Self::MaterialParameters => "Parameters",
            Self::MaterialPreview => "Preview",
            Self::MaterialOutput => "Material Output",

            Self::AnimationGraph => "Animation Graph",
            Self::AnimationTimeline => "Timeline",
            Self::Skeleton => "Skeleton",
        }
    }
}

pub struct WorkspaceDock {
    pub state: DockState<EditorTab>,
}

impl WorkspaceDock {
    fn level() -> Self {
        let mut dock = DockState::new(vec![EditorTab::Viewport]);
        let surface = dock.main_surface_mut();

        let [center, bottom] =
            surface.split_below(
                NodeIndex::root(),
                0.78,
                vec![EditorTab::Output],
            );

        let [center, right] =
            surface.split_right(
                center,
                0.79,
                vec![EditorTab::WorldOutliner],
            );

        surface.split_below(
            right,
            0.40,
            vec![EditorTab::Details, EditorTab::WorldSettings],
        );

        surface.split_left(
            center,
            0.22,
            vec![EditorTab::LevelManager],
        );

        let _ = bottom;

        WorkspaceDock {
            state: dock,
        }
    }

    fn terrain() -> Self {
        let mut dock = DockState::new(vec![EditorTab::Viewport]);
        let surface = dock.main_surface_mut();

        let [center, bottom] =
            surface.split_below(
                NodeIndex::root(),
                0.78,
                vec![EditorTab::MaskEditor],
            );

        let [_mask, bottom_right] =
            surface.split_right(
                bottom,
                0.50,
                vec![EditorTab::HeightmapPreview],
            );

        surface.split_right(
            bottom_right,
            0.50,
            vec![EditorTab::Navigation],
        );

        let [center, right] =
            surface.split_right(
                center,
                0.79,
                vec![EditorTab::WorldOutliner],
            );

        surface.split_below(
            right,
            0.40,
            vec![EditorTab::Details, EditorTab::WorldSettings],
        );

        surface.split_left(
            center,
            0.22,
            vec![
                EditorTab::TerrainTools,
                EditorTab::TerrainManager,
                EditorTab::CaveEditor,
            ],
        );

        WorkspaceDock {
            state: dock,
        }
    }

    fn prefab() -> Self {
        let mut dock = DockState::new(vec![EditorTab::PrefabStage]);
        let surface = dock.main_surface_mut();

        let [center, right] =
            surface.split_right(
                NodeIndex::root(),
                0.77,
                vec![EditorTab::PrefabDetails],
            );

        surface.split_left(
            center,
            0.22,
            vec![EditorTab::PrefabOutliner],
        );

        let _ = right;
        WorkspaceDock {
            state: dock,
        }
    }

    fn material() -> Self {
        let mut dock = DockState::new(vec![EditorTab::MaterialGraph]);
        let surface = dock.main_surface_mut();

        let [center, bottom] =
            surface.split_below(
                NodeIndex::root(),
                0.75,
                vec![EditorTab::MaterialOutput],
            );

        surface.split_right(
            center,
            0.78,
            vec![EditorTab::MaterialPreview],
        );

        surface.split_left(
            center,
            0.22,
            vec![EditorTab::MaterialParameters],
        );

        let _ = bottom;
        WorkspaceDock {
            state: dock,
        }
    }

    fn animation() -> Self {
        let mut dock = DockState::new(vec![EditorTab::AnimationGraph]);
        let surface = dock.main_surface_mut();

        let [center, bottom] =
            surface.split_below(
                NodeIndex::root(),
                0.68,
                vec![EditorTab::AnimationTimeline],
            );

        surface.split_left(
            center,
            0.22,
            vec![EditorTab::Skeleton],
        );

        let _ = bottom;
        WorkspaceDock {
            state: dock,
        }
    }
}

#[derive(Resource)]
pub struct WorkspaceManager {
    pub active: WorkspaceKind,
    pub workspaces: BTreeMap<WorkspaceKind, WorkspaceDock>,
}

impl Default for WorkspaceManager {
    fn default() -> Self {
        let mut workspaces = BTreeMap::new();

        workspaces.insert(WorkspaceKind::Level, WorkspaceDock::level());
        workspaces.insert(WorkspaceKind::Terrain, WorkspaceDock::terrain());
        workspaces.insert(WorkspaceKind::Material, WorkspaceDock::material());
        workspaces.insert(WorkspaceKind::Prefab, WorkspaceDock::prefab());
        workspaces.insert(WorkspaceKind::Animation, WorkspaceDock::animation());

        Self {
            active: WorkspaceKind::Terrain,
            workspaces,
        }
    }
}

impl WorkspaceManager {
    pub fn active_dock_mut(&mut self) -> &mut DockState<EditorTab> {
        &mut self.workspaces
        .get_mut(&self.active)
        .expect("Active workspace must exist")
        .state
    }

    pub fn switch_to(&mut self, workspace: WorkspaceKind) {
        if self.workspaces.contains_key(&workspace) {
            self.active = workspace;
        }
    }
}

