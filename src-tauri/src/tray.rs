use crate::store::Aggregate;
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::TrayIconBuilder,
    AppHandle, Manager,
};

pub fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let menu = Menu::new(app)?;
    let open = MenuItem::with_id(app, "open", "Open list", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    menu.append(&open)?;
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    menu.append(&quit)?;
    TrayIconBuilder::with_id("main")
        .icon(tauri::image::Image::from_path("resources/icons/idle.png")?)
        .menu(&menu)
        .tooltip("Pi Tray — idle")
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
        let icon = match agg.priority.as_str() {
            "error" => "resources/icons/error.png",
            "needs-you" => "resources/icons/needs.png",
            "working" => "resources/icons/working.png",
            _ => "resources/icons/idle.png",
        };
        if let Ok(img) = tauri::image::Image::from_path(icon) {
            let _ = tray.set_icon(Some(img));
        }
        let tip = format!(
            "Pi Tray — {} (w:{} needs:{} err:{})",
            agg.priority, agg.working, agg.needs_you, agg.error
        );
        let _ = tray.set_tooltip(Some(&tip));
    }
}
