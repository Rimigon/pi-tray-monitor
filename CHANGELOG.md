# Changelog

Все заметные изменения pi-tray-monitor. Формат inspired by Keep a Changelog.

## [Unreleased] — 2026-07-25

### Added
- Бюджет стоимости: `budget_daily`/`budget_monthly` в настройках + фоновый checker (раз в минуту через `ensure_stats`) → toast при превышении; уважает DND.
- Schema-версия настроек (`version`) + миграции (`settings::migrate`); старые файлы без `version` апгрейдятся, DND-часы клампятся.
- Запоминание позиции/размера окна через `tauri-plugin-window-state`.
- Клавиатурные шорткаты: `/` — фокус поиска, `R` — обновить статистику, `1/2/3` — вкладки, `Esc` — сброс фильтра.
- Кнопка «переподключиться» (свежий /state + рестарт WS) в тулбаре сессий.
- Live token-rate (ток/с последнего сообщения) в ячейке «Сейчас» (приближённая оценка по интервалу WS-обновлений).
- UI-контролы бюджета в настройках.
- `cargo deny` в CI (лицензии/дубликаты/advisories) + `deny.toml`.
- Тесты: миграция схемы (`migrate_upgrades_old_schema_and_clamps_dnd`, `load_old_file_without_version_migrates`).

### Changed
- `HubState::ensure_stats(force)` — единая логика кеша/подписи для `/stats` и budget-checker (без дублирования, порядок мьютексов сохранён).
- Расширение: типизированный handler `ExtensionEvent`/`ExtensionContext` вместо `any`.
- DevTools подтверждены debug-only (фича `devtools` не включена → release без них).

## [0.2.0] — 2026-07-24

### Added

- DND («не беспокоить») по часам: настройка `dnd_enabled`/`dnd_start`/`dnd_end` глушит toast/звук в заданном интервале.
- `/healthz` эндпоинт хаба (без токена, только `ok`) — для самопроверки и E2E.
- Graceful shutdown хаба: при `RunEvent::Exit` останавливается listener и закрываются WS-соединения.
- Экспорт статистики в CSV/JSON с вкладки «Статистика».
- Фильтры-чипсы статусов на вкладке «Сессии» (кликабельные сводные чипсы).
- Контекстное меню строки сессии: копировать cwd/session_file, открыть терминал, фокус на окно.
- Тёмная/светлая тема + следование `prefers-color-scheme`.
- Empty/loading/error-состояния на вкладках «Сессии» и «Статистика».
- Корневой `package.json` со скриптами-обёртками (`test`, `lint`, `audit`, `ci`).
- `.cargo/config.toml` с алиасами (`cargo ci`, `cargo run-tray`).
- Pre-commit/pre-push git-хуки (fmt-check + clippy / tests).
- CI: `cargo audit`, `npm audit`, конфиг `cargo-llvm-cov`.
- Тесты: E2E через реальный хаб, heartbeat-overlap (рефактор export tick), fuzz `epoch_secs`/`scan_dir`, snapshot-тесты иконки.
- Стриминг JSONL в `scan_dir` (`BufReader`) — снижает пиковое потребление памяти на длинных сессиях.
- Индекс PID→сессии в `SessionStore` — O(1) вместо O(n·m) для `touch_pid`/`seed_from_process`.

### Security

- CSP: добавлены `object-src 'none'; base-uri 'self'`.
- Проверка `Origin` на WS-стриме хаба (defense-in-depth против чужих страниц).
- Cleanup файла токена на `RunEvent::Exit` + panic-hook (не «зависает» при краше/выходе).
- `restrict_token_acl` очищает `%USERNAME%` от домена.

### Fixed (из аудита)

- Рабочий unregister на SIGINT (синхронный `node:http` вместо не-awaited fetch).
- Второй Ctrl+C — немедленный `process.exit(130)`.
- Логирование паник `spawn_blocking` (раньше `unwrap_or_default` тихо обнулял статистику).
- Пропуск 32-битных (WOW64) pi-процессов вместо чтения PEB по x64-оффсетам с мусором.
- Иконка трея рендерится только при изменении снимка (не каждую секунду).
- Лок `SessionStore` отпускается до сериализации снимка в `report`/reaper.
- Защита `collect_files` от symlink-циклов (лимит глубины + `symlink_metadata`).
- Парсинг смещения часового пояса (`±HH:MM`) в `epoch_secs`.
- Fallback иконки на последний успешный PNG при ошибке encode.
- `autostart::is_enabled` сверяет путь реестра с текущим exe.
- Валидация файла настроек: битый JSON логируется вместо молчаливого default.
- `freePort` в тестах через `listen(0)` вместо `(pid+Date.now())%16000`.
- Экранирование `data-pid` в webview (defense-in-depth).
- Убраны мёртвые поля `buildRegister`, поправлена логика `calm` в `computeAggregate`, логирование ошибок WS-парса.

### Changed

- `eprintln!` заменён на `tracing` (структурированный лог, уровень через `RUST_LOG`).
- README переведён/расширен (EN + troubleshooting).

## [0.1.0] — 2026-07-08

- Первый релиз: трей-агрегатор pi-сессий, локальный хаб с Bearer-токеном, статистика по JSONL, сканер процессов, toast/звук, автозапуск.
