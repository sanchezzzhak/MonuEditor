pub mod prefab;

use crate::editor::state::{EditorMode, EditorTab};
use egui_dock::{DockState, NodeIndex};

pub fn build_default_workspace(mode: EditorMode) -> DockState<EditorTab> {
    match mode {
        EditorMode::Terrain => build_terrain_workspace(),
        EditorMode::Blueprint => build_graph_workspace(EditorTab::BlueprintGraph),
        EditorMode::Materials => build_graph_workspace(EditorTab::MaterialGraph),
        _ => build_terrain_workspace(),
    }
}

fn build_terrain_workspace() -> DockState<EditorTab> {
    let mut dock = DockState::new(vec![EditorTab::Viewport]);
    let surface = dock.main_surface_mut();

    let [top_area, bottom_1] =
        surface.split_below(NodeIndex::root(), 0.76, vec![EditorTab::MaskEditor]);

    let [_b1, bottom_2] = surface.split_right(bottom_1, 0.33, vec![EditorTab::HeightmapPreview]);
    let [_b2, _b3] = surface.split_right(bottom_2, 0.50, vec![EditorTab::Minimap]);

    let [center, right] = surface.split_right(
        top_area,
        0.80,
        vec![EditorTab::LevelOutliner],
    );

    let [_rt, _rb] = surface.split_below(
        right,
        0.40,
        vec![EditorTab::LevelDetails, EditorTab::WorldSettings],
    );

    let [_vp, _left] = surface.split_left(
        center,
        0.22,
        vec![
            EditorTab::Tools,
            EditorTab::LevelManager,
            EditorTab::CaveEditor,
        ],
    );

    dock
}

pub fn build_prefab_workspace() -> DockState<EditorTab> {
    let mut dock = DockState::new(vec![EditorTab::PrefabStage]);
    let surface = dock.main_surface_mut();

    let [center, _right] = surface.split_right(
        NodeIndex::root(),
        0.76,
        vec![EditorTab::PrefabDetails],
    );

    let [_preview, _left] = surface.split_left(
        center,
        0.22,
        vec![EditorTab::PrefabOutliner],
    );

    dock
}

fn build_graph_workspace(graph_tab: EditorTab) -> DockState<EditorTab> {
    let mut dock = DockState::new(vec![graph_tab]);
    let surface = dock.main_surface_mut();

    let details_tab = if graph_tab == EditorTab::MaterialGraph {
        EditorTab::MaterialDetails
    } else {
        EditorTab::LevelDetails
    };

    let [center, _right] = surface.split_right(
        NodeIndex::root(),
        0.78,
        vec![details_tab],
    );

    if graph_tab == EditorTab::BlueprintGraph {
        surface.split_left(
            center,
            0.20,
            vec![EditorTab::Tools],
        );
    }

    dock
}
