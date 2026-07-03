# Дизайн функции «Статистика по моделям: всё / день недели / месяц»

> Согласовано с пользователем 2026-07-03.

## Цель

Во вкладке «Статистика» Pi Tray Monitor показывать расширенную статистику использования каждой модели с переключателем агрегирования: **всё время / по дням недели / по месяцам**. Добавить как можно больше метрик и визуализаций без изменения архитектуры приложения.

## Архитектура

Бэкенд расширяет существующую структуру `Stats` в `src-tauri/src/stats.rs`, добавляя детальные агрегаты по моделям. Сканер JSONL уже обходит все файлы; новые накопители считаются в том же проходе.

Фронтенд получает расширенный JSON по endpoint `/stats`, кешируется 5 минут в `HubState`, и отображает новые блоки внутри существующей вкладки «Статистика».

## Бэкенд (`src-tauri/src/stats.rs`)

### Новые структуры данных

```rust
#[derive(Debug, Clone, Serialize, Default)]
pub struct ModelPeriodRow {
    pub period: String,      // "Пн" / "Янв" / "янв. 2026"
    pub sessions: u64,
    pub messages: u64,
    pub turns: u64,
    pub tokens: u64,
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct ModelTrendPoint {
    pub day: String,
    pub model_tokens: Vec<(String, u64)>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct ModelHourCell {
    pub hour: u8,
    pub tokens: u64,
    pub messages: u64,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct ModelSummary {
    pub model: String,
    pub sessions: u64,
    pub messages: u64,
    pub turns: u64,
    pub tokens: u64,
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    pub avg_turn_tokens: u64,
    pub avg_session_tokens: u64,
    pub ses_tps: f64,
    pub max_tps: f64,
    pub favorite_day_of_week: Option<String>,
    pub favorite_hour: Option<u8>,
    pub first_used: Option<String>,
    pub last_used: Option<String>,
    pub pct_input: u8,
    pub pct_output: u8,
    pub pct_cache: u8,
}
```

### Новые поля в `Stats`

- `model_summaries: Vec<ModelSummary>` — расширенная сводка по моделям за всё время.
- `model_by_weekday: HashMap<String, Vec<ModelPeriodRow>>` — для каждой модели 7 строк (Пн–Вс).
- `model_by_month: HashMap<String, Vec<ModelPeriodRow>>` — для каждой модели 12 строк (Янв–Дек) либо `YYYY-MM`.
- `model_trend: Vec<ModelTrendPoint>` — токены по моделям за последние 21 день.
- `model_hour_matrix: HashMap<String, Vec<ModelHourCell>>` — 24 ячейки для каждой модели.

### Алгоритм сбора

В процессе сканирования каждого сообщения (`type = "message"`, `role = "assistant"`):

1. Определить модель (`msg.model`), день, час, день недели, месяц.
2. Увеличить соответствующие счётчики в:
   - общей сводке `ModelSummary`;
   - `model_by_weekday[model][dow]`;
   - `model_by_month[model][month]`;
   - `model_hour_matrix[model][hour]`;
   - `model_trend` по дням.
3. Считать `SpeedAcc` отдельно для каждой модели для `ses_tps` и `max_tps`.
4. После прохода:
   - вычислить средние (`avg_turn_tokens`, `avg_session_tokens`);
   - вычислить проценты input/output/cache;
   - определить любимый день недели и час по максимуму сообщений;
   - отсортировать модели по убыванию токенов.

### API

Endpoint `/stats` продолжает возвращать `{ "stats": Stats, "cached": bool }`. Поля обратно совместимы: старая таблица `models` остаётся, новые поля добавляются рядом.

## Фронтенд (`src/stats.js`, `src/styles.css`, `src/index.html`)

### Новые UI-блоки в разделе «Статистика»

1. **Селектор периода** (перед блоком «Модели»):
   - Кнопки: «Всё время», «По дням недели», «По месяцам».
   - Состояние хранится в `data-period` у `stats-body`; переключение перерисовывает таблицы/графики без повторного запроса.

2. **Таблица «Модели» (адаптивная)**:
   - **Всё время**: столбцы — Модель, Сессий, Сообщений, Ходов, Токенов, Input, Output, Cache, ср./ход, ср./сесс., Ses, Max, Любимый день, Любимый час, Первый запуск, Последний.
   - **По дням недели**: для каждой модели раскрываемая группа из 7 строк (Пн–Вс) с messages/turns/tokens/sessions.
   - **По месяцам**: аналогично 12 строк (Янв–Дек).

3. **Визуализации**:
   - Donut «Токены по моделям» — остаётся, использует `model_summaries`.
   - Горизонтальные бары «Топ моделей по сообщениям», «Топ моделей по ходам», «Топ моделей по токенам».
   - Многострочный тренд «Токены по моделям за 21 день» (линии по 8 топовым моделям, остальные — `другие`).
   - Heatmap «Активность моделей по часам» (модели по вертикали, часы по горизонтали, цвет = токены).
   - Мини-бары для выбранной/первой модели по дням недели и месяцам.

### Взаимодействие

- При переключении вкладки «Статистика» вызывается `window.loadStats()` как сейчас.
- Переключатель периода не вызывает повторный запрос, использует уже загруженные `data.stats`.
- Для мобильной/узкой ширины таблица горизонтально скроллится; визуализации строятся только если данные ненулевые.

## Данные

Источник: `~/.pi/agent/sessions/**/*.jsonl`.

Метрики по модели:

- `sessions` — количество сессий, где модель использовалась хотя бы раз.
- `messages` — сообщения ассистента.
- `turns` — ходы агента.
- `tokens` — сумма `totalTokens`.
- `input`, `output`, `cache_read`, `cache_write` — из usage.
- `ses_tps` / `max_tps` — скорость по output-токенам.
- `avg_turn_tokens` = `tokens / max(1, turns)`.
- `avg_session_tokens` = `tokens / max(1, sessions)`.
- `favorite_day_of_week` / `favorite_hour` — по messages.
- `first_used` / `last_used` — min/max timestamp для сообщений модели.
- `pct_input`, `pct_output`, `pct_cache` — доли от общих токенов модели.

## Ограничения и допущения

- Стоимость (`cost`) не добавляется: у пользователя подписки, агрегаты в токенах достаточны.
- День недели и месяц берутся по локальному времени пользователя из ISO timestamp сообщения (UTC). Для большинства сценариев разница в часовом поясе не критична; при необходимости можно перейти к локальному преобразованию позже.
- Фильтр периода чисто презентационный: бэкенд отдаёт все разрезы сразу.
- Кеш `/stats` 5 минут сохраняется; расширенные вычисления не увеличивают частоту запросов.
- Если у модели нет активности в конкретном периоде, строки показывают 0.

## Тестирование

- Ручное: переключение периодов отображает корректные данные; donut и таблицы совпадают.
- Rust unit-тесты: подсчёт дня недели и месяца для фиксированных timestamp; корректность агрегации `ModelPeriodRow`.
- Фронт: рендеринг пустых агрегатов не ломает вкладку.

## Связанные файлы

- `src-tauri/src/stats.rs` — основные изменения.
- `src-tauri/src/hub.rs` — без изменений, кеширование уже есть.
- `src/stats.js` — новые функции рендера.
- `src/styles.css` — стили селектора, heatmap, трендов.
- `src/index.html` — структура селектора периода.
