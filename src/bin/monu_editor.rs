use monu::editor::MonuEditorPlugin;
use monu::engine::{AppConfig, MonuApp};

fn main() {
    MonuApp::new(AppConfig::Editor)
        .add_plugins(MonuEditorPlugin)
        .run();
}
