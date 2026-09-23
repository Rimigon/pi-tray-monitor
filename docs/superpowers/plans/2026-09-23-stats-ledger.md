# План: журнал статистики (переживает удаление сессий)

Основание: `docs/superpowers/specs/2026-09-23-stats-ledger-design.md`

## Шаги

1. `src-tauri/src/stats.rs`
   1.1. Вынести все накопители из `scan_dir` в `#[derive(Default, Clone, Serialize, Deserialize)] struct Agg`.
   1.2. Разделить `scan_dir` на `scan_files(files, show_cost, prices, agg: &mut Agg, errors: &mut u64)` и `finalize(agg: Agg) -> Stats`. Тело цикла и хвост перенести без изменения логики.
   1.3. Добавить `pub fn merge(into: &mut Agg, from: Agg)`: счётчики складываются, карты объединяются, `first_ts`/`last_ts` через min/max.
   1.4. Добавить `pub fn session_id(path: &Path) -> String`: UUID из имени файла `<timestamp>_<uuid>.jsonl`, иначе полный путь.
   1.5. `scan_dir(base, show_cost, prices)` оставить с прежней сигнатурой и прежним смыслом (тесты на неё опираются).
   1.6. Добавить `pub fn scan_with_ledger(base, show_cost, prices, ledger_path: Option<&Path>) -> Stats` по шагам 1..5 из спецификации.
   1.7. Проставить `Serialize`/`Deserialize` на вспомогательные типы, которых не хватает (`DayPoint`, `ModelAccum`, `ModelRow`, `ModelSummary`, `ModelPeriodRow`, `ModelHourCell`, `ModelTrendPoint`, `SessionRow`, `CostAcc`, `SpeedAcc`, `Tokens`).

2. `src-tauri/src/stats_ledger.rs` (новый модуль)
   2.1. `pub fn path() -> Option<PathBuf>` — `%APPDATA%/PiTrayMonitor/stats-ledger.json`.
   2.2. `pub fn load() -> BTreeMap<String, Agg>`, `pub fn save(&BTreeMap<String, Agg>)`, `pub fn clear()`.
   2.3. Обёртка `{ version: 1, entries }`; неизвестная версия или битый JSON — пустой журнал, без падения.

3. `src-tauri/src/main.rs`
   3.1. `mod stats_ledger;`
   3.2. Команда `reset_stats_ledger(state, app)`: `stats_ledger::clear()`, сброс кеша статистики в хабе, возврат свежего `Stats`.
   3.3. Зарегистрировать команду в `invoke_handler`.

4. `src-tauri/src/hub.rs`
   4.1. `ensure_stats` вызывает `stats::scan_with_ledger` с путём журнала.
   4.2. Добавить способ сбросить кеш (`HubState::invalidate_stats()`), которым пользуется команда сброса.

5. Фронтенд
   5.1. `src/index.html`: в блоке настроек про статистику кнопка «сбросить накопленную историю» и пояснение, что она чистит учёт удалённых сессий.
   5.2. `src/app.js`: обработчик с подтверждением, вызов `reset_stats_ledger`, затем `window.loadStats(true)`.
   5.3. `src/styles.css`: при необходимости минимальная стилизация кнопки (класс `.btn` уже есть).

6. Тесты (в `stats.rs`, модуль `tests`)
   6.1. `agg_merge_is_additive`
   6.2. `ledger_keeps_deleted_session`
   6.3. `ledger_replaces_resumed_session`
   6.4. `ledger_avoids_double_count`
   6.5. `reset_clears_ledger`
   Тесты работают только с временными каталогами и временным путём журнала. Реальные `~/.pi/agent/sessions` и рабочий журнал не трогать.

## Приёмка

- `cd src-tauri && cargo test` — все существующие тесты `scan_dir*` проходят без правок, плюс новые.
- `cargo fmt --all` и `cargo clippy --all-targets` без новых предупреждений.
- `cargo build --release` собирается.
- Журнал появляется в `%APPDATA%/PiTrayMonitor/stats-ledger.json` после первого пересчёта, итог по токенам совпадает с прежним (8.36B), после сброса итог равен сумме только живых файлов.
- Никаких изменений в подсчёте: `tokens.total`, `sessions`, `messages`, `turns`, дни и модели до и после правки совпадают на одних и тех же файлах.

## Ограничения

- Не переименовывать и не рефакторить код, который не относится к задаче.
- Не менять формат JSON, который отдаёт `/stats` (фронтенд к нему привязан).
- Тесты не должны писать в домашний каталог пользователя.
