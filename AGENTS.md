# AGENTS.md

> Автоматически поддерживаемая сводка контекста для AI-агентов.
> Последнее обновление: 2026-09-23 16:00:37 UTC

## Project Overview

<!-- agents-md:auto:project-overview -->
**pi-tray-monitor** — Windows tray app aggregating pi session status (root scripts only; the real code lives in src-tauri/ and extension/).

Версия: `0.2.0`
<!-- /agents-md:auto:project-overview -->

## Tech Stack

<!-- agents-md:auto:tech-stack -->
- Пакетный менеджер: npm
<!-- /agents-md:auto:tech-stack -->

## Setup Commands

<!-- agents-md:auto:setup-commands -->
- Установить зависимости: `npm install`
- Сборка: `npm run build`
- Тесты: `npm run test`
<!-- /agents-md:auto:setup-commands -->

## Development Workflow

<!-- agents-md:auto:development-workflow -->
- Опишите рабочий процесс вручную.
<!-- /agents-md:auto:development-workflow -->

## Testing Instructions

<!-- agents-md:auto:testing-instructions -->
- Все тесты: `npm run test`
- Доступны дополнительные скрипты тестирования в package.json.
- Перед коммитом убедитесь, что тесты проходят.
<!-- /agents-md:auto:testing-instructions -->

## Code Style

<!-- agents-md:auto:code-style -->
- Добавьте правила стиля кода вручную.
<!-- /agents-md:auto:code-style -->

## Build and Deployment

<!-- agents-md:auto:build-and-deployment -->
- Сборка: `npm run build`
- CI/CD конфигурации: `.github/workflows/ci.yml`
<!-- /agents-md:auto:build-and-deployment -->

## Project Structure

<!-- agents-md:auto:project-structure -->
- `docs/`
- `extension/`
- `src/`
- `src-tauri/`
- `tools/`
- `vscode/`
<!-- /agents-md:auto:project-structure -->

## Project Overview

<!-- agents-md:auto:project-overview -->
**pi-tray-monitor** — Трей-приложение Windows, агрегирующее статус запущенных pi-сессий.

## Установка расширения
<!-- /agents-md:auto:project-overview -->

## Tech Stack

<!-- agents-md:auto:tech-stack -->
Универсальный проект.
<!-- /agents-md:auto:tech-stack -->

## Setup Commands

<!-- agents-md:auto:setup-commands -->
- Добавьте команды установки и сборки вручную.
<!-- /agents-md:auto:setup-commands -->

## Development Workflow

<!-- agents-md:auto:development-workflow -->
- Опишите рабочий процесс вручную.
<!-- /agents-md:auto:development-workflow -->

## Testing Instructions

<!-- agents-md:auto:testing-instructions -->
- Команды тестирования не обнаружены — добавьте вручную.
- Перед коммитом убедитесь, что тесты проходят.
<!-- /agents-md:auto:testing-instructions -->

## Code Style

<!-- agents-md:auto:code-style -->
- Добавьте правила стиля кода вручную.
<!-- /agents-md:auto:code-style -->

## Build and Deployment

<!-- agents-md:auto:build-and-deployment -->
- Параметры сборки и деплоя не обнаружены — добавьте вручную.
<!-- /agents-md:auto:build-and-deployment -->

## Project Structure

<!-- agents-md:auto:project-structure -->
- `docs/`
- `extension/`
- `src/`
- `src-tauri/`
- `tools/`
- `vscode/`
<!-- /agents-md:auto:project-structure -->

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
