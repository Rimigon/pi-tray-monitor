// Настройки уведомлений/звука. Хранятся в JSON в config-директории пользователя.
// Общее состояние — Arc<Mutex<Settings>> — разделяется между reaper-циклом
// (который показывает уведомления), меню трея и окном приложения.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::Mutex;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelPrice {
    pub input: f64,
    pub output: f64,
    pub cache_read: f64,
    pub cache_write: f64,
}

impl Default for ModelPrice {
    fn default() -> Self {
        Self {
            input: 0.0,
            output: 0.0,
            cache_read: 0.0,
            cache_write: 0.0,
        }
    }
}

pub fn default_model_prices() -> HashMap<String, ModelPrice> {
    let mut m = HashMap::new();
    m.insert(
        "openai/gpt-4o".into(),
        ModelPrice {
            input: 2.5,
            output: 10.0,
            cache_read: 1.25,
            cache_write: 7.5,
        },
    );
    m.insert(
        "openai/gpt-4o-mini".into(),
        ModelPrice {
            input: 0.15,
            output: 0.6,
            cache_read: 0.075,
            cache_write: 0.45,
        },
    );
    m.insert(
        "openai/o3-mini".into(),
        ModelPrice {
            input: 1.1,
            output: 4.4,
            cache_read: 0.55,
            cache_write: 0.0,
        },
    );
    m.insert(
        "anthropic/claude-sonnet-4".into(),
        ModelPrice {
            input: 3.0,
            output: 15.0,
            cache_read: 0.3,
            cache_write: 3.75,
        },
    );
    m.insert(
        "anthropic/claude-opus-4".into(),
        ModelPrice {
            input: 15.0,
            output: 75.0,
            cache_read: 1.5,
            cache_write: 18.75,
        },
    );
    m.insert(
        "google/gemini-2.5-flash".into(),
        ModelPrice {
            input: 0.15,
            output: 0.6,
            cache_read: 0.0,
            cache_write: 0.0,
        },
    );
    m.insert(
        "google/gemini-2.5-pro".into(),
        ModelPrice {
            input: 1.25,
            output: 10.0,
            cache_read: 0.0,
            cache_write: 0.0,
        },
    );
    m
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    /// Показывать toast-уведомления при завершении/ошибках/вопросах.
    pub notifications: bool,
    /// Проигрывать системный звук при тех же событиях.
    pub sound: bool,
    /// Показывать стоимость сессий и статистику по ценам.
    pub show_cost: bool,
    /// Символ валюты для отображения цен.
    pub currency_symbol: String,
    /// Прайс-лист моделей: цена за 1 млн токенов.
    pub model_prices: HashMap<String, ModelPrice>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            notifications: true,
            sound: true,
            show_cost: false,
            currency_symbol: "$".into(),
            model_prices: default_model_prices(),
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
