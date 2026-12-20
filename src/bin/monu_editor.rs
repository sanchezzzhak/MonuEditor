use monu::editor::EditorPlugin;
use monu::engine::{app::AppConfig, MonuApp};

fn main() {
    let mut app = MonuApp::new(AppConfig::Editor);
    app.add_plugins(EditorPlugin);
    app.run();
}
