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

/// Включён ли автозапуск. Раньше проверял лишь наличие значения в реестре —
/// после переезда/переустановки exe галка показывала «вкл», хотя Run указывал
/// на старый путь. Теперь сверяем нормализованный путь из реестра с текущим exe.
pub fn is_enabled() -> bool {
    let Some(cur) = exe_path() else {
        return false;
    };
    let out = match Command::new("reg").args(["query", KEY, "/v", VAL]).output() {
        Ok(o) => o,
        Err(_) => return false,
    };
    if !out.status.success() {
        return false;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    // Строка вида: `    PiTrayMonitor    REG_SZ    "C:\path\exe.exe"`.
    // Берём остаток после REG_SZ, чистим кавычки/пробелы и сравниваем пути.
    let reg_val = text
        .lines()
        .find(|l| l.to_ascii_lowercase().contains("reg_sz"))
        .and_then(|l| {
            let idx = l.to_ascii_lowercase().find("reg_sz")?;
            Some(l[idx + 6..].trim().trim_matches('"').to_string())
        })
        .unwrap_or_default();
    !reg_val.is_empty() && norm(reg_val) == norm(cur)
}

/// Нормализация пути для сравнения: нижний регистр, единые разделители.
fn norm(p: String) -> String {
    p.replace('/', "\\").to_ascii_lowercase()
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
