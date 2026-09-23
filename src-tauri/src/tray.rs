use crate::settings::SettingsState;
use crate::store::Aggregate;
use tauri::{
    menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem},
    tray::TrayIconBuilder,
    AppHandle, Emitter, Manager,
};

// Иконки рисуются на лету в icon.rs (кружок цвета приоритета + число сессий),
// чтобы в трее была видна «подпись» — сколько активных сессий.

// Человекочитаемая метка приоритета для тултипа.
fn priority_ru(priority: &str) -> &'static str {
    match priority {
        "error" => "ошибка",
        "needs-you" => "нужен ответ",
        "working" => "работает",
        "idle" => "ожидание",
        "calm" => "спокойно",
        _ => "—",
    }
}

/// Ссылки на чекбоксы настроек в меню трея — чтобы синхронизировать их
/// при изменении из окна приложения.
#[derive(Clone)]
pub struct TrayChecks {
    pub notify: CheckMenuItem<tauri::Wry>,
    pub sound: CheckMenuItem<tauri::Wry>,
}

pub fn build_tray(app: &AppHandle, settings: SettingsState) -> tauri::Result<()> {
    let menu = Menu::new(app)?;
    let open = MenuItem::with_id(app, "open", "Открыть список", true, None::<&str>)?;
    let autostart = CheckMenuItem::with_id(
        app,
        "autostart",
        "Автозапуск с Windows",
        true,
        crate::autostart::is_enabled(),
        None::<&str>,
    )?;

    let initial = {
        let guard = settings.0.blocking_lock();
        guard.clone()
    };
    let notify_item = CheckMenuItem::with_id(
        app,
        "notify",
        "Уведомления",
        true,
        initial.notifications,
        None::<&str>,
    )?;
    let sound_item =
        CheckMenuItem::with_id(app, "sound", "Звук", true, initial.sound, None::<&str>)?;

    let quit = MenuItem::with_id(app, "quit", "Выход", true, None::<&str>)?;
    menu.append(&open)?;
    menu.append(&autostart.clone())?;
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    menu.append(&notify_item.clone())?;
    menu.append(&sound_item.clone())?;
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    menu.append(&quit)?;
    let png = crate::icon::render_icon(&[]);
    let icon = tauri::image::Image::from_bytes(&png)
        .map_err(|e| tauri::Error::AssetNotFound(format!("tray icon: {e}")))?;
    let autostart_item = autostart.clone();
    let notify_ref = notify_item.clone();
    let sound_ref = sound_item.clone();
    let settings_state = settings.clone();
    TrayIconBuilder::with_id("main")
        .icon(icon)
        .menu(&menu)
        .tooltip("Pi в трее — спокойно")
        .on_menu_event(move |app, e| match e.id.as_ref() {
            "open" => {
                if let Some(w) = app.get_webview_window("list") {
                    let _ = w.show();
                    let _ = w.set_focus();
                }
            }
            "autostart" => {
                let want = !crate::autostart::is_enabled();
                if let Err(err) = crate::autostart::set_enabled(want) {
                    eprintln!("autostart: {err}");
                }
                let _ = autostart_item.set_checked(crate::autostart::is_enabled());
            }
            // muda сам переключает CheckMenuItem до отправки события, поэтому
            // читаем уже новое состояние и не трогаем галку повторно.
            "notify" => {
                let want = notify_ref.is_checked().unwrap_or(false);
                apply_toggle(app, settings_state.clone(), Some(want), None);
            }
            "sound" => {
                let want = sound_ref.is_checked().unwrap_or(false);
                apply_toggle(app, settings_state.clone(), None, Some(want));
            }
            "quit" => {
                // Чистим файл общего секрета, чтобы не оставлять его на диске
                // дольше работы приложения.
                crate::settings::remove_token();
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, e| {
            if let tauri::tray::TrayIconEvent::Click {
                button: tauri::tray::MouseButton::Left,
                button_state: tauri::tray::MouseButtonState::Up,
                ..
            } = e
            {
                let app = tray.app_handle();
                if let Some(w) = app.get_webview_window("list") {
                    let _ = w.show();
                    let _ = w.set_focus();
                }
            }
        })
        .build(app)?;

    app.manage(TrayChecks {
        notify: notify_item,
        sound: sound_item,
    });
    Ok(())
}

/// Применить переключение из меню трея: обновить общее состояние, сохранить
/// и сообщить окну. `notify`/`sound` = None → оставить как есть.
fn apply_toggle(app: &AppHandle, state: SettingsState, notify: Option<bool>, sound: Option<bool>) {
    let new = {
        let mut guard = state.0.blocking_lock();
        if let Some(n) = notify {
            guard.notifications = n;
        }
        if let Some(s) = sound {
            guard.sound = s;
        }
        crate::settings::save(&guard);
        guard.clone()
    };
    let _ = app.emit("settings-changed", &new);
}

/// Синхронизировать галки в меню трея под актуальные значения настроек
/// (вызывается при изменении из окна приложения).
pub fn sync_menu_checks(app: &AppHandle, notifications: bool, sound: bool) {
    if let Some(checks) = app.try_state::<TrayChecks>() {
        let _ = checks.notify.set_checked(notifications);
        let _ = checks.sound.set_checked(sound);
    }
}

pub fn apply_aggregate(app: &AppHandle, agg: &Aggregate, statuses: &[String]) {
    if let Some(tray) = app.tray_by_id("main") {
        let png = crate::icon::render_icon(statuses);
        if let Ok(img) = tauri::image::Image::from_bytes(&png) {
            let _ = tray.set_icon(Some(img));
        }
        let tip = format!(
            "Pi — {} (работает:{} внимания:{} ошибок:{}) · сессий: {}",
            priority_ru(&agg.priority),
            agg.working,
            agg.needs_you,
            agg.error,
            agg.total
        );
        let _ = tray.set_tooltip(Some(&tip));
    }
}
