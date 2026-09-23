#[cfg(windows)]
pub fn toast(title: &str, body: &str) {
    use winrt_notification::Toast;
    // Собственный AUMID приложения (задаётся в main через
    // SetCurrentProcessExplicitAppUserModelID и регистрируется в реестре
    // ensure_aumid_registered). Toast показывается с подписью приложения,
    // а не PowerShell.
    const APP_ID: &str = "com.earendil.pitray";
    match Toast::new(APP_ID).title(title).text1(body).show() {
        Ok(_) => (),
        Err(_) => powershell_fallback(title, body),
    }
}

/// AUMID приложения, используемый для toast-уведомлений.
#[cfg(windows)]
pub const AUMID: &str = "com.earendil.pitray";

/// Зарегистрировать AUMID в HKCU\Software\Classes\AppUserModelId, чтобы
/// Windows показывала toast с DisplayName приложения, а не PowerShell.
/// Без регистрации CreateToastNotifier(AUMID) молча не показывает уведомление.
/// Best-effort: ошибка регистрации не критична (fallback на PowerShell AUMID).
#[cfg(windows)]
pub fn ensure_aumid_registered() {
    use std::process::Command;
    let key = format!("HKCU\\Software\\Classes\\AppUserModelId\\{AUMID}");
    let _ = Command::new("reg")
        .args([
            "add",
            &key,
            "/v",
            "DisplayName",
            "/t",
            "REG_SZ",
            "/d",
            "Pi Tray Monitor",
            "/f",
        ])
        .output();
    // IconUri опционален; не задаём, чтобы не зависеть от пути иконки.
}

#[cfg(not(windows))]
pub fn ensure_aumid_registered() {}

#[cfg(not(windows))]
pub fn toast(title: &str, body: &str) {
    let _ = (title, body);
}

#[cfg(windows)]
fn powershell_fallback(title: &str, body: &str) {
    // Не плодим процессы powershell ради пустого тела.
    if body.is_empty() {
        return;
    }

    // Тот же AUMID, что у основного пути — иначе notifier по произвольному
    // 'title' тихо не покажет toast.
    let app_id = "com.earendil.pitray";
    // В одинарной PowerShell-строке экранируется только сама одинарная кавычка
    // (удвоением). Раньше заменяли ' на пробел — теряли данные.
    let safe_body = body.replace('\'', "''");
    let script = format!(
        "[Windows.UI.Notifications.ToastNotificationManager,Windows.UI.Notifications,ContentType=WindowsRuntime] > $null; \
         $xml = [Windows.UI.Notifications.ToastNotificationManager]::GetTemplateContent([Windows.UI.Notifications.ToastTemplateType]::ToastText01); \
         $xml.GetElementsByTagName('text')[0].AppendChild($xml.CreateTextNode('{safe_body}')) > $null; \
         [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('{app_id}').Show([Windows.UI.Notifications.ToastNotification]::new($xml))"
    );
    // title не используется в fallback — тело уведомления уже содержит имя сессии.
    let _ = title;
    // Ждём завершения процесса (fallback редок): иначе .spawn() плодит
    // осиротевшие powershell.exe при всплесках уведомлений. .output()
    // корректно переапает Child и не оставляет зомби-хендлов.
    let _ = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-Command", &script])
        .output();
}
