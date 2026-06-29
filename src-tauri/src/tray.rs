use crate::store::Aggregate;
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::TrayIconBuilder,
    AppHandle, Manager,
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

pub fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let menu = Menu::new(app)?;
    let open = MenuItem::with_id(app, "open", "Открыть список", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Выход", true, None::<&str>)?;
    menu.append(&open)?;
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    menu.append(&quit)?;
    let png = crate::icon::render_icon("calm", 0);
    let icon = tauri::image::Image::from_bytes(&png)
        .map_err(|e| tauri::Error::AssetNotFound(format!("tray icon: {e}")))?;
    TrayIconBuilder::with_id("main")
        .icon(icon)
        .menu(&menu)
        .tooltip("Pi в трее — спокойно")
        .on_menu_event(|app, e| match e.id.as_ref() {
            "open" => {
                if let Some(w) = app.get_webview_window("list") {
                    let _ = w.show();
                    let _ = w.set_focus();
                }
            }
            "quit" => {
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
    Ok(())
}

pub fn apply_aggregate(app: &AppHandle, agg: &Aggregate) {
    if let Some(tray) = app.tray_by_id("main") {
        let png = crate::icon::render_icon(&agg.priority, agg.total);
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
