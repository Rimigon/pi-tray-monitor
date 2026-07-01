# Pi Tray Monitor

Трей-приложение Windows, агрегирующее статус запущенных pi-сессий.

## Установка расширения

Скопируйте `extension/pi-tray-reporter.ts` в `~/.pi/agent/extensions/`.
Порт хаба: `~/.pi/agent/settings.json` -> `{ "piTray": { "port": 48217 } }` или env `PI_TRAY_PORT`.

## Сборка приложения

`cd src-tauri && cargo build && cargo run`

## VS Code

Запустите `vscode/vscode-setup.ps1` — добавит Shift+Enter для pi в интегрированном терминале.
Затем откройте терминал в VS Code (Ctrl+\`) и запускайте `pi`.

## Открытие сессии

Кликните по строке сессии в окне монитора — приложение попытается активировать уже открытое окно (терминал или VS Code). Если окно не найдено, откроется PowerShell в папке сессии.
