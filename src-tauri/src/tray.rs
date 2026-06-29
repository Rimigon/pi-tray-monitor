use crate::store::Aggregate;
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::TrayIconBuilder,
    AppHandle, Manager,
};

// Иконки встраиваются в бинарник на этапе компиляции, чтобы не зависеть от
// текущей директории (CWD) и от наличия файлов на диске при запуске .exe.
const ICON_IDLE: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/resources/icons/idle.png"
));
const ICON_WORKING: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/resources/icons/working.png"
));
const ICON_NEEDS: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/resources/icons/needs.png"
));
const ICON_ERROR: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/resources/icons/error.png"
));

fn icon_for(priority: &str) -> &'static [u8] {
    match priority {
        "error" => ICON_ERROR,
        "needs-you" => ICON_NEEDS,
        "working" => ICON_WORKING,
        _ => ICON_IDLE, // idle | calm
    }
}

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

fn make_image(bytes: &[u8]) -> Option<tauri::image::Image<'_>> {
    tauri::image::Image::from_bytes(bytes).ok()
}

pub fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let menu = Menu::new(app)?;
    let open = MenuItem::with_id(app, "open", "Открыть список", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Выход", true, None::<&str>)?;
    menu.append(&open)?;
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    menu.append(&quit)?;
    let icon =
        make_image(ICON_IDLE).ok_or_else(|| tauri::Error::AssetNotFound("idle icon".into()))?;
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
        if let Some(img) = make_image(icon_for(&agg.priority)) {
            let _ = tray.set_icon(Some(img));
        }
        let tip = format!(
            "Pi — {} (работает:{} внимания:{} ошибок:{})",
            priority_ru(&agg.priority),
            agg.working,
            agg.needs_you,
            agg.error
        );
        let _ = tray.set_tooltip(Some(&tip));
    }
}
