#[cfg(windows)]
pub fn toast(title: &str, body: &str) {
    use winrt_notification::Toast;
    match Toast::new(Toast::POWERSHELL_APP_ID)
        .title(title)
        .text1(body)
        .show()
    {
        Ok(_) => (),
        Err(_) => powershell_fallback(title, body),
    }
}

#[cfg(not(windows))]
pub fn toast(title: &str, body: &str) {
    let _ = (title, body);
}

#[cfg(windows)]
fn powershell_fallback(title: &str, body: &str) {
    let safe_body = body.replace('\'', " ");
    let script = format!(
        "[Windows.UI.Notifications.ToastNotificationManager,Windows.UI.Notifications,ContentType=WindowsRuntime] > $null; \
         $xml = [Windows.UI.Notifications.ToastNotificationManager]::GetTemplateContent([Windows.UI.Notifications.ToastTemplateType]::ToastText01); \
         $xml.GetElementsByTagName('text')[0].AppendChild($xml.CreateTextNode('{safe_body}')) > $null; \
         [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('{title}').Show([Windows.UI.Notifications.ToastNotification]::new($xml))"
    );
    let _ = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-Command", &script])
        .spawn();
}
