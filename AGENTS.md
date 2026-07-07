# AGENTS.md

> Автоматически поддерживаемая сводка контекста для AI-агентов.
> Последнее обновление: 2026-07-08 00:00:00 UTC

## Project Overview

<!-- agents-md:auto:project-overview -->
**pi-tray-monitor** — Трей-приложение Windows, агрегирующее статус запущенных pi-сессий.

## Установка расширения
<!-- /agents-md:auto:project-overview -->

## Tech Stack

<!-- agents-md:auto:tech-stack -->
- Rust (Tauri v2)
- JavaScript (webview frontend)
- Windows Win32 API
<!-- /agents-md:auto:tech-stack -->

## Setup Commands

<!-- agents-md:auto:setup-commands -->
- `cd src-tauri && cargo build --release` — собрать release-версию tray-приложения.
- `cd src-tauri && cargo test` — запустить юнит-тесты Rust.
<!-- /agents-md:auto:setup-commands -->

## Development Workflow

<!-- agents-md:auto:development-workflow -->
- Используйте `cargo test` перед коммитом.
- Новые фичи оформляйте через design spec в `docs/superpowers/specs/` и implementation plan в `docs/superpowers/plans/`.
<!-- /agents-md:auto:development-workflow -->

## Testing Instructions

<!-- agents-md:auto:testing-instructions -->
- `cd src-tauri && cargo test` — запустить юнит-тесты Rust.
- Перед коммитом убедитесь, что тесты проходят.
- Проверьте вкладку «Статистика»: переключение «Всё время / По дням недели / По месяцам» отображает агрегаты по моделям.
<!-- /agents-md:auto:testing-instructions -->

## Code Style

<!-- agents-md:auto:code-style -->
- Добавьте правила стиля кода вручную.
<!-- /agents-md:auto:code-style -->

## Build and Deployment

<!-- agents-md:auto:build-and-deployment -->
- Release-билд: `cd src-tauri && cargo build --release`, результат в `src-tauri/target/release/pi-tray-monitor.exe`.
- Параметры сборки и деплоя не обнаружены — добавьте вручную.
<!-- /agents-md:auto:build-and-deployment -->

## Project Structure

<!-- agents-md:auto:project-structure -->
- `docs/` — документация и спецификации.
- `extension/` — VS Code-расширение `pi-tray-reporter`.
- `src/` — веб-интерфейс (HTML/JS/CSS).
- `src-tauri/` — Rust/Tauri backend.
- `tools/` — вспомогательные скрипты.
- `vscode/` — настройки VS Code.
<!-- /agents-md:auto:project-structure -->

## Notes

- Приложение агрегирует статус pi-сессий через локальный хаб на `127.0.0.1:48217`.
- Расширение `extension/pi-tray-reporter.ts` отправляет `register`/`event`/`heartbeat`/`unregister`.
- При старте tray-приложение сканирует запущенные `node.exe` с `pi-coding-agent` в командной строке и добавляет их как псевдосессии `pid://<PID>` на 60 секунд.
