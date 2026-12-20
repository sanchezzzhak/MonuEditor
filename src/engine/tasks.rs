use bevy::prelude::*;
use parking_lot::Mutex;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

static NEXT_TASK_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone)]
pub struct TaskEntry {
    pub id: u64,
    pub title: String,
    pub progress: f32, // 0.0 ..= 1.0
}

/// Потокобезопасный реестр всех фоновых задач движка и редактора
#[derive(Resource, Clone, Default)]
pub struct BackgroundTasks {
    inner: Arc<Mutex<HashMap<u64, TaskEntry>>>,
}

impl BackgroundTasks {
    /// Зарегистрировать новую задачу и получить её уникальный ID
    pub fn start(&self, title: impl Into<String>) -> u64 {
        let id = NEXT_TASK_ID.fetch_add(1, Ordering::Relaxed);
        self.inner.lock().insert(
            id,
            TaskEntry {
                id,
                title: title.into(),
                progress: 0.0,
            },
        );
        id
    }

    /// Обновить прогресс и текст задачи из любого потока
    pub fn update(&self, id: u64, progress: f32, title: impl Into<String>) {
        if let Some(entry) = self.inner.lock().get_mut(&id) {
            entry.progress = progress.clamp(0.0, 1.0);
            entry.title = title.into();
        }
    }

    /// Завершить и удалить задачу из списка активных
    pub fn finish(&self, id: u64) {
        self.inner.lock().remove(&id);
    }

    /// Снимок всех активных задач, отсортированный по порядку запуска
    pub fn snapshot(&self) -> Vec<TaskEntry> {
        let mut list: Vec<TaskEntry> = self.inner.lock().values().cloned().collect();
        list.sort_by_key(|t| t.id);
        list
    }
}
