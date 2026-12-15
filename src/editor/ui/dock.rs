
use bevy::prelude::Resource;
use egui_dock::{DockState, NodeIndex, Style};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EditorTab {
    Viewport,
    Hierarchy,
    Inspector,
    ContentBrowser,
    Output,
    Terrain,
    WorldSettings,
}

impl EditorTab {
    pub fn title(self) -> &'static str {
        match self {
            Self::Viewport => "Viewport",
            Self::Hierarchy => "Hierarchy",
            Self::Inspector => "Inspector",
            Self::ContentBrowser => "Content Browser",
            Self::Output => "Output",
            Self::Terrain => "Terrain",
            Self::WorldSettings => "World Settings",
        }
    }
}

#[derive(Resource)]
pub struct EditorDockState {
    pub dock: DockState<EditorTab>,
    pub style: Style,
}

impl Default for EditorDockState {
    fn default() -> Self {
        let mut dock = DockState::new(vec![EditorTab::Viewport]);
        let surface = dock.main_surface_mut();

        let [center, right] = surface.split_right(
            NodeIndex::root(),
            0.78,
            vec![EditorTab::Inspector],
        );

        let [_viewport, _left] = surface.split_left(
            center,
            0.22,
            vec![EditorTab::Hierarchy],
        );

        let [_main, _bottom] = surface.split_below(
            NodeIndex::root(),
            0.76,
            vec![EditorTab::ContentBrowser, EditorTab::Output],
        );

        let _ = right;

        Self {
            dock,
            style: Style::default(),
        }
    }
}

