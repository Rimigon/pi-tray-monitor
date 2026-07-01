#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod store;
mod hub;
mod tray;
mod toast;
mod icon;
mod autostart;
mod stats;
mod open_session;

use std::collections::HashMap;
use std::sync::Arc;
use store::SessionStore;
use tauri::Manager;
use tokio::sync::{Mutex, broadcast};

#[derive(Clone)]
struct AppState {
    store: Arc<Mutex<SessionStore>>,
    tx: broadcast::Sender<String>,
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let store = Arc::new(Mutex::new(SessionStore::new()));
            let (tx, _rx) = broadcast::channel::<String>(64);
            let hub_state = hub::HubState {
                store: store.clone(),
                tx: tx.clone(),
                stats: Arc::new(Mutex::new(None)),
                stats_at: Arc::new(Mutex::new(std::time::Instant::now())),
            };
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
                        // toast при переходе working -> idle
                        for s in &snap {
                            let before = prev.get(&s.session_file).cloned().unwrap_or_default();
                            if before == "working" && matches!(s.status.as_str(), "idle" | "done") {
                                let name = s
                                    .session_name
                                    .clone()
                                    .unwrap_or_else(|| {
                                        s.session_file
                                            .split([std::path::MAIN_SEPARATOR, '/', '\\'])
                                            .next_back()
                                            .unwrap_or("")
                                            .to_string()
                                    });
                                toast::toast("Pi", &format!("{} готов к вводу", name));
                            }
                            if s.status == "error" && before != "error" {
                                toast::toast("Pi", "Ошибка в сессии");
                            }
                            prev.insert(s.session_file.clone(), s.status.clone());
                        }
                        let statuses: Vec<String> =
                            snap.iter().map(|s| s.status.clone()).collect();
                        tray::apply_aggregate(&apph, &agg, &statuses);
                    }
                });
            }
            tray::build_tray(app.handle())?;
            app.manage(AppState { store, tx });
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
        .invoke_handler(tauri::generate_handler![open_session::open_session])
        .run(tauri::generate_context!())
        .expect("error while running pi-tray-monitor");
}