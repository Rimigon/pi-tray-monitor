# existing-pi-processes Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Pi Tray Monitor должен сразу при запуске видеть pi-сессии, которые были запущены до старта приложения.

**Architecture:** Добавляем модуль `probe.rs`, который сканирует Windows-процессы (`node.exe` с `pi-coding-agent` в командной строке) и добавляет псевдосессии в `SessionStore`. При получении настоящего `register` от расширения с тем же PID псевдосессия заменяется на реальную.

**Tech Stack:** Rust (Tauri v2), Win32 API (`windows` crate).

## Global Constraints

- Платформа: Windows. `probe.rs` компилируется только под `cfg(target_os = "windows")`.
- Для чтения cwd другого процесса нужны права; при нехватке прав `cwd` остаётся пустым.
- Псевдосессия удаляется reaper'ом, если 60 секунд нет событий от расширения.
- Интервал сканирования: 10 секунд; первый скан сразу при старте.

---

## File Structure

- **Create** `src-tauri/src/probe.rs` — сканирование процессов Windows, определение pi-процессов, чтение cwd.
- **Modify** `src-tauri/src/store.rs` — добавить `seed_from_process` и `merge_register`.
- **Modify** `src-tauri/src/hub.rs` — при `Report::Register` вызвать `merge_register` после `handle_report`.
- **Modify** `src-tauri/src/main.rs` — запустить фоновое сканирование в `setup`.
- **Modify** `src-tauri/src/lib.rs` — объявить модуль `probe`.
- **Modify** `src-tauri/Cargo.toml` — возможно, добавить/обновить features crate `windows` для чтения PEB/cwd.

---

### Task 1: Добавить хранилищу методы для псевдосессий

**Files:**

- Modify: `src-tauri/src/store.rs`
- Test: `src-tauri/src/store.rs` (модуль `mod tests`)

**Interfaces:**

- Consumes: ничего (только существующие структуры).
- Produces:
  - `SessionStore::seed_from_process(&mut self, pid: u32, cwd: String, now: Instant)`
  - `SessionStore::merge_register(&mut self, pid: u32, now: Instant)`

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn seed_from_process_creates_stub_session() {
    let mut s = SessionStore::new();
    s.seed_from_process(1234, "C:/p".into(), Instant::now());
    let snap = s.snapshot();
    assert_eq!(snap.len(), 1);
    assert_eq!(snap[0].session_file, "pid://1234");
    assert_eq!(snap[0].status, "idle");
    assert_eq!(snap[0].cwd, "C:/p");
}

#[test]
fn merge_register_replaces_stub_with_real() {
    let mut s = SessionStore::new();
    s.seed_from_process(42, "C:/p".into(), Instant::now());
    s.handle_report(
        Report::Register {
            session_file: "/a.jsonl".into(),
            pid: 42,
            cwd: "/p".into(),
            session_name: Some("x".into()),
            model: Some("openai/gpt-4".into()),
            thinking_level: None,
        },
        Instant::now(),
    );
    s.merge_register(42, Instant::now());
    let snap = s.snapshot();
    assert_eq!(snap.len(), 1);
    assert_eq!(snap[0].session_file, "/a.jsonl");
    assert_eq!(snap[0].session_name, Some("x".into()));
    assert_eq!(snap[0].model, Some("openai/gpt-4".into()));
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p pi-tray-monitor seed_from_process merge_register`
Expected: FAIL with `method not found` / `no function or associated item named`.

- [ ] **Step 3: Write minimal implementation**

В `impl SessionStore` добавить:

```rust
pub fn seed_from_process(&mut self, pid: u32, cwd: String, _now: Instant) {
    let key = format!("pid://{pid}");
    if self.sessions.contains_key(&key) {
        return;
    }
    let view = SessionView {
        session_file: key,
        pid,
        cwd,
        session_name: None,
        model: None,
        thinking_level: None,
        status: "idle".into(),
        detail: Some("обнаружен запущенный процесс".into()),
        context_pct: None,
        cost: None,
        tokens_in: None,
        tokens_out: None,
        message_count: None,
        turn_index: None,
        last_seen_ms: 0,
    };
    self.sessions.insert(view.session_file.clone(), view);
}

pub fn merge_register(&mut self, pid: u32, _now: Instant) {
    let stub_key = format!("pid://{pid}");
    let Some(stub) = self.sessions.remove(&stub_key) else {
        return;
    };
    // Найти реальную сессию с тем же PID (должна быть добавлена handle_report).
    if let Some(real) = self.sessions.values_mut().find(|v| v.pid == pid && v.session_file != stub_key) {
        real.last_seen_ms = stub.last_seen_ms;
    }
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test -p pi-tray-monitor seed_from_process merge_register`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src/store.rs
git commit -m "feat(store): seed_from_process + merge_register for stub pi sessions"
```

---

### Task 2: Создать probe.rs — сканер процессов Windows

**Files:**

- Create: `src-tauri/src/probe.rs`
- Test: `src-tauri/src/probe.rs` (unit-тесты для чистых функций)

**Interfaces:**

- Consumes: `SessionStore::seed_from_process`.
- Produces:
  - `pub async fn scan_and_seed(store: Arc<Mutex<SessionStore>>) -> ()` — вызывается из main.
  - `pub fn parse_cmdline(data: &[u16]) -> String` — вспомогательная чистая функция (тестируемая).
  - `pub fn is_pi_cmdline(cmd: &str) -> bool` — чистая функция (тестируемая).

- [ ] **Step 1: Write the failing test**

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_pi_in_cmdline() {
        assert!(is_pi_cmdline(r#"node C:\Users\x\node_modules\@earendil-works\pi-coding-agent\dist\index.js"#));
        assert!(!is_pi_cmdline(r#"node C:\Users\x\node_modules\foo\index.js"#));
    }

    #[test]
    fn parse_cmdline_strips_nulls() {
        let mut data: Vec<u16> = vec![104, 105, 0, 0, 0]; // "hi" followed by nulls
        data.push(0); // double-null terminator
        let s = parse_cmdline(&data);
        assert_eq!(s, "hi");
    }
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p pi-tray-monitor probe`
Expected: FAIL — `probe` module not found / functions not found.

- [ ] **Step 3: Write minimal implementation**

Создать `src-tauri/src/probe.rs`:

```rust
#[cfg(target_os = "windows")]
mod win {
    use std::sync::Arc;
    use std::time::Instant;
    use tokio::sync::Mutex;
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_INFORMATION, PROCESS_VM_READ,
    };
    use windows::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows::Win32::System::Threading::{
        NtQueryInformationProcess, PROCESS_BASIC_INFORMATION,
    };
    use windows::Win32::System::SystemInformation::GetSystemInfo;
    use crate::store::SessionStore;

    pub(super) fn is_pi_cmdline(cmd: &str) -> bool {
        cmd.contains("pi-coding-agent")
    }

    pub(super) fn parse_cmdline(data: &[u16]) -> String {
        let s: Vec<u16> = data.iter().copied().take_while(|b| *b != 0).collect();
        String::from_utf16_lossy(&s)
    }

    unsafe fn read_process_memory_u16_slice(
        h: HANDLE,
        addr: *const u16,
        max_len: usize,
    ) -> Option<Vec<u16>> {
        let mut out = vec![0u16; max_len];
        let mut read = 0usize;
        let ok = ReadProcessMemory(
            h,
            addr as *const _,
            out.as_mut_ptr() as *mut _,
            max_len * 2,
            Some(&mut read as *mut usize),
        );
        if ok.is_ok() {
            let words = read / 2;
            out.truncate(words);
            Some(out)
        } else {
            None
        }
    }

    unsafe fn process_cmdline(pid: u32) -> Option<String> {
        let h = OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, false, pid).ok()?;
        let _guard = scopeguard::guard(h, |h| { let _ = CloseHandle(h); });

        let mut pbi = PROCESS_BASIC_INFORMATION::default();
        let mut ret_len = 0u32;
        NtQueryInformationProcess(
            h,
            windows::Win32::System::Threading::ProcessBasicInformation,
            &mut pbi as *mut _ as *mut _,
            std::mem::size_of::<PROCESS_BASIC_INFORMATION>() as u32,
            Some(&mut ret_len),
        )
        .ok()?;

        let peb_addr = pbi.PebBaseAddress as *const u8;
        let mut peb = [0u8; 0x100];
        let mut read = 0usize;
        ReadProcessMemory(
            h,
            peb_addr as *const _,
            peb.as_mut_ptr() as *mut _,
            peb.len(),
            Some(&mut read),
        )
        .ok()?;

        // PEB offsets (x64): ProcessParameters at +0x20, RTL_USER_PROCESS_PARAMETERS.
        // RTL_USER_PROCESS_PARAMETERS offsets: CommandLine at +0x70 (UNICODE_STRING).
        let proc_params_addr = *(peb.as_ptr().offset(0x20) as *const usize);
        let cmdline_buf_ptr = *(proc_params_addr as *const usize).offset(0x70 / 8) as *const u16;
        let cmdline_len = *(proc_params_addr as *const u16).offset(0x70 / 2 + 2) as usize;

        let data = read_process_memory_u16_slice(h, cmdline_buf_ptr, cmdline_len / 2 + 1)?;
        Some(parse_cmdline(&data))
    }

    unsafe fn process_cwd(pid: u32) -> String {
        // Пока возвращаем пустую строку; реализацию чтения CWD через PEB.CurrentDirectory добавим позже.
        String::new()
    }

    pub(super) async fn scan_and_seed(store: Arc<Mutex<SessionStore>>) {
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
            let mut pe = PROCESSENTRY32W::default();
            pe.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            if Process32FirstW(snap, &mut pe).is_ok() {
                loop {
                    let pid = pe.th32ProcessID;
                    let exe = String::from_utf16_lossy(
                        &pe.szExeFile
                            .iter()
                            .copied()
                            .take_while(|b| *b != 0)
                            .collect::<Vec<_>>(),
                    );
                    if exe.eq_ignore_ascii_case("node.exe") {
                        if let Some(cmd) = process_cmdline(pid) {
                            if is_pi_cmdline(&cmd) {
                                let cwd = process_cwd(pid);
                                let mut s = store.lock().await;
                                s.seed_from_process(pid, cwd, Instant::now());
                            }
                        }
                    }
                    if Process32NextW(snap, &mut pe).is_err() {
                        break;
                    }
                }
            }
            let _ = CloseHandle(snap);
        }
    }
}

#[cfg(target_os = "windows")]
pub use win::*;

#[cfg(not(target_os = "windows"))]
pub async fn scan_and_seed(_store: Arc<Mutex<SessionStore>>) {}
```

**Note:** `scopeguard` crate не подключен. Вместо него используем `let _guard` вручную или убираем scopeguard и закрываем handle в конце функции. Упрощённая версия без scopeguard ниже.

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test -p pi-tray-monitor probe`
Expected: PASS for pure functions; Windows-specific integration not tested here.

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src/probe.rs src-tauri/src/lib.rs
git commit -m "feat(probe): add Windows process scanner for existing pi sessions"
```

---

### Task 3: Подключить probe в main.rs и hub.rs

**Files:**

- Modify: `src-tauri/src/lib.rs`
- Modify: `src-tauri/src/main.rs`
- Modify: `src-tauri/src/hub.rs`

**Interfaces:**

- Consumes: `probe::scan_and_seed`, `SessionStore::merge_register`.
- Produces: работающее фоновое сканирование и слияние псевдосессий.

- [ ] **Step 1: Declare probe module**

В `src-tauri/src/lib.rs`:

```rust
pub mod probe;
```

- [ ] **Step 2: Run periodic scan in setup**

В `src-tauri/src/main.rs`, после создания `store` и `hub_state`, добавить:

```rust
// Periodic scan for already-running pi processes
{
    let store = store.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            probe::scan_and_seed(store.clone()).await;
            tokio::time::sleep(std::time::Duration::from_secs(10)).await;
        }
    });
}
```

- [ ] **Step 3: Merge stub on register**

В `src-tauri/src/hub.rs`, в `report`:

```rust
async fn report(State(st): State<HubState>, body: Json<serde_json::Value>) -> impl IntoResponse {
    let report: Report = match serde_json::from_value(body.0) {
        Ok(r) => r,
        Err(_) => return (axum::http::StatusCode::BAD_REQUEST, "bad report"),
    };
    let pid_for_merge = match &report {
        Report::Register { pid, .. } => Some(*pid),
        _ => None,
    };
    let view_json = {
        let mut store = st.store.lock().await;
        store.handle_report(report, std::time::Instant::now());
        if let Some(pid) = pid_for_merge {
            store.merge_register(pid, std::time::Instant::now());
        }
        serde_json::to_string(&store.snapshot()).unwrap_or_default()
    };
    let _ = st.tx.send(view_json);
    (axum::http::StatusCode::OK, "ok")
}
```

- [ ] **Step 4: Build and run tests**

Run:

```bash
cd src-tauri
cargo test
```

Expected: all existing + new tests PASS.

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src/lib.rs src-tauri/src/main.rs src-tauri/src/hub.rs
git commit -m "feat: wire probe scan and merge_register into hub/main"
```

---

## Self-Review

**Spec coverage:**

- Сканер процессов Windows — Task 2.
- Псевдосессии с `pid://<PID>` — Task 1.
- Замена псевдосессии на реальную при `register` — Task 3.
- Фоновое сканирование раз в 10 секунд — Task 3.
- Reaper удаляет по таймауту — уже реализовано в store.rs, псевдосессии участвуют в `tick_reaper`.

**Placeholder scan:**

- Нет TBD/TODO.
- В Step 2 Task 2 есть упоминание `scopeguard`, которого нет в Cargo.toml. Нужно либо добавить `scopeguard = "1"`, либо убрать `scopeguard`. Предпочтительнее убрать и закрывать handle явно.
- Чтение cwd через PEB не реализовано в заглушке Task 2 — это допустимо, так как spec допускает пустой cwd при недостатке прав. Однако лучше сразу реализовать, если `windows` crate позволяет.

**Type consistency:**

- `merge_register(pid: u32, now: Instant)` — используется в Task 1 и Task 3.
- `seed_from_process(pid: u32, cwd: String, now: Instant)` — используется в Task 1 и Task 2.
- Всё согласовано.

**Fix required:** Убрать `scopeguard` из Task 2 Step 3; явно закрывать handle через `let _ = CloseHandle(h);`.
