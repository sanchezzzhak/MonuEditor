use std::path::PathBuf;
use bevy::prelude::Resource;
use crate::engine::assets::AssetId;

#[derive(Debug)]
pub struct ContentBrowserInstance {
    pub id: u64,
    pub open: bool,
    pub pinned: bool,
    pub drawer_height: f32,
    pub current_path: PathBuf,
    pub search: String,
    pub selected_asset: Option<AssetId>,
}

impl ContentBrowserInstance {
    fn new(id: u64) -> Self {
        Self {
            id,
            open: true,
            pinned: false,
            drawer_height: 300.0,
            current_path: PathBuf::new(),
            search: String::new(),
            selected_asset: None,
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
        if let Some(browser) =
            self.content_browsers.iter_mut().find(|b| b.id == id)
        {
            browser.open = false;
        }
    }
}
