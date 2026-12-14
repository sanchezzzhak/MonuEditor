
use bevy::prelude::*;
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

/// Тип изменения файла ресурса.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssetChangeKind {
    Created,
    Modified,
    Removed,
}

/// Событие файловой системы Monu.
#[derive(Message, Debug, Clone)]
pub struct MonuAssetEvent {
    pub kind: AssetChangeKind,
    /// Путь относительно папки Assets.
    pub path: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct FileFingerprint {
    size: u64,
    modified: Option<SystemTime>,
}

#[derive(Resource)]
struct AssetWatcherState {
    root: Option<PathBuf>,
    files: HashMap<PathBuf, FileFingerprint>,
    timer: Timer,
}

impl Default for AssetWatcherState {
    fn default() -> Self {
        Self {
            root: None,
            files: HashMap::new(),
            timer: Timer::from_seconds(0.5, TimerMode::Repeating),
        }
    }
}

/// Наблюдение за файлами активного проекта.
pub struct AssetWatcherPlugin;

impl Plugin for AssetWatcherPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<MonuAssetEvent>()
            .init_resource::<AssetWatcherState>()
            .add_systems(Update, watch_asset_directory);
    }
}

fn watch_asset_directory(
    time: Res<Time>,
    storage: Res<super::AssetStorage>,
    mut state: ResMut<AssetWatcherState>,
    mut events: MessageWriter<MonuAssetEvent>,
) {
    state.timer.tick(time.delta());

    if !state.timer.just_finished() {
        return;
    }

    let Some(root) = storage.content_dir().map(Path::to_path_buf) else {
        if state.root.is_some() {
            state.root = None;
            state.files.clear();
        }
        return;
    };

    // При открытии или смене проекта создаём начальный снимок.
    if state.root.as_ref() != Some(&root) {
        match scan_directory(&root) {
            Ok(files) => {
                info!(
                    "Asset Watcher started: {} files in {}",
                    files.len(),
                    root.display()
                );
                state.root = Some(root);
                state.files = files;
            }
            Err(error) => {
                warn!("Asset Watcher initialization failed: {error}");
            }
        }

        return;
    }

    let current = match scan_directory(&root) {
        Ok(files) => files,
        Err(error) => {
            warn!("Asset Watcher scan failed: {error}");
            return;
        }
    };

    // Новые и изменённые файлы.
    for (path, fingerprint) in &current {
        let kind = match state.files.get(path) {
            None => Some(AssetChangeKind::Created),
            Some(previous) if previous != fingerprint => {
                Some(AssetChangeKind::Modified)
            }
            Some(_) => None,
        };

        if let Some(kind) = kind {
            events.write(MonuAssetEvent {
                kind,
                path: path.clone(),
            });
        }
    }

    // Удалённые файлы.
    for path in state.files.keys() {
        if !current.contains_key(path) {
            events.write(MonuAssetEvent {
                kind: AssetChangeKind::Removed,
                path: path.clone(),
            });
        }
    }

    state.files = current;
}

/// Рекурсивно собирает состояние файлов Assets.
/// Metadata-файлы не считаются самостоятельными ресурсами.
fn scan_directory(
    root: &Path,
) -> Result<HashMap<PathBuf, FileFingerprint>, String> {
    let mut result = HashMap::new();

    if !root.exists() {
        return Ok(result);
    }

    let mut pending = vec![root.to_path_buf()];

    while let Some(directory) = pending.pop() {
        let entries = fs::read_dir(&directory).map_err(|error| {
            format!("{}: {error}", directory.display())
        })?;

        for entry in entries {
            let entry = entry.map_err(|error| error.to_string())?;
            let path = entry.path();
            let file_type = entry.file_type()
                .map_err(|error| error.to_string())?;

            if file_type.is_dir() {
                pending.push(path);
                continue;
            }

            // Не следуем по символическим ссылкам.
            if !file_type.is_file() {
                continue;
            }

            let Some(name) = path.file_name().and_then(|v| v.to_str())
                else {
                    continue;
                };

            if name.ends_with(".meta.ron") {
                continue;
            }

            let metadata = entry.metadata()
                .map_err(|error| error.to_string())?;

            let relative_path = path
                .strip_prefix(root)
                .map_err(|error| error.to_string())?
                .to_path_buf();

            result.insert(
                relative_path,
                FileFingerprint {
                    size: metadata.len(),
                    modified: metadata.modified().ok(),
                },
            );
        }
    }

    Ok(result)
}
