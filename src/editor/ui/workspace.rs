
use std::collections::BTreeMap;
use std::path::PathBuf;

use bevy::prelude::Resource;
use egui_dock::{DockState, NodeIndex};

// -----------------------------------------------------------------------------
// Workspace types
// -----------------------------------------------------------------------------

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
            Self::Level => "Level Editor",
            Self::Terrain => "Terrain Editor",
            Self::Material => "Material Editor",
            Self::Prefab => "Prefab Editor",
            Self::Animation => "Animation Editor",
        }
    }
}

// -----------------------------------------------------------------------------
// Dock tabs
// -----------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EditorTab {
    Viewport,
    Hierarchy,
    Inspector,
    Output,

    TerrainTools,
    TerrainLayers,
    Heightmap,

    MaterialGraph,
    MaterialParameters,
    MaterialPreview,
    MaterialOutput,

    PrefabComponents,
    PrefabParameters,

    AnimationTimeline,
    AnimationGraph,
    Skeleton,
}

impl EditorTab {
    pub fn title(self) -> &'static str {
        match self {
            Self::Viewport => "Viewport",
            Self::Hierarchy => "Hierarchy",
            Self::Inspector => "Inspector",
            Self::Output => "Output",

            Self::TerrainTools => "Terrain Tools",
            Self::TerrainLayers => "Terrain Layers",
            Self::Heightmap => "Heightmap",

            Self::MaterialGraph => "Material Graph",
            Self::MaterialParameters => "Parameters",
            Self::MaterialPreview => "Preview",
            Self::MaterialOutput => "Material Output",

            Self::PrefabComponents => "Components",
            Self::PrefabParameters => "Prefab Parameters",

            Self::AnimationTimeline => "Timeline",
            Self::AnimationGraph => "Animation Graph",
            Self::Skeleton => "Skeleton",
        }
    }
}

// -----------------------------------------------------------------------------
// Workspace dock
// -----------------------------------------------------------------------------

pub struct WorkspaceDock {
    pub state: DockState<EditorTab>,
}

impl WorkspaceDock {
    fn new(tabs: Vec<EditorTab>) -> Self {
        Self {
            state: DockState::new(tabs),
        }
    }

    fn level() -> Self {
        let mut dock = Self::new(vec![EditorTab::Viewport]);
        let surface = dock.state.main_surface_mut();

        let [viewport, _hierarchy] =
            surface.split_left(
                NodeIndex::root(),
                0.22,
                vec![EditorTab::Hierarchy],
            );

        let [viewport, _inspector] =
            surface.split_right(
                viewport,
                0.75,
                vec![EditorTab::Inspector],
            );

        surface.split_below(
            viewport,
            0.75,
            vec![EditorTab::Output],
        );

        dock
    }

    fn terrain() -> Self {
        let mut dock = Self::new(vec![EditorTab::Viewport]);
        let surface = dock.state.main_surface_mut();

        let [viewport, _tools] =
            surface.split_left(
                NodeIndex::root(),
                0.23,
                vec![EditorTab::TerrainTools],
            );

        let [viewport, _layers] =
            surface.split_right(
                viewport,
                0.75,
                vec![EditorTab::TerrainLayers],
            );

        surface.split_below(
            viewport,
            0.72,
            vec![EditorTab::Heightmap],
        );

        dock
    }

    fn material() -> Self {
        let mut dock = Self::new(vec![EditorTab::MaterialGraph]);
        let surface = dock.state.main_surface_mut();

        let [graph, _parameters] =
            surface.split_left(
                NodeIndex::root(),
                0.22,
                vec![EditorTab::MaterialParameters],
            );

        let [graph, _preview] =
            surface.split_right(
                graph,
                0.75,
                vec![EditorTab::MaterialPreview],
            );

        surface.split_below(
            graph,
            0.72,
            vec![EditorTab::MaterialOutput],
        );

        dock
    }

    fn prefab() -> Self {
        let mut dock = Self::new(vec![EditorTab::Viewport]);
        let surface = dock.state.main_surface_mut();

        let [viewport, _hierarchy] =
            surface.split_left(
                NodeIndex::root(),
                0.22,
                vec![EditorTab::Hierarchy],
            );

        let [viewport, _inspector] =
            surface.split_right(
                viewport,
                0.75,
                vec![EditorTab::Inspector],
            );

        surface.split_below(
            viewport,
            0.75,
            vec![EditorTab::PrefabComponents],
        );

        dock
    }

    fn animation() -> Self {
        let mut dock = Self::new(vec![EditorTab::AnimationGraph]);
        let surface = dock.state.main_surface_mut();

        let [graph, _skeleton] =
            surface.split_left(
                NodeIndex::root(),
                0.22,
                vec![EditorTab::Skeleton],
            );

        surface.split_below(
            graph,
            0.70,
            vec![EditorTab::AnimationTimeline],
        );

        dock
    }
}

// -----------------------------------------------------------------------------
// Workspace manager
// -----------------------------------------------------------------------------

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
            active: WorkspaceKind::Level,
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

// -----------------------------------------------------------------------------
// Independent global windows
// -----------------------------------------------------------------------------

#[derive(Debug)]
pub struct ContentBrowserInstance {
    pub id: u64,
    pub open: bool,
    pub current_path: PathBuf,
    pub search: String,
}

impl ContentBrowserInstance {
    fn new(id: u64) -> Self {
        Self {
            id,
            open: true,
            current_path: PathBuf::new(),
            search: String::new(),
        }
    }
}

#[derive(Resource)]
pub struct GlobalEditorWindows {
    pub content_browsers: Vec<ContentBrowserInstance>,
    next_content_browser_id: u64,
}

impl Default for GlobalEditorWindows {
    fn default() -> Self {
        Self {
            content_browsers: vec![ContentBrowserInstance::new(1)],
            next_content_browser_id: 2,
        }
    }
}

impl GlobalEditorWindows {
    pub fn open_content_browser(&mut self) -> u64 {
        let id = self.next_content_browser_id;
        self.next_content_browser_id += 1;

        self.content_browsers
            .push(ContentBrowserInstance::new(id));

        id
    }

    pub fn close_content_browser(&mut self, id: u64) {
        if let Some(browser) = self.content_browsers.iter_mut().find(|b| b.id == id) {
            browser.open = false;
        }
    }
}

