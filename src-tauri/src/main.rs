#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod autostart;
mod hub;
mod icon;
mod open_session;
mod probe;
mod settings;
mod stats;
mod stats_ledger;
mod store;
mod toast;
mod tray;

use std::collections::HashMap;
use std::sync::Arc;
use store::SessionStore;
use tauri::{Emitter, Manager};
use tokio::sync::{broadcast, Mutex};

#[derive(Clone)]
struct AppState {
    settings: settings::SettingsState,
    hub: hub::HubState,
}

/// Уведомить о переходе сессии, если окно не в фокусе и настройки разрешают.
fn maybe_notify(s: &store::SessionView, before: &str, st: &settings::Settings) {
    use open_session::{beep, is_session_foreground, NotifyKind};

    // Определяем тип события по переходу статуса.
    let kind = if before != "error" && s.status == "error" {
        NotifyKind::Error
    } else if before != "needs-you" && s.status == "needs-you" {
        NotifyKind::NeedsYou
    } else if !before.is_empty()
        && !matches!(before, "idle" | "done")
        && matches!(s.status.as_str(), "idle" | "done")
    {
        // Завершение/готовность после любого активного статуса (working,
        // needs-you, error) — не только после working.
        NotifyKind::Done
    } else {
        return;
    };

    // Пользователь уже смотрит на окно сессии — не беспокоим.
    if is_session_foreground(s.pid) {
        return;
    }

    // «Не беспокоить»: в заданном интервале часов глушим toast И звук.
    // Берём локальный час (по часам пользователя), чтобы DND-окно было
    // интуитивным (с 22:00 до 08:00 по местному времени).
    let hour = local_hour();
    let dnd = settings::is_dnd_now(st, hour);

    let name = s.session_name.clone().unwrap_or_else(|| {
        s.session_file
            .split([std::path::MAIN_SEPARATOR, '/', '\\'])
            .next_back()
            .unwrap_or("")
            .to_string()
    });

    if st.notifications && !dnd {
        let msg = match kind {
            NotifyKind::Done => format!("{name} готов к вводу"),
            NotifyKind::Error => format!("{name}: ошибка"),
            NotifyKind::NeedsYou => format!("{name}: нужен ответ"),
            // Бюджет-алерт обрабатывается отдельным checker'ом, здесь не.toastим.
            NotifyKind::Budget => return,
        };
        toast::toast("Pi", &msg);
    }
    if st.sound && !dnd {
        beep(kind);
    }
}

#[tauri::command]
async fn get_settings(state: tauri::State<'_, AppState>) -> Result<settings::Settings, String> {
    Ok(state.settings.0.lock().await.clone())
}

/// Порт локального хаба — чтобы webview знал, куда стучаться (fetch/WS),
/// и был согласован с расширением и хабом (все читают PI_TRAY_PORT).
#[tauri::command]
fn get_hub_port() -> u16 {
    settings::hub_port()
}

/// Общий секрет хаба — webview кладёт его в `Authorization: Bearer` для
/// fetch к /state и /stats и в `?token=` для WS-стрима.
#[tauri::command]
fn get_hub_token(state: tauri::State<'_, AppState>) -> String {
    state.hub.token.as_str().to_string()
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn set_settings(
    notifications: bool,
    sound: bool,
    show_cost: bool,
    currency_symbol: String,
    model_prices: std::collections::HashMap<String, crate::settings::ModelPrice>,
    dnd_enabled: bool,
    dnd_start: u8,
    dnd_end: u8,
    budget_daily: Option<f64>,
    budget_monthly: Option<f64>,
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<settings::Settings, String> {
    let new = settings::Settings {
        version: settings::SETTINGS_VERSION,
        notifications,
        sound,
        show_cost,
        currency_symbol,
        model_prices,
        dnd_enabled,
        dnd_start: dnd_start.min(23),
        dnd_end: dnd_end.min(23),
        budget_daily,
        budget_monthly,
    };
    {
        let mut guard = state.settings.0.lock().await;
        *guard = new.clone();
    }
    settings::save(&new);
    // Сменились цены/show_cost — статистика должна пересчитаться сразу, а не
    // через 5-минутный TTL кеша.
    state.hub.invalidate_stats().await;
    // Синхронизируем чекбоксы в меню трея.
    tray::sync_menu_checks(&app, notifications, sound);
    // Сообщаем окну, что настройки изменились (например, переключили из трея).
    let _ = app.emit("settings-changed", &new);
    Ok(new)
}

/// Сбросить накопительный журнал статистики: удаляет файл журнала, чистит кеш
/// хаба (следующий пересчёт идёт только по живым файлам) и возвращает свежую
/// статистику. Поля результата — те же, что у `stats` в ответе `GET /stats`.
#[tauri::command]
async fn reset_stats_ledger(state: tauri::State<'_, AppState>) -> Result<stats::Stats, String> {
    if let Some(p) = stats_ledger::path() {
        stats_ledger::clear_at(&p);
    }
    state.hub.invalidate_stats().await;
    let (stats, _cached) = state.hub.ensure_stats(true).await;
    Ok(stats)
}

fn main() {
    set_app_user_model_id();
    crate::toast::ensure_aumid_registered();
    // Структурированный лог: уровень через RUST_LOG (по умолчанию info для
    // нашего крейта, warn для остальных). Инициализируем до старта хаба.
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "pi_tray_monitor=info,warn".into()),
        )
        .try_init();
    // При панике/краше процесса штатный «Выход» из трея не стреляет — файл
    // общего секрета остался бы на диске. Ставим panic-hook: чистим токен и
    // отдаём управление стандартному hook (печать + abort/unwind).
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        crate::settings::remove_token();
        default_hook(info);
    }));
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_window_state::Builder::default().build())
        .setup(|app| {
            let store = Arc::new(Mutex::new(SessionStore::new()));
            let (tx, _rx) = broadcast::channel::<String>(64);
            let settings_state = settings::SettingsState::new(settings::load());
            // Общий секрет хаба на этот запуск приложения. Расширение и webview
            // читают его (из файла / через команду) и прикладывают к запросам.
            let token = Arc::new(settings::generate_token());
            // Канал graceful shutdown хаба: tx оставляем в HubState (заберём на
            // RunEvent::Exit), rx передаём в spawn_hub.
            let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel::<()>();
            let hub_state = hub::HubState {
                store: store.clone(),
                tx: tx.clone(),
                stats: Arc::new(Mutex::new(None)),
                stats_at: Arc::new(Mutex::new(std::time::Instant::now())),
                stats_sig: Arc::new(Mutex::new(None)),
                settings: settings_state.0.clone(),
                token,
                show: Arc::new(Mutex::new(None)),
                shutdown_tx: Arc::new(std::sync::Mutex::new(Some(shutdown_tx))),
            };
            let hub_for_app = hub_state.clone();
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
            let app_handle = app.handle().clone();
            {
                let h = hub_state.clone();
                // Колбек «показать окно» для эндпоинта /show (второй экземпляр).
                // Замыкание живёт в lib-крейте без tauri-типов.
                let ah = app_handle.clone();
                *h.show.blocking_lock() = Some(Box::new(move || {
                    use tauri::Manager;
                    if let Some(w) = ah.get_webview_window("list") {
                        let _ = w.show();
                        let _ = w.set_focus();
                    }
                }));
            }
            tauri::async_runtime::spawn(async move {
                let port = settings::hub_port();
                if let Err(e) = hub::spawn_hub(hub_state, shutdown_rx).await {
                    // Второй экземпляр: порт занят уже запущенным приложением.
                    // Будим существующее окно через /show и выходим, чтобы не
                    // плодить второй трей.
                    let shown = match settings::read_token() {
                        Some(tok) => wake_existing(port, &tok).await,
                        None => false,
                    };
                    if !shown {
                        eprintln!("Ошибка хаба pi-tray: {e}");
                        crate::toast::toast(
                            "Pi в трее",
                            &format!("Уже запущен (порт {port} занят)"),
                        );
                    }
                    app_handle.exit(0);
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
                    let mut prev_snap: Option<String> = None;
                    loop {
                        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                        // Под локом только быстрые операции (tick + snapshot +
                        // aggregate); сериализацию снимка делаем уже отпустив лок,
                        // чтобы параллельные /report не ждали кодирование JSON.
                        let (agg, snap) = {
                            let mut s = store.lock().await;
                            s.tick_reaper(std::time::Instant::now());
                            (s.aggregate(), s.snapshot())
                        };
                        let snap_json = serde_json::to_string(&snap).unwrap_or_default();
                        let snap_changed = prev_snap.as_deref() != Some(snap_json.as_str());
                        // Широковещаем только при изменении — иначе webview
                        // перестраивает таблицу каждую секунду без толку.
                        if snap_changed {
                            let _ = txr.send(snap_json.clone());
                            prev_snap = Some(snap_json);
                        }
                        let st = settings_state.0.lock().await.clone();
                        let mut current_keys: std::collections::HashSet<&String> =
                            std::collections::HashSet::with_capacity(snap.len());
                        for s in &snap {
                            current_keys.insert(&s.session_file);
                            let before = prev.get(&s.session_file).cloned().unwrap_or_default();
                            maybe_notify(s, &before, &st);
                            prev.insert(s.session_file.clone(), s.status.clone());
                        }
                        // Чистим prev от давно удалённых reaper'ом сессий, чтобы
                        // HashMap не рос безbounded за долгий аптайм.
                        prev.retain(|k, _| current_keys.contains(k));
                        // Иконку/тултип трея рендерим только при изменении
                        // снимка: render_icon делает 64×64 пиксельный проход +
                        // PNG-encode, и ежесекундный вызов на ровном месте —
                        // лишний CPU. Снимок меняется ровно тогда, когда меняется
                        // состав/статус сессий — этого достаточно для иконки.
                        if snap_changed {
                            let statuses: Vec<String> =
                                snap.iter().map(|s| s.status.clone()).collect();
                            tray::apply_aggregate(&apph, &agg, &statuses);
                        }
                    }
                });
            }
            // Budget-checker: раз в минуту проверяет today_cost/total_cost
            // против budget_daily/budget_monthly. Работает только при show_cost
            // и заданных лимитах. ensure_stats использует тот же кеш/подпись, что
            // и /stats (дёшево при неизменном каталоге). Уведомление срабатывает
            // один раз на каждое превышение (флаг сбрасывается, когда стоимость
            // опускается ниже лимита). В DND-окне глушится (как обычные тосты).
            {
                let hub_for_budget = hub_for_app.clone();
                tauri::async_runtime::spawn(async move {
                    let mut notified_daily = false;
                    let mut notified_monthly = false;
                    loop {
                        tokio::time::sleep(std::time::Duration::from_secs(60)).await;
                        let st = hub_for_budget.settings.lock().await.clone();
                        if !st.show_cost {
                            notified_daily = false;
                            notified_monthly = false;
                            continue;
                        }
                        let daily = st.budget_daily;
                        let monthly = st.budget_monthly;
                        if daily.is_none() && monthly.is_none() {
                            notified_daily = false;
                            notified_monthly = false;
                            continue;
                        }
                        let (stats, _cached) = hub_for_budget.ensure_stats(false).await;
                        let dnd = settings::is_dnd_now(&st, local_hour());
                        let sym = st.currency_symbol.as_str();
                        if let Some(limit) = daily {
                            if stats.today_cost >= limit {
                                if !notified_daily && !dnd {
                                    crate::toast::toast(
                                        "Pi",
                                        &format!(
                                            "Дневной бюджет {sym}{:.2} / {sym}{:.2}",
                                            stats.today_cost, limit
                                        ),
                                    );
                                    if st.sound {
                                        open_session::beep(open_session::NotifyKind::Budget);
                                    }
                                }
                                notified_daily = true;
                            } else {
                                notified_daily = false;
                            }
                        }
                        if let Some(limit) = monthly {
                            if stats.total_cost >= limit {
                                if !notified_monthly && !dnd {
                                    crate::toast::toast(
                                        "Pi",
                                        &format!(
                                            "Месячный бюджет {sym}{:.2} / {sym}{:.2}",
                                            stats.total_cost, limit
                                        ),
                                    );
                                    if st.sound {
                                        open_session::beep(open_session::NotifyKind::Budget);
                                    }
                                }
                                notified_monthly = true;
                            } else {
                                notified_monthly = false;
                            }
                        }
                    }
                });
            }
            tray::build_tray(app.handle(), settings_state.clone())?;
            app.manage(AppState {
                settings: settings_state,
                hub: hub_for_app,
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
            set_settings,
            get_hub_port,
            get_hub_token,
            reset_stats_ledger
        ])
        .build(tauri::generate_context!())
        .expect("error while running pi-tray-monitor");
    // RunEvent::Exit ловит штатное завершение (в т.ч. app.exit(0) из меню
    // «Выход» и из обработчика занятого порта). Удаляем файл общего секрета,
    // чтобы он не «зависал» на диске после нештатного выхода — panic-hook
    // выше покрывает крах, а здесь — нормальный путь. Дублирование с
    // tray::quit безобидно (remove_file на отсутствующем файле — no-op).
    app.run(|_app_handle, event| {
        if let tauri::RunEvent::Exit = event {
            // Сигналим хабу остановиться (WS-клиенты получат Close), затем
            // чистим файл токена. Sender берём из AppState, которым владеет app.
            if let Some(state) = _app_handle.try_state::<AppState>() {
                if let Some(tx) = state.hub.shutdown_tx.lock().ok().and_then(|mut g| g.take()) {
                    let _ = tx.send(());
                }
            }
            crate::settings::remove_token();
        }
    });
}

/// Пошлть POST /show уже запущенному экземпляру хаба (по общему секрету),
/// чтобы он показал и активировал окно. Fire-and-forget: достаточно факта
/// доставки запроса, ответ не проверяем.
async fn wake_existing(port: u16, token: &str) -> bool {
    use tokio::io::AsyncWriteExt;
    let mut s = match tokio::net::TcpStream::connect(("127.0.0.1", port)).await {
        Ok(s) => s,
        Err(_) => return false,
    };
    let req = format!(
        "POST /show HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    );
    s.write_all(req.as_bytes()).await.is_ok()
}

/// Назначить собственный AppUserModelID, чтобы toast-уведомления показывались
/// с иконкой/подписью приложения, а не PowerShell (winrt-notification по
/// умолчанию использует AUMID PowerShell). Вызывается один раз на старте.
#[cfg(windows)]
fn set_app_user_model_id() {
    use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
    unsafe {
        let _ = SetCurrentProcessExplicitAppUserModelID(windows::core::w!("com.earendil.pitray"));
    }
}

#[cfg(not(windows))]
fn set_app_user_model_id() {}

/// Текущий локальный час (0..23) для проверки DND. На Windows — через
/// GetLocalTime (без тащения chrono); на других ОС — UTC-час из SystemTime
/// (DND там всё равно редко используется, приложение Windows-ориентировано).
#[cfg(windows)]
fn local_hour() -> u8 {
    use windows::Win32::System::SystemInformation::GetLocalTime;
    unsafe {
        let st = GetLocalTime();
        st.wHour as u8
    }
}

#[cfg(not(windows))]
fn local_hour() -> u8 {
    // Грубый UTC-час: достаточно, чтобы DND-окно работало хоть как-то
    // на не-Windows (где приложение всё равно stub-овое).
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    ((secs / 3600) % 24) as u8
}
