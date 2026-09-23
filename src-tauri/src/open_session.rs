#[cfg(target_os = "windows")]
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM};

#[cfg(target_os = "windows")]
#[allow(clippy::field_reassign_with_default)]
fn collect_parent_pids(pid: u32) -> Vec<u32> {
    use windows::Win32::System::Diagnostics::ToolHelp::*;
    let mut parents = vec![pid];
    let snapshot = match unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) } {
        Ok(h) => h,
        Err(_) => return parents,
    };
    if snapshot.is_invalid() {
        return parents;
    }

    let mut first = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let has_first = unsafe { Process32FirstW(snapshot, &mut first).is_ok() };
    if !has_first {
        let _ = unsafe { CloseHandle(snapshot) };
        return parents;
    }

    // Build a map pid -> parent once, then walk parents without re-scanning.
    let mut parent_of: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();
    let mut entry = first;
    loop {
        parent_of.insert(entry.th32ProcessID, entry.th32ParentProcessID);
        let mut next = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if unsafe { Process32NextW(snapshot, &mut next).is_err() } {
            break;
        }
        entry = next;
    }
    let _ = unsafe { CloseHandle(snapshot) };

    let mut current = pid;
    while let Some(&ppid) = parent_of.get(&current) {
        if ppid == 0 || parents.contains(&ppid) {
            break;
        }
        parents.push(ppid);
        current = ppid;
    }
    parents
}

#[cfg(target_os = "windows")]
fn force_foreground(hwnd: HWND) {
    use windows::Win32::System::Threading::AttachThreadInput;
    use windows::Win32::UI::WindowsAndMessaging::*;
    unsafe {
        // Разворачиваем только свёрнутое: SW_RESTORE на развёрнутом окне
        // снимает разворот, и окно «прыгает» с maximized на предыдущий размер.
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }

        // Обход foreground-lock: связываем очереди ввода текущего foreground-окна
        // и целевого, иначе SetForegroundWindow только мигает таскбаром.
        let fg = GetForegroundWindow();
        let target_tid = GetWindowThreadProcessId(hwnd, None);
        let fg_tid = if fg.is_invalid() {
            0
        } else {
            GetWindowThreadProcessId(fg, None)
        };
        let attached = fg_tid != 0 && fg_tid != target_tid && {
            let _ = AttachThreadInput(target_tid, fg_tid, true);
            true
        };

        let _ = BringWindowToTop(hwnd);
        let _ = SetForegroundWindow(hwnd);
        // Electron (VS Code, Cursor) часто игнорирует SetForegroundWindow и
        // остаётся за другим окном. SetWindowPos поднимает окно в z-порядке.
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOP),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
        );

        if attached {
            let _ = AttachThreadInput(target_tid, fg_tid, false);
        }

        // Последняя попытка: старый API переключения на окно. Работает там,
        // где SetForegroundWindow отказывает по политике foreground-lock.
        if GetForegroundWindow() != hwnd {
            SwitchToThisWindow(hwnd, true);
        }
    }
}

/// Служебные классы окон: ввод/IME, тултипы, скрытые посредники Electron.
/// Поднимать их наверх бессмысленно, а именно они попадались первыми.
#[cfg(target_os = "windows")]
fn is_noise_class(class: &str) -> bool {
    let c = class.to_ascii_lowercase();
    c.contains("msctf")
        || c.contains("imewindow")
        || c == "ime"
        || c.contains("tooltip")
        || c.contains("messagewindow")
        || c.contains("crashpad")
        || c.contains("intermediate d3d")
        || c == "progman"
        || c == "shell_traywnd"
}

/// Настоящие окна приложений, где обычно живёт терминал с сессией: Electron
/// (VS Code, Cursor и подобные), Windows Terminal, conhost, mintty.
#[cfg(target_os = "windows")]
fn class_rank(class: &str) -> i64 {
    match class {
        "Chrome_WidgetWin_1" => 4_000_000,
        "CASCADIA_HOSTING_WINDOW_CLASS" => 3_000_000,
        "ConsoleWindowClass" => 2_000_000,
        "mintty" => 1_000_000,
        _ => 0,
    }
}

#[cfg(target_os = "windows")]
fn window_class(hwnd: HWND) -> String {
    use windows::Win32::UI::WindowsAndMessaging::GetClassNameW;
    let mut buf = [0u16; 256];
    let n = unsafe { GetClassNameW(hwnd, &mut buf) };
    if n <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..n as usize])
}

#[cfg(target_os = "windows")]
fn window_title(hwnd: HWND) -> String {
    use windows::Win32::UI::WindowsAndMessaging::{GetWindowTextLengthW, GetWindowTextW};
    let len = unsafe { GetWindowTextLengthW(hwnd) };
    if len <= 0 {
        return String::new();
    }
    let mut buf = vec![0u16; len as usize + 1];
    let n = unsafe { GetWindowTextW(hwnd, &mut buf) };
    if n <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..n as usize])
}

#[cfg(target_os = "windows")]
fn window_area(hwnd: HWND) -> i64 {
    use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;
    let mut r = windows::Win32::Foundation::RECT::default();
    let _ = unsafe { GetWindowRect(hwnd, &mut r) };
    let w = (r.right - r.left).max(0) as i64;
    let h = (r.bottom - r.top).max(0) as i64;
    w * h
}

/// Выбрать окно для сессии: одно из видимых окон цепочки процессов.
///
/// Раньше бралось просто первое видимое окно с подходящим PID. У VS Code
/// (Electron) таких окон много: служебные окна ввода и посредники тоже
/// принадлежат Code.exe и видимы, поэтому наверх поднималось невидимое окно,
/// и «Открыть / фокус на окно» ничего не делал. Теперь окно выбирается по
/// классу, размеру и заголовку, плюс бонус за совпадение с именем папки
/// сессии: тогда из нескольких окон редактора выбирается нужное.
#[cfg(target_os = "windows")]
fn pick_window(pids: &[u32], hint: Option<&str>) -> Option<HWND> {
    use windows::Win32::UI::WindowsAndMessaging::*;

    struct Ctx<'a> {
        pids: &'a [u32],
        hint_lc: Option<String>,
        best: Option<(i64, HWND)>,
    }

    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> windows_core::BOOL {
        unsafe {
            let ctx = &mut *(lparam.0 as *mut Ctx);
            if !IsWindowVisible(hwnd).as_bool() {
                return windows_core::BOOL(1);
            }
            let mut pid = 0u32;
            let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if !ctx.pids.contains(&pid) {
                return windows_core::BOOL(1);
            }
            let class = window_class(hwnd);
            if is_noise_class(&class) {
                return windows_core::BOOL(1);
            }
            let title = window_title(hwnd);
            if title.is_empty() {
                return windows_core::BOOL(1);
            }
            let area = window_area(hwnd);
            // Отсекаем полоски и всплывашки: настоящее окно крупнее 300x200.
            if area < 300 * 200 {
                return windows_core::BOOL(1);
            }
            let mut score = class_rank(&class) + area / 1000;
            if let Some(h) = &ctx.hint_lc {
                if title.to_lowercase().contains(h.as_str()) {
                    score += 500_000;
                }
            }
            match ctx.best {
                Some((s, _)) if s >= score => {}
                _ => ctx.best = Some((score, hwnd)),
            }
            windows_core::BOOL(1)
        }
    }

    let mut ctx = Ctx {
        pids,
        hint_lc: hint.map(|h| h.to_lowercase()),
        best: None,
    };
    let _ = unsafe { EnumWindows(Some(enum_proc), LPARAM(&mut ctx as *mut _ as isize)) };
    ctx.best.map(|(_, hwnd)| hwnd)
}

#[cfg(target_os = "windows")]
fn find_window_for_pid(pid: u32) -> Option<HWND> {
    pick_window(&collect_parent_pids(pid), None)
}

/// true, если окно сессии (найденное по PID) сейчас в фокусе —
/// значит пользователь уже смотрит на него, уведомлять не нужно.
#[cfg(target_os = "windows")]
pub fn is_session_foreground(pid: u32) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::*;
    let Some(hwnd) = find_window_for_pid(pid) else {
        return false;
    };
    unsafe { GetForegroundWindow() == hwnd }
}

/// Вид уведомления/звука под событие сессии.
pub enum NotifyKind {
    Done,
    Error,
    NeedsYou,
    /// Превышение бюджета стоимости (опциональная фича).
    Budget,
}

/// Системный звук Windows под тип события.
pub fn beep(kind: NotifyKind) {
    #[cfg(target_os = "windows")]
    {
        use windows::Win32::System::Diagnostics::Debug::MessageBeep;
        use windows::Win32::UI::WindowsAndMessaging::*;
        let mb = match kind {
            NotifyKind::Done => MB_ICONASTERISK,
            NotifyKind::Error => MB_ICONERROR,
            NotifyKind::NeedsYou => MB_ICONEXCLAMATION,
            NotifyKind::Budget => MB_ICONWARNING,
        };
        unsafe {
            let _ = MessageBeep(mb);
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = kind;
    }
}

#[cfg(target_os = "windows")]
fn focus_window_by_pids(pids: &[u32], hint: Option<&str>) -> bool {
    match pick_window(pids, hint) {
        Some(hwnd) => {
            force_foreground(hwnd);
            true
        }
        None => false,
    }
}

/// Имя последней папки в cwd: в заголовке окна редактора обычно есть имя
/// рабочей папки, это помогает выбрать нужное окно из нескольких открытых.
fn folder_hint(cwd: &str) -> Option<String> {
    let name = cwd
        .trim_end_matches(['\\', '/'])
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or("")
        .trim()
        .to_string();
    if name.len() < 3 {
        None
    } else {
        Some(name)
    }
}

fn open_terminal(cwd: &str) -> Result<(), String> {
    use std::process::Command;
    let dir = if cwd.is_empty() || !std::path::Path::new(cwd).exists() {
        dirs::home_dir()
            .map(|h| h.to_string_lossy().to_string())
            .unwrap_or_default()
    } else {
        cwd.to_string()
    };

    if dir.is_empty() {
        return Err("no home directory and no cwd".to_string());
    }

    let escaped = dir.replace('\'', "''");
    let ps = Command::new("powershell")
        .args([
            "-NoExit",
            "-Command",
            &format!("Set-Location '{}'", escaped),
        ])
        .spawn();
    if ps.is_ok() {
        return Ok(());
    }
    Command::new("cmd")
        .args(["/c", "start", "."])
        .current_dir(dir)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("failed to open terminal: {e}"))
}

#[tauri::command]
pub async fn open_session(_session_file: String, pid: u32, cwd: String) -> Result<String, String> {
    #[cfg(target_os = "windows")]
    {
        let pids = collect_parent_pids(pid);
        let hint = folder_hint(&cwd);
        if focus_window_by_pids(&pids, hint.as_deref()) {
            return Ok("focused".to_string());
        }
    }

    if let Err(e) = open_terminal(&cwd) {
        crate::toast::toast("Pi", &format!("Не удалось открыть сессию: {e}"));
        return Err(e);
    }
    Ok("opened".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(target_os = "windows")]
    fn collect_parents_includes_self() {
        let parents = collect_parent_pids(std::process::id());
        assert!(!parents.is_empty());
        assert_eq!(parents[0], std::process::id());
    }

    #[test]
    fn open_terminal_escapes_quotes() {
        let bad = "C:/test'path";
        let escaped = bad.replace('\'', "''");
        assert_eq!(escaped, "C:/test''path");
    }
}
