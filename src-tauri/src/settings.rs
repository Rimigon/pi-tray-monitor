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
    /// Версия схемы настроек. Старые файлы без этого поля десериализуются
    /// с version=0 и мигрируются до актуальной (см. migrate).
    #[serde(default)]
    pub version: u32,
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
    /// «Не беспокоить»: глушить toast/звук в заданном интервале часов.
    /// `#[serde(default)]` — файлы, сохранённые до появления DND, не содержат
    /// этого поля; без default парсинг падал бы и load() сбрасывал бы ВСЕ
    /// настройки (включая model_prices) в default.
    #[serde(default)]
    pub dnd_enabled: bool,
    /// Начало интервала DND (час 0..23). Если start == end — DND выключен
    /// фактически (интервал нулевой).
    #[serde(default)]
    pub dnd_start: u8,
    /// Конец интервала DND (час 0..23). Интервал может переходить через
    /// полночь (например, start=22, end=8 — тишина с 22 до 8).
    #[serde(default)]
    pub dnd_end: u8,
    /// Дневной бюджет стоимости (None — без лимита). При превышении
    /// today_cost показывается toast (раз в период).
    #[serde(default)]
    pub budget_daily: Option<f64>,
    /// Месячный бюджет стоимости (None — без лимита).
    #[serde(default)]
    pub budget_monthly: Option<f64>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: 1,
            notifications: true,
            sound: true,
            show_cost: false,
            currency_symbol: "$".into(),
            model_prices: default_model_prices(),
            dnd_enabled: false,
            dnd_start: 0,
            dnd_end: 0,
            budget_daily: None,
            budget_monthly: None,
        }
    }
}

/// Текущая версия схемы настроек. При изменении полей — инкрементировать и
/// добавить ветку миграции в `migrate`.
pub const SETTINGS_VERSION: u32 = 1;

/// Применить миграции к настройкам, загруженным из старого файла (version <
/// SETTINGS_VERSION). Заполняет новые поля значениями по умолчанию и
/// актуализирует version. Вызывается после десериализации.
pub fn migrate(s: &mut Settings) {
    if s.version >= SETTINGS_VERSION {
        return;
    }
    // v0 -> v1: появились version/dnd/budget. Option-поля уже None благодаря
    // serde(default), bool-поля из старого файла сохранены. Просто фиксируем.
    s.version = 1;
    // Защита от некорректных значений, пришедших из вручную правленного файла.
    s.dnd_start = s.dnd_start.min(23);
    s.dnd_end = s.dnd_end.min(23);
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
    match path() {
        Some(p) => load_from(&p),
        None => Settings::default(),
    }
}

/// Загрузить настройки из конкретного файла (для тестов).
/// Если файл существует, но не парсится — логируем (битый файл настроек
/// раньше молча сбрасывался в default, и пользователь не понимал, почему
/// его прайсы/настройки пропали) и возвращаем default.
pub fn load_from(p: &std::path::Path) -> Settings {
    let bytes = match std::fs::read(p) {
        Ok(b) => b,
        Err(_) => return Settings::default(), // файла нет — нормально
    };
    match serde_json::from_slice::<Settings>(&bytes) {
        Ok(mut s) => {
            migrate(&mut s);
            s
        }
        Err(e) => {
            eprintln!(
                "pi-tray: битый файл настроек {}: {e} — использую default",
                p.display()
            );
            Settings::default()
        }
    }
}

/// Сохранить настройки на диск (best-effort).
pub fn save(s: &Settings) {
    if let Some(p) = path() {
        save_to(s, &p);
    }
}

/// Сохранить настройки в конкретный файл (для тестов).
pub fn save_to(s: &Settings, p: &std::path::Path) {
    if let Ok(bytes) = serde_json::to_vec_pretty(s) {
        let _ = std::fs::write(p, bytes);
    }
}

/// Входит ли текущий час UTC в интервал DND. Интервал может переходить через
/// полночь (start=22, end=8 → тишина 22..24 и 0..8). Если start == end —
/// интервал нулевой (не DND).
pub fn is_dnd_now(s: &Settings, hour: u8) -> bool {
    if !s.dnd_enabled {
        return false;
    }
    let (a, b) = (s.dnd_start, s.dnd_end);
    if a == b {
        return false;
    }
    if a < b {
        hour >= a && hour < b
    } else {
        hour >= a || hour < b
    }
}

/// Порт локального хаба. Источник: env `PI_TRAY_PORT` (тот же, что читает
/// расширение), иначе 48217. Используется и хабом, и webview (через команду
/// `get_hub_port`), чтобы все три стороны (extension/hub/frontend) сошлись.
pub fn hub_port() -> u16 {
    std::env::var("PI_TRAY_PORT")
        .ok()
        .and_then(|s| s.parse::<u16>().ok())
        .filter(|p| *p != 0)
        .unwrap_or(48217)
}

/// Каталог `~/.pi/agent` — там же, где расширение и session-файлы. Токен
/// хаба лежит в нём, чтобы расширение (запущенное внутри pi) могло его прочитать.
fn pi_agent_dir() -> Option<std::path::PathBuf> {
    let home = std::env::var("USERPROFILE")
        .ok()
        .or_else(|| std::env::var("HOME").ok())?;
    Some(std::path::PathBuf::from(home).join(".pi/agent"))
}

/// Путь к файлу общего секрета хаба: `~/.pi/agent/tray-token`.
/// Хаб пишет его при старте, расширение/webview читают и шлют в заголовке
/// `Authorization: Bearer <token>` (или `?token=` для WS, где нельзя задать
/// заголовки). Без токена любой локальный процесс мог бы регистрировать
/// фейковые сессии или читать список — общий секрет закрывает спуфинг.
pub fn token_file() -> Option<std::path::PathBuf> {
    pi_agent_dir().map(|d| d.join("tray-token"))
}

/// Сгенерировать 32-байтный общий секрет (64 hex-символа). Источник энтропии —
/// `getrandom` (ОС-генератор). Его отказ на Windows практически невозможен;
/// fallback ниже — last-resort с слабой энтропией (time+pid), лучше чем константа,
/// но в прод-условиях не должен срабатывать никогда. При отказе логируем —
/// silent fallback к слабому секрету опаснее, чем шум в логе.
pub fn generate_token() -> String {
    let mut buf = [0u8; 32];
    if getrandom::getrandom(&mut buf).is_err() {
        eprintln!("pi-tray: getrandom failed, генерирую слабый fallback-токен");
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let pid = std::process::id() as u128;
        for (i, b) in buf.iter_mut().enumerate() {
            *b = ((t ^ (pid << (i as u128 % 64))) >> ((i as u128 % 64) * 8)) as u8;
        }
    }
    let mut s = String::with_capacity(buf.len() * 2);
    for byte in buf {
        use std::fmt::Write;
        let _ = write!(s, "{byte:02x}");
    }
    s
}

/// Прочитать токен с диска (если хаб уже запущен и записал его).
#[allow(dead_code)]
pub fn read_token() -> Option<String> {
    let p = token_file()?;
    std::fs::read_to_string(&p)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Записать токен на диск (best-effort). Вызывается хабом только после
/// успешного bind порта, чтобы не затереть файл другого запущенного экземпляра.
/// На Windows дополнительно ужесточаем ACL: убираем унаследованные ACE и
/// оставляем доступ только текущему пользователю. На однопользовательской
/// машине same-user процесс всё равно сможет прочитать файл (защита работает
/// против процессов другого пользователя/сервиса); это честная часть модели
/// угроз — полностью изолировать локальный секрет без IPC-барьера нельзя.
pub fn write_token(token: &str) {
    let Some(p) = token_file() else {
        return;
    };
    if let Some(parent) = p.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(mut f) = std::fs::File::create(&p) {
        use std::io::Write;
        let _ = f.write_all(token.as_bytes());
    }
    restrict_token_acl(&p);
}

/// Ограничить ACL файла токена до текущего пользователя (best-effort).
/// `/inheritance:r` убирает унаследованные ACE, `/grant:r` заменяет явные ACE —
/// оставляем только `%USERNAME%:F` (полный доступ владельцу). Ошибки icacls
/// игнорируем: файл в худшем случае остаётся с дефолтными ACL (как раньше).
#[cfg(windows)]
fn restrict_token_acl(p: &std::path::Path) {
    // %USERNAME% может содержать домен (DOMAIN\user), что icacls не парсит как
    // имя пользователя — берём только последнюю компоненту после '\'.
    let user_full = std::env::var("USERNAME").unwrap_or_default();
    let user = user_full.rsplit(['\\', '/']).next().unwrap_or("");
    if user.is_empty() {
        return;
    }
    let _ = std::process::Command::new("icacls")
        .args([
            p.to_string_lossy().as_ref(),
            "/inheritance:r",
            "/grant:r",
            &format!("{user}:F"),
        ])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
}

#[cfg(not(windows))]
fn restrict_token_acl(_p: &std::path::Path) {}

/// Удалить файл токена (best-effort) — при штатном выходе, чтобы не оставлять
/// секрет на диске дольше нужного.
pub fn remove_token() {
    if let Some(p) = token_file() {
        let _ = std::fs::remove_file(p);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_load_roundtrip() {
        let dir = std::env::temp_dir().join(format!("pitray-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let p = dir.join("settings.json");
        let _ = std::fs::remove_file(&p);
        let s = Settings {
            version: 1,
            notifications: false,
            sound: false,
            show_cost: true,
            currency_symbol: "₽".into(),
            model_prices: default_model_prices(),
            dnd_enabled: true,
            dnd_start: 22,
            dnd_end: 8,
            budget_daily: Some(5.0),
            budget_monthly: Some(100.0),
        };
        save_to(&s, &p);
        let loaded = load_from(&p);
        assert_eq!(loaded.version, 1);
        assert!(!loaded.notifications);
        assert!(!loaded.sound);
        assert!(loaded.show_cost);
        assert_eq!(loaded.currency_symbol, "₽");
        assert!(loaded.dnd_enabled);
        assert_eq!(loaded.dnd_start, 22);
        assert_eq!(loaded.dnd_end, 8);
        assert_eq!(loaded.budget_daily, Some(5.0));
        assert_eq!(loaded.budget_monthly, Some(100.0));
        let _ = std::fs::remove_file(&p);
        let _ = std::fs::remove_dir(&dir);
    }

    #[test]
    fn load_from_missing_returns_default() {
        let p = std::env::temp_dir().join("pitray-nonexistent-12345.json");
        assert!(load_from(&p).notifications); // default has notifications=true
    }

    #[test]
    fn load_from_corrupt_logs_and_returns_default() {
        let dir = std::env::temp_dir().join(format!("pitray-corrupt-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let p = dir.join("settings.json");
        std::fs::write(&p, "{ this is not valid json").unwrap();
        let loaded = load_from(&p);
        assert!(loaded.notifications); // default
        assert!(!loaded.dnd_enabled);
        let _ = std::fs::remove_file(&p);
        let _ = std::fs::remove_dir(&dir);
    }

    #[test]
    fn load_from_old_format_without_dnd_fields_preserves_prices() {
        // Файл, сохранённый до появления DND-полей (dnd_enabled/start/end).
        // Раньше отсутствие обязательных полей валило парсинг → load()
        // возвращал default() → пользовательские model_prices терялись,
        // а первый же чекбокс в UI затирал их на диске. Теперь dnd-поля
        // имеют #[serde(default)] и старый файл парсится с сохранением цен.
        let dir = std::env::temp_dir().join(format!("pitray-oldfmt-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let p = dir.join("settings.json");
        let mut prices = HashMap::new();
        prices.insert(
            "anthropic/claude-sonnet-4".to_string(),
            ModelPrice {
                input: 3.0,
                output: 15.0,
                cache_read: 0.3,
                cache_write: 3.75,
            },
        );
        // Намеренно без dnd_enabled/dnd_start/dnd_end/budget_*.
        let old = serde_json::json!({
            "notifications": false,
            "sound": true,
            "show_cost": true,
            "currency_symbol": "₽",
            "model_prices": {
                "anthropic/claude-sonnet-4": {
                    "input": 3.0, "output": 15.0, "cache_read": 0.3, "cache_write": 3.75
                }
            }
        });
        std::fs::write(&p, old.to_string()).unwrap();
        let loaded = load_from(&p);
        // Пользовательские значения сохранены.
        assert!(!loaded.notifications);
        assert!(loaded.show_cost);
        assert_eq!(loaded.currency_symbol, "₽");
        assert_eq!(loaded.model_prices.len(), 1);
        assert!(loaded
            .model_prices
            .contains_key("anthropic/claude-sonnet-4"));
        // DND-поля добились default'ом и мигрировались.
        assert!(!loaded.dnd_enabled);
        assert_eq!(loaded.dnd_start, 0);
        assert_eq!(loaded.dnd_end, 0);
        assert_eq!(loaded.version, 1);
        let _ = std::fs::remove_file(&p);
        let _ = std::fs::remove_dir(&dir);
    }

    #[test]
    fn is_dnd_now_handles_wraparound() {
        let mk = |start, end| Settings {
            version: 1,
            notifications: true,
            sound: true,
            show_cost: false,
            currency_symbol: "$".into(),
            model_prices: HashMap::new(),
            dnd_enabled: true,
            dnd_start: start,
            dnd_end: end,
            budget_daily: None,
            budget_monthly: None,
        };
        // Интервал через полночь: 22..8.
        let s = mk(22, 8);
        assert!(is_dnd_now(&s, 23));
        assert!(is_dnd_now(&s, 0));
        assert!(is_dnd_now(&s, 7));
        assert!(!is_dnd_now(&s, 8));
        assert!(!is_dnd_now(&s, 21));
        assert!(!is_dnd_now(&s, 12));
        // Обычный интервал: 9..18.
        let s2 = mk(9, 18);
        assert!(is_dnd_now(&s2, 12));
        assert!(!is_dnd_now(&s2, 8));
        assert!(!is_dnd_now(&s2, 18));
        // Нулевой интервал (start==end) — не DND.
        let s3 = mk(5, 5);
        assert!(!is_dnd_now(&s3, 5));
        assert!(!is_dnd_now(&s3, 10));
        // DND выключен флагом.
        let mut s4 = mk(9, 18);
        s4.dnd_enabled = false;
        assert!(!is_dnd_now(&s4, 12));
    }

    #[test]
    fn migrate_upgrades_old_schema_and_clamps_dnd() {
        // Старый файл без version/budget, с некорректным DND-часом.
        let mut s = Settings {
            version: 0,
            notifications: true,
            sound: true,
            show_cost: false,
            currency_symbol: "$".into(),
            model_prices: HashMap::new(),
            dnd_enabled: false,
            dnd_start: 30,
            dnd_end: 99,
            budget_daily: None,
            budget_monthly: None,
        };
        migrate(&mut s);
        assert_eq!(s.version, SETTINGS_VERSION);
        assert_eq!(s.dnd_start, 23);
        assert_eq!(s.dnd_end, 23);
        // idempotent
        migrate(&mut s);
        assert_eq!(s.version, SETTINGS_VERSION);
    }

    #[test]
    fn load_old_file_without_version_migrates() {
        let dir = std::env::temp_dir().join(format!("pitray-old-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let p = dir.join("settings.json");
        // Файл без поля version (старый формат) и без budget.
        std::fs::write(&p, r#"{"notifications":false,"sound":true,"show_cost":false,"currency_symbol":"$","model_prices":{},"dnd_enabled":false,"dnd_start":0,"dnd_end":0}"#).unwrap();
        let loaded = load_from(&p);
        assert_eq!(loaded.version, SETTINGS_VERSION);
        assert_eq!(loaded.budget_daily, None);
        let _ = std::fs::remove_file(&p);
        let _ = std::fs::remove_dir(&dir);
    }

    #[test]
    fn hub_port_default_and_env() {
        std::env::remove_var("PI_TRAY_PORT");
        assert_eq!(hub_port(), 48217);
        std::env::set_var("PI_TRAY_PORT", "51234");
        assert_eq!(hub_port(), 51234);
        std::env::set_var("PI_TRAY_PORT", "not-a-number");
        assert_eq!(hub_port(), 48217);
        std::env::remove_var("PI_TRAY_PORT");
    }
}
