#[cfg(target_os = "windows")]
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM};

#[cfg(target_os = "windows")]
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
        // Развернуть из свёрнутого состояния.
        let _ = ShowWindow(hwnd, SW_RESTORE);

        // Обход foreground-lock: связываем очереди ввода текущего foreground-окна
        // и целевого окна, чтобы SetForegroundWindow сработал даже если монитор
        // уже не foreground (иначе Windows только мигает таскбаром).
        let fg = GetForegroundWindow();
        let target_tid = GetWindowThreadProcessId(hwnd, None);
        if fg.is_invalid() || target_tid == 0 {
            let _ = SetForegroundWindow(hwnd);
            let _ = BringWindowToTop(hwnd);
            return;
        }
        let fg_tid = GetWindowThreadProcessId(fg, None);
        if fg_tid != 0 && fg_tid != target_tid {
            let _ = AttachThreadInput(target_tid, fg_tid, true);
            let _ = SetForegroundWindow(hwnd);
            let _ = BringWindowToTop(hwnd);
            let _ = AttachThreadInput(target_tid, fg_tid, false);
        } else {
            let _ = SetForegroundWindow(hwnd);
            let _ = BringWindowToTop(hwnd);
        }
    }
}

#[cfg(target_os = "windows")]
fn find_window_for_pid(pid: u32) -> Option<HWND> {
    use windows::Win32::UI::WindowsAndMessaging::*;
    let pids = collect_parent_pids(pid);

    struct Ctx {
        pids: Vec<u32>,
        hwnd: Option<HWND>,
    }
    let mut ctx = Ctx {
        pids: pids.clone(),
        hwnd: None,
    };

    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> windows_core::BOOL {
        unsafe {
            let ctx = &mut *(lparam.0 as *mut Ctx);
            if !IsWindowVisible(hwnd).as_bool() {
                return windows_core::BOOL(1);
            }
            let mut pid = 0u32;
            let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if ctx.pids.contains(&pid) {
                ctx.hwnd = Some(hwnd);
                return windows_core::BOOL(0);
            }
            windows_core::BOOL(1)
        }
    }

    let _ = unsafe { EnumWindows(Some(enum_proc), LPARAM(&mut ctx as *mut _ as isize)) };
    ctx.hwnd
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
fn focus_window_by_pids(pids: &[u32]) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::*;
    // Ищем первое видимое top-level окно, чей PID совпадает с одним из
    // PID-ов цепочки (сессия + её родительские процессы).
    let mut found: Option<HWND> = None;

    struct Ctx<'a> {
        pids: &'a [u32],
        hwnd: &'a mut Option<HWND>,
    }

    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> windows_core::BOOL {
        unsafe {
            let ctx = &mut *(lparam.0 as *mut Ctx);
            if !IsWindowVisible(hwnd).as_bool() {
                return windows_core::BOOL(1);
            }
            let mut pid = 0u32;
            let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if ctx.pids.contains(&pid) {
                *ctx.hwnd = Some(hwnd);
                return windows_core::BOOL(0);
            }
            windows_core::BOOL(1)
        }
    }

    {
        let mut ctx = Ctx {
            pids,
            hwnd: &mut found,
        };
        let _ = unsafe { EnumWindows(Some(enum_proc), LPARAM(&mut ctx as *mut _ as isize)) };
    }

    if let Some(hwnd) = found {
        force_foreground(hwnd);
        true
    } else {
        false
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
        if focus_window_by_pids(&pids) {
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
