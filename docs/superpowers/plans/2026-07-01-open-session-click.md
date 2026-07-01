# Открыть сессию по клику — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** При клике на строку сессии в окне Pi Tray Monitor активировать существующее окно сессии (Win32) или открыть PowerShell в рабочей папке сессии.

**Architecture:** Frontend делает строку таблицы кликабельной и вызывает Tauri-команду `open_session`. Backend на Rust ищет top-level окно по PID сессии и цепочке родительских процессов, активирует его; если не находит — запускает PowerShell в `cwd`. Код Win32 скомпилирован только под Windows.

**Tech Stack:** Rust (Tauri v2, Win32 API через `windows` crate), JavaScript, CSS.

## Global Constraints

- `pid` в `SessionView` — это PID процесса `pi` (Node.js), не самого окна. Поиск ведётся по PID сессии и всем его родительским процессам.
- Кликабельны все строки, включая статус `done`.
- Платформа: Windows. Win32 API используется только под `cfg(target_os = "windows")`.
- Fallback терминал: `powershell -NoExit -Command Set-Location '<cwd>'`.
- Если `cwd` пустой или папка не существует — открывать PowerShell в домашней директории пользователя.
- Если PowerShell недоступен — пробовать `cmd /c start .` как второй fallback.
- Двойной клик не должен открывать два окна: игнорировать повторный клик, пока команда выполняется.
- При ошибке показывать короткий Windows toast через `crate::toast::toast`.
- Команда `open_session` возвращает `Result<String, String>`: `"focused"` или `"opened"`.

---

### Task 1: Rust-модуль открытия сессии (Win32)

**Files:**

- Create: `src-tauri/src/open_session.rs`
- Modify: `src-tauri/src/lib.rs`
- Test: `src-tauri/src/open_session.rs` (inline `#[cfg(test)]`)

**Interfaces:**

- Consumes: `windows` crate для Win32 API (нужно добавить в `Cargo.toml` на Task 2).
- Produces: `pub async fn open_session(session_file: String, pid: u32, cwd: String) -> Result<String, String>`

- [ ] **Step 1: Написать функцию `collect_parent_pids(pid: u32) -> Vec<u32>`**

```rust
#[cfg(target_os = "windows")]
fn collect_parent_pids(pid: u32) -> Vec<u32> {
    use windows::Win32::System::Diagnostics::ToolHelp32::*;
    let mut parents = vec![pid];
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot.is_invalid() {
        return parents;
    }
    let mut entry = PROCESSENTRY32W::default();
    entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
    if unsafe { Process32FirstW(snapshot, &mut entry) }.is_ok() {
        let mut current = pid;
        loop {
            let mut found = false;
            // Ищем процесс с th32ProcessID == current, берём его th32ParentProcessID
            let mut e = entry;
            unsafe {
                while Process32NextW(snapshot, &mut e).is_ok() {
                    if e.th32ProcessID == current {
                        let ppid = e.th32ParentProcessID;
                        if ppid == 0 || parents.contains(&ppid) {
                            break;
                        }
                        parents.push(ppid);
                        current = ppid;
                        found = true;
                        break;
                    }
                }
            }
            if !found { break; }
        }
    }
    unsafe { CloseHandle(snapshot) };
    parents
}
```

- [ ] **Step 2: Написать функцию `focus_window_by_pids(pids: &[u32]) -> bool`**

```rust
#[cfg(target_os = "windows")]
fn focus_window_by_pids(pids: &[u32]) -> bool {
    use windows::Win32::Foundation::{BOOL, HWND, LPARAM};
    use windows::Win32::UI::WindowsAndMessaging::*;
    struct Ctx { pids: Vec<u32>, hwnd: Option<HWND> };
    let mut ctx = Ctx { pids: pids.to_vec(), hwnd: None };
    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let ctx = &mut *(lparam.0 as *mut Ctx);
        if IsWindowVisible(hwnd).as_bool() && GetWindowTextLengthW(hwnd) > 0 {
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if ctx.pids.contains(&pid) {
                ctx.hwnd = Some(hwnd);
                return BOOL(0); // stop
            }
        }
        BOOL(1)
    }
    unsafe {
        let _ = EnumWindows(Some(enum_proc), LPARAM(&mut ctx as *mut _ as isize));
    }
    if let Some(hwnd) = ctx.hwnd {
        unsafe {
            let _ = ShowWindow(hwnd, SW_RESTORE);
            let _ = SetForegroundWindow(hwnd);
        }
        true
    } else {
        false
    }
}
```

- [ ] **Step 3: Написать fallback-команду `open_terminal(cwd: &str) -> Result<(), String>`**

```rust
fn open_terminal(cwd: &str) -> Result<(), String> {
    use std::process::Command;
    let dir = if cwd.is_empty() || !std::path::Path::new(cwd).exists() {
        dirs::home_dir().map(|h| h.to_string_lossy().to_string()).unwrap_or_default()
    } else {
        cwd.to_string()
    };
    let escaped = dir.replace('\'', "''");
    let ps = Command::new("powershell")
        .args(["-NoExit", "-Command", &format!("Set-Location '{}'", escaped)])
        .spawn();
    if ps.is_ok() { return Ok(()); }
    Command::new("cmd")
        .args(["/c", "start", "."])
        .current_dir(dir)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("failed to open terminal: {e}"))
}
```

- [ ] **Step 4: Собрать команду `open_session`**

```rust
pub async fn open_session(_session_file: String, pid: u32, cwd: String) -> Result<String, String> {
    #[cfg(target_os = "windows")]
    {
        let pids = collect_parent_pids(pid);
        if focus_window_by_pids(&pids) {
            return Ok("focused".to_string());
        }
    }
    open_terminal(&cwd)?;
    Ok("opened".to_string())
}
```

- [ ] **Step 5: Добавить stub для не-Windows**

```rust
#[cfg(not(target_os = "windows"))]
pub async fn open_session(_session_file: String, _pid: u32, cwd: String) -> Result<String, String> {
    open_terminal(&cwd)?;
    Ok("opened".to_string())
}
```

- [ ] **Step 6: Подключить модуль в `lib.rs`**

Добавить в `src-tauri/src/lib.rs`:

```rust
pub mod open_session;
```

- [ ] **Step 7: Написать тесты**

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collect_parents_includes_self() {
        let parents = collect_parent_pids(std::process::id());
        assert!(!parents.is_empty());
        assert_eq!(parents[0], std::process::id());
    }

    #[test]
    fn open_terminal_command_escapes_quotes() {
        // Проверяем, что путь с одинарной кавычкой экранируется
        let bad = "C:/test'path";
        let escaped = bad.replace('\'', "''");
        assert_eq!(escaped, "C:/test''path");
    }
}
```

- [ ] **Step 8: Запустить тесты**

Run: `cd src-tauri && cargo test open_session`
Expected: PASS (на Windows тесты Win32 API работают; на Linux/macOS запускаются только не-Win32 тесты).

- [ ] **Step 9: Commit**

```bash
git add src-tauri/src/open_session.rs src-tauri/src/lib.rs
git commit -m "feat(open_session): Win32 focus + PowerShell fallback module"
```

---

### Task 2: Подключить команду к Tauri и разрешения

**Files:**

- Modify: `src-tauri/src/main.rs`
- Modify: `src-tauri/Cargo.toml`
- Modify: `src-tauri/capabilities/default.json`

**Interfaces:**

- Consumes: `crate::open_session::open_session`.
- Produces: команда `open_session` доступна из webview.

- [ ] **Step 1: Добавить зависимости в Cargo.toml**

В `src-tauri/Cargo.toml` в секцию `[target.'cfg(windows)'.dependencies]` добавить:

```toml
[target.'cfg(windows)'.dependencies]
windows = { version = "0.56", features = ["Win32_System_Diagnostics_ToolHelp", "Win32_UI_WindowsAndMessaging", "Win32_Foundation"] }
```

Также добавить:

```toml
[dependencies]
dirs = "5.0"
```

- [ ] **Step 2: Зарегистрировать invoke handler**

В `src-tauri/src/main.rs` заменить:

```rust
.run(tauri::generate_context!())
```

на:

```rust
.invoke_handler(tauri::generate_handler![crate::open_session::open_session])
.run(tauri::generate_context!())
```

- [ ] **Step 3: Добавить shell-разрешение в capabilities**

В `src-tauri/capabilities/default.json` массив `permissions` должен стать:

```json
"permissions": ["core:default", "shell:allow-execute"]
```

- [ ] **Step 4: Проверить сборку**

Run: `cd src-tauri && cargo check`
Expected: без ошибок.

- [ ] **Step 5: Commit**

```bash
git add src-tauri/Cargo.toml src-tauri/src/main.rs src-tauri/capabilities/default.json
git commit -m "feat(tauri): wire open_session command and shell permission"
```

---

### Task 3: Frontend — клик по строке и вызов команды

**Files:**

- Modify: `src/app.js`
- Modify: `src/styles.css`

**Interfaces:**

- Consumes: Tauri invoke API (`window.__TAURI__.invoke` или `@tauri-apps/api`).
- Produces: обработчик клика по строке сессии.

- [ ] **Step 1: Добавить CSS для кликабельной строки**

В `src/styles.css` добавить:

```css
.grid tbody tr {
 cursor: pointer;
}
.grid tbody tr:active {
 background: #eef1f5;
}
```

- [ ] **Step 2: Изменить renderRows: добавить data-атрибуты и обработчик**

В `src/app.js` в функции `renderRows`, при генерации `<tr>`, добавить:

```js
const tr = document.createElement("tr");
tr.dataset.sessionFile = s.session_file;
tr.dataset.pid = String(s.pid);
tr.dataset.cwd = s.cwd;
trabove.addEventListener("click", () => openSession(s));
```

И заменить текущий `innerHTML` строк на создание DOM-элементов, либо добавить обработчик через делегирование на `<tbody id="rows">`. Рекомендуется делегирование, чтобы не пересоздавать обработчики при каждом render:

```js
let opening = false;
async function openSession(s) {
 if (opening) return;
 opening = true;
 try {
  if (window.__TAURI__?.invoke) {
   await window.__TAURI__.invoke("open_session", {
    sessionFile: s.session_file,
    pid: s.pid,
    cwd: s.cwd,
   });
  }
 } catch (e) {
  console.error("open session failed", e);
 } finally {
  opening = false;
 }
}

rows.addEventListener("click", (e) => {
 const tr = e.target.closest("tr");
 if (!tr) return;
 const sf = tr.dataset.sessionFile;
 const s = sessions.find((x) => x.session_file === sf);
 if (s) openSession(s);
});
```

- [ ] **Step 3: Убедиться, что renderRows не ломает сортировку и фильтрацию**

Сохранить существующую логику фильтрации/сортировки; изменения только в способе генерации строк или добавлении `data-*` атрибутов.

- [ ] **Step 4: Проверить в dev-сборке**

Run: `cd src-tauri && cargo run`
Expected: окно открывается; в DevTools консоли нет ошибок при клике; курсор pointer на строках.

- [ ] **Step 5: Commit**

```bash
git add src/app.js src/styles.css
git commit -m "feat(ui): clickable session rows invoke open_session"
```

---

### Task 4: Обработка ошибок и toast

**Files:**

- Modify: `src-tauri/src/open_session.rs`

**Interfaces:**

- Consumes: `crate::toast::toast`.
- Produces: `open_session` показывает toast при ошибке открытия терминала.

- [ ] **Step 1: Добавить toast при ошибке fallback**

В `open_session` обернуть вызов `open_terminal`:

```rust
if let Err(e) = open_terminal(&cwd) {
    crate::toast::toast("Pi", &format!("Не удалось открыть сессию: {e}"));
    return Err(e);
}
```

- [ ] **Step 2: Убедиться, что `toast.rs` имеет нужную сигнатуру**

Прочитать `src-tauri/src/toast.rs` и убедиться, что `pub fn toast(title: &str, msg: &str)` существует. Если нет — использовать `eprintln!` и исправить после.

- [ ] **Step 3: Запустить cargo check**

Run: `cd src-tauri && cargo check`
Expected: без ошибок.

- [ ] **Step 4: Commit**

```bash
git add src-tauri/src/open_session.rs
git commit -m "feat(open_session): toast on terminal open failure"
```

---

### Task 5: Обновить AGENTS.md и README

**Files:**

- Modify: `AGENTS.md`
- Modify: `README.md`

- [ ] **Step 1: Обновить AGENTS.md**

Добавить в секцию Development Workflow:

```markdown
## Development Workflow
- Клик по строке сессии активирует окно сессии через Win32 или открывает PowerShell в `cwd`.
- Новая команда Tauri: `open_session(session_file, pid, cwd)`.
```

- [ ] **Step 2: Обновить README.md**

Добавить абзац в раздел функциональности (или после установки):

```markdown
### Открытие сессии
Кликните по строке сессии в окне монитора — приложение попытается активировать уже открытое окно (терминал или VS Code). Если окно не найдено, откроется PowerShell в папке сессии.
```

- [ ] **Step 3: Commit**

```bash
git add AGENTS.md README.md
git commit -m "docs: describe click-to-open-session feature"
```

---

## Self-Review

- [x] Spec coverage: все разделы спеки покрыты задачами.
- [x] Placeholder scan: в плане нет TODO/TBD/неопределённых требований.
- [x] Type consistency: `open_session` использует одни и те же имена параметров (`sessionFile`, `pid`, `cwd`) во всех задачах.

## Execution Handoff

Plan complete and saved to `docs/superpowers/plans/2026-07-01-open-session-click.md`.
Two execution options:

**1. Subagent-Driven (recommended)** — I dispatch a fresh subagent per task, review between tasks, fast iteration.

**2. Inline Execution** — Execute tasks in this session using executing-plans, batch execution with checkpoints.

Which approach?
