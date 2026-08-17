#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod autostart;
mod hub;
mod icon;
mod open_session;
mod probe;
mod settings;
mod stats;
mod store;
mod toast;
mod tray;

use std::collections::HashMap;
use std::sync::Arc;
use store::SessionStore;
use tauri::{Emitter, Manager};
use tokio::sync::{broadcast, Mutex};

#[derive(Clone)]
#[allow(dead_code)] // поля читаются через tauri::State<AppState>, а не напрямую
struct AppState {
    store: Arc<Mutex<SessionStore>>,
    tx: broadcast::Sender<String>,
    settings: settings::SettingsState,
}

/// Уведомить о переходе сессии, если окно не в фокусе и настройки разрешают.
fn maybe_notify(s: &store::SessionView, before: &str, st: &settings::Settings) {
    use open_session::{beep, is_session_foreground, NotifyKind};

    // Определяем тип события по переходу статуса.
    let kind = if before != "error" && s.status == "error" {
        NotifyKind::Error
    } else if before != "needs-you" && s.status == "needs-you" {
        NotifyKind::NeedsYou
    } else if before == "working" && matches!(s.status.as_str(), "idle" | "done") {
        NotifyKind::Done
    } else {
        return;
    };

    // Пользователь уже смотрит на окно сессии — не беспокоим.
    if is_session_foreground(s.pid) {
        return;
    }

    let name = s.session_name.clone().unwrap_or_else(|| {
        s.session_file
            .split([std::path::MAIN_SEPARATOR, '/', '\\'])
            .next_back()
            .unwrap_or("")
            .to_string()
    });

    if st.notifications {
        let msg = match kind {
            NotifyKind::Done => format!("{name} готов к вводу"),
            NotifyKind::Error => format!("{name}: ошибка"),
            NotifyKind::NeedsYou => format!("{name}: нужен ответ"),
        };
        toast::toast("Pi", &msg);
    }
    if st.sound {
        beep(kind);
    }
}

#[tauri::command]
async fn get_settings(state: tauri::State<'_, AppState>) -> Result<settings::Settings, String> {
    Ok(state.settings.0.lock().await.clone())
}

#[tauri::command]
async fn set_settings(
    notifications: bool,
    sound: bool,
    show_cost: bool,
    currency_symbol: String,
    model_prices: std::collections::HashMap<String, crate::settings::ModelPrice>,
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<settings::Settings, String> {
    let new = settings::Settings {
        notifications,
        sound,
        show_cost,
        currency_symbol,
        model_prices,
    };
    {
        let mut guard = state.settings.0.lock().await;
        *guard = new.clone();
    }
    settings::save(&new);
    // Синхронизируем чекбоксы в меню трея.
    tray::sync_menu_checks(&app, notifications, sound);
    // Сообщаем окну, что настройки изменились (например, переключили из трея).
    let _ = app.emit("settings-changed", &new);
    Ok(new)
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let store = Arc::new(Mutex::new(SessionStore::new()));
            let (tx, _rx) = broadcast::channel::<String>(64);
            let settings_state = settings::SettingsState::new(settings::load());
            let hub_state = hub::HubState {
                store: store.clone(),
                tx: tx.clone(),
                stats: Arc::new(Mutex::new(None)),
                stats_at: Arc::new(Mutex::new(std::time::Instant::now())),
                settings: settings_state.0.clone(),
            };
            // Periodic scan for already-running pi processes
            {
                let store = store.clone();
                tauri::async_runtime::spawn(async move {
                    loop {
                        probe::scan_and_seed(store.clone()).await;
                        tokio::time::sleep(std::time::Duration::from_secs(10)).await;
                    }
                });
            }
            // hub
            tauri::async_runtime::spawn(async move {
                if let Err(e) = hub::spawn_hub(hub_state).await {
                    eprintln!("Ошибка хаба pi-tray: {e}");
                    crate::toast::toast("Pi в трее", "Порт 48217 занят — мониторинг отключён");
                }
            });
            // reaper + tray refresh + transition toast (working->idle)
            {
                let apph = app.handle().clone();
                let store = store.clone();
                let txr = tx.clone();
                let settings_state = settings_state.clone();
                tauri::async_runtime::spawn(async move {
                    let mut prev: HashMap<String, String> = HashMap::new();
                    loop {
                        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                        let (agg, snap) = {
                            let mut s = store.lock().await;
                            s.tick_reaper(std::time::Instant::now());
                            let v: Vec<_> = s.snapshot();
                            let snap = serde_json::to_string(&v).unwrap_or_default();
                            let _ = txr.send(snap);
                            (s.aggregate(), v)
                        };
                        let st = settings_state.0.lock().await.clone();
                        for s in &snap {
                            let before = prev.get(&s.session_file).cloned().unwrap_or_default();
                            maybe_notify(s, &before, &st);
                            prev.insert(s.session_file.clone(), s.status.clone());
                        }
                        let statuses: Vec<String> = snap.iter().map(|s| s.status.clone()).collect();
                        tray::apply_aggregate(&apph, &agg, &statuses);
                    }
                });
            }
            tray::build_tray(app.handle(), settings_state.clone())?;
            app.manage(AppState {
                store,
                tx,
                settings: settings_state,
            });
            Ok(())
        })
        .on_window_event(|win, e| {
            if win.label() == "list" {
                if let tauri::WindowEvent::CloseRequested { api, .. } = e {
                    // скрывать вместо закрытия
                    let _ = win.hide();
                    api.prevent_close();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            open_session::open_session,
            get_settings,
            set_settings
        ])
        .run(tauri::generate_context!())
        .expect("error while running pi-tray-monitor");
}
