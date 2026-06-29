// Автозапуск с Windows через per-user ключ реестра Run (без прав админа).
// Переключается из меню трея. Использует reg.exe, чтобы не тащить крейты.

use std::process::Command;

const KEY: &str = "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const VAL: &str = "PiTrayMonitor";

/// Путь к текущему исполняемому файлу (для записи в реестр).
pub fn exe_path() -> Option<String> {
    std::env::current_exe()
        .ok()
        .map(|p| p.to_string_lossy().replace('/', "\\"))
}

/// Включён ли автозапуск (значение присутствует в реестре).
pub fn is_enabled() -> bool {
    Command::new("reg")
        .args(["query", KEY, "/v", VAL])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// Включить/выключить автозапуск.
pub fn set_enabled(on: bool) -> Result<(), String> {
    let r = if on {
        let exe = exe_path().ok_or_else(|| "не удалось определить путь к exe".to_string())?;
        // Кавычки вокруг пути — чтобы Windows Run корректно запустил пути с пробелами.
        let val = format!("\"{exe}\"");
        Command::new("reg")
            .args(["add", KEY, "/v", VAL, "/t", "REG_SZ", "/d", &val, "/f"])
            .output()
    } else {
        // Удаление несуществующего значения — не ошибка для пользователя.
        let out = Command::new("reg")
            .args(["delete", KEY, "/v", VAL, "/f"])
            .output();
        match out {
            Ok(o) if o.status.success() => return Ok(()),
            Ok(_) => return Ok(()), // уже выключено
            Err(e) => return Err(format!("reg: {e}")),
        }
    };
    match r {
        Ok(o) if o.status.success() => Ok(()),
        Ok(o) => Err(format!(
            "reg failed: {}",
            String::from_utf8_lossy(&o.stderr).trim()
        )),
        Err(e) => Err(format!("reg exec: {e}")),
    }
}
