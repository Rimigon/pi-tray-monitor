// Настройки уведомлений/звука. Хранятся в JSON в config-директории пользователя.
// Общее состояние — Arc<Mutex<Settings>> — разделяется между reaper-циклом
// (который показывает уведомления), меню трея и окном приложения.

use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tokio::sync::Mutex;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    /// Показывать toast-уведомления при завершении/ошибках/вопросах.
    pub notifications: bool,
    /// Проигрывать системный звук при тех же событиях.
    pub sound: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            notifications: true,
            sound: true,
        }
    }
}

/// Путь к файлу настроек: <config_dir>/PiTrayMonitor/settings.json
fn path() -> Option<std::path::PathBuf> {
    let mut p = dirs::config_dir()?;
    p.push("PiTrayMonitor");
    let _ = std::fs::create_dir_all(&p);
    p.push("settings.json");
    Some(p)
}

/// Загрузить настройки с диска (или дефолт при отсутствии/ошибке).
pub fn load() -> Settings {
    let Some(p) = path() else {
        return Settings::default();
    };
    match std::fs::read(&p) {
        Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_default(),
        Err(_) => Settings::default(),
    }
}

/// Сохранить настройки на диск (best-effort).
pub fn save(s: &Settings) {
    if let Some(p) = path() {
        if let Ok(bytes) = serde_json::to_vec_pretty(s) {
            let _ = std::fs::write(p, bytes);
        }
    }
}

/// Общее состояние настроек для всего приложения.
#[derive(Clone)]
pub struct SettingsState(pub Arc<Mutex<Settings>>);

impl SettingsState {
    pub fn new(initial: Settings) -> Self {
        Self(Arc::new(Mutex::new(initial)))
    }
}