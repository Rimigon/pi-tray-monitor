# Pi Tray Monitor

A Windows tray application that aggregates the status of running [pi](https://github.com/earendil-works/pi-coding-agent) sessions.

> [README на русском](#%D1%80%D1%83%D1%81%D1%81%D0%BA%D0%B0%D1%8F-%D0%B2%D0%B5%D1%80%D1%81%D0%B8%D1%8F)

## What it does

- Tray icon shows how many sessions are running and their aggregate state (working / needs-you / error / idle), redrawn on the fly.
- A local hub on `127.0.0.1:48217` receives `register`/`event`/`heartbeat`/`unregister` reports from the `pi-tray-reporter` extension and pushes live updates to the webview over WebSocket.
- A "Statistics" tab scans `~/.pi/agent/sessions/**/*.jsonl` and shows tokens/messages/turns/tools/cost charts.
- Toast notifications + optional sound when a session finishes, errors, or needs you. Configurable "do not disturb" hours.
- Autostart with Windows, autostart tray menu toggle.

## Install the reporter extension

Copy `extension/pi-tray-reporter.ts` to `~/.pi/agent/extensions/`.

The hub port defaults to `48217`. To change it, set `PI_TRAY_PORT` — the extension, hub and webview all read it, so they converge on the same port. (Run `pi` and the app with the same `PI_TRAY_PORT` value.)

## Build the app

```sh
cd src-tauri
cargo build --release   # debug: cargo build
cargo run               # or: cargo run-tray (alias)
```

Release binary: `src-tauri/target/release/pi-tray-monitor.exe`.

## Tests

```sh
# from repo root (needs Node 20+ and Rust toolchain)
npm test            # runs cargo test + extension tests
npm run lint        # cargo clippy -D warnings
npm run fmt:check   # cargo fmt --check
npm run audit       # cargo audit + npm audit (requires cargo-audit installed)
```

Per-component:

```sh
cd src-tauri && cargo test
cd extension && npm install && npm test
```

## VS Code

Run `vscode/vscode-setup.ps1` to bind Shift+Enter to `pi` in the integrated terminal, then open a terminal (Ctrl+`) and run`pi`.

## Opening a session

Click a session row — the app tries to activate an already-open window (terminal or VS Code). If none is found, it opens PowerShell in the session's `cwd`. Right-click a row for more actions (copy cwd, copy session file, open terminal, focus window).

## Security

The hub listens on `127.0.0.1:<port>` and requires a shared secret (Bearer token) on every endpoint. The app generates a 32-byte token per launch and writes it to `~/.pi/agent/tray-token`; the extension and webview read it (or via the `get_hub_token` command) and send it as `Authorization: Bearer <token>` (for WS, `?token=` query). The token file ACL is restricted to the current user and the file is removed on exit (and on panic). WebSocket upgrades additionally check the `Origin` header.

## Troubleshooting

| Symptom | Likely cause / fix |
|---|---|
| "Уже запущен (порт … занят)" | Another instance is running. The second instance wakes the existing window and exits. If none is running but the port is taken, set a different `PI_TRAY_PORT`. |
| Sessions never appear | The reporter extension isn't installed, or `pi` and the app use different `PI_TRAY_PORT`. Check `~/.pi/agent/extensions/pi-tray-reporter.ts` and that both processes share the env var. |
| 401 on every request | Stale `~/.pi/agent/tray-token` from a crashed previous run. Delete it and relaunch the app (it writes a fresh token on bind). |
| 32-bit `node.exe` not detected | 32-bit (WOW64) pi processes are intentionally skipped — their PEB layout differs and reading it with x64 offsets yields garbage. Use 64-bit Node. |
| Statistics empty / wrong | JSONL must use UTC `...Z` timestamps. `epoch_secs` now also handles explicit `±HH:MM` offsets. Run `npm run audit` to check deps. |
| Autostart checkbox wrong after moving the exe | `is_enabled` now compares the registry value to the current exe path; re-enable autostart from the tray menu. |
| No toast notifications | Ensure `set_app_user_model_id`/AUMID registration succeeded; on failure the app falls back to PowerShell-based toasts. Check `notifications` setting and DND hours. |

---

## Русская версия

Трей-приложение Windows, агрегирующее статус запущенных pi-сессий. Подробности выше на английском; кратко по-русски:

- Иконка в трее показывает число сессий и сводный статус (работает / нужен ответ / ошибка / ожидание).
- Локальный хаб `127.0.0.1:48217` принимает отчёты расширения `pi-tray-reporter` и пушит обновления в окно по WebSocket.
- Вкладка «Статистика» сканирует `~/.pi/agent/sessions/**/*.jsonl` и строит графики токенов/сообщений/ходов/инструментов/стоимости.
- Toast + звук при завершении/ошибке/вопросе; настраиваемые «тихие часы» (DND).
- Автозапуск с Windows.

Установка расширения: скопируйте `extension/pi-tray-reporter.ts` в `~/.pi/agent/extensions/`. Порт хаба по умолчанию `48217`; чтобы сменить — задайте `PI_TRAY_PORT` (расширение, хаб и webview читают одну переменную).

Сборка: `cd src-tauri && cargo build --release`. Тесты: `npm test`. Перед коммитом: `npm run fmt:check && npm run lint` (хуки pre-commit/pre-push настроены через `core.hooksPath .githooks`).
