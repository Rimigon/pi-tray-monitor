# Дизайн: стоимость сессий и статистика по ценам

## Контекст

`pi-tray-monitor` — трей-приложение Windows, которое показывает список активных `pi`-сессий и статистику по архивным session-файлам. Расширение `pi-tray-reporter` уже присылает live-cost в каждом `Event`, а `pi-coding-agent` уже записывает `usage.cost` в JSONL-сессии. Но сейчас приложение намеренно не агрегирует и не показывает деньги.

## Цель

Дать пользователю возможность видеть стоимость сессий и статистику по ценам. Видимость управляется настройкой и по умолчанию выключена.

## Решения, принятые вместе с пользователем

- Источник стоимости: присланный `cost` + расчётная стоимость по токенам.
- Прайс-лист: настраиваемый JSON в настройках с разумными дефолтами для популярных моделей.
- Валюта: настраиваемый символ (`$` по умолчанию).
- Переключатель видимости: только в настройках приложения, не в трее.
- Расширение `reporter.ts` не трогаем: `cost` уже есть в session-файлах.
- Архитектура: бэкенд считает стоимость и возвращает cost-поля только при `show_cost=true`; фронтенд рендерит их по условию.

## Настройки

Добавляются поля в `Settings` (`src-tauri/src/settings.rs`):

```rust
pub struct Settings {
    pub notifications: bool,
    pub sound: bool,
    pub show_cost: bool,            // default false
    pub currency_symbol: String,    // default "$"
    pub model_prices: HashMap<String, ModelPrice>, // default prices
}

pub struct ModelPrice {
    pub input: f64,
    pub output: f64,
    pub cache_read: f64,
    pub cache_write: f64,
}
```

Сохраняются в `<config_dir>/PiTrayMonitor/settings.json`.

### UI настроек (`src/index.html`, `src/app.js`)

- Чекбокс: «Показывать стоимость сессий и статистику по ценам».
- Поле ввода: «Символ валюты».
- Текстовая область JSON: «Прайс-лист моделей (цена за 1 млн токенов)».

## Список сессий

- Колонка «Цена» в таблице уже есть. По умолчанию скрыта.
- При `show_cost=true` показывает live-cost из `SessionView.cost` как `<symbol><cost>.toFixed(3)`.

## Статистика

### Модели данных (`src-tauri/src/stats.rs`)

Добавить поле `cost` в:

- `Tokens` — не добавляем, остаётся токеновой метрикой.
- `DayPoint` — `cost: f64`.
- `ModelRow` — `cost: f64`.
- `ModelSummary` — `cost: f64`, `calculated_cost: f64` (расчётная, если присланный cost = 0).
- `ModelPeriodRow` — `cost: f64`.
- `ModelHourCell` — `cost: f64`.
- `SessionRow` — `cost: f64`, `calculated_cost: f64`.
- `Stats` — `total_cost: f64`, `today_cost: f64`.

### Расчёт

При парсинге assistant-сообщения:

1. Берём `cost` из `usage.cost.total`.
2. Если `cost` равен `0` или отсутствует, вычисляем:

   ```
   calculated = input  * price.input  / 1_000_000
              + output * price.output / 1_000_000
              + cache_read  * price.cache_read  / 1_000_000
              + cache_write * price.cache_write / 1_000_000
   ```

3. Записываем присланный cost; расчётную сохраняем отдельно, если использовалась.

Прайс для модели ищется по полному имени (`provider/id`), затем по `id`.

### UI статистики (`src/stats.js`)

При `show_cost=true` добавляется:

- В Overview: карточки «Всего <symbol><total_cost>» и «Сегодня <symbol><today_cost>».
- В таблице моделей: колонка **Cost** после токенов.
- В периодных таблицах моделей: колонка **Cost**.
- В таблице топа сессий: колонка **Cost**.
- (Опционально) линейный график стоимости по дням за 21 день.

Формат: символ + число с 3 знаками после запятой.

## Backend integration

### Команды Tauri

- `get_settings` возвращает все новые поля.
- `set_settings` принимает новые поля; сохраняет, эмитит `settings-changed`.

### Сканер статистики

- `stats::scan` принимает копию `model_prices` и `currency_symbol`.
- Всегда парсит `usage.cost.total` (недорого).
- Возвращает cost-поля только если `show_cost=true`, чтобы избежать лишнего объёма и CPU при выключенной фиче.

### Hub

- `get_stats` передаёт актуальные настройки в `scan` перед вызовом `spawn_blocking`.
- `get_state` не меняется; `cost` уже есть в `SessionView`.

## Дефолтный прайс-лист

В `settings.rs` задаётся `Default` с ценами для популярных моделей (OpenAI GPT-4o/o3-mini, Anthropic Claude Sonnet/Opus, Google Gemini Flash/Pro и др.). Цены в USD за 1M токенов.

## Валидация и обработка ошибок

- Некорректный JSON прайс-листа при сохранении: показывать предупреждение в UI и не сохранять, пока не исправят.
- Отсутствующая цена для модели: расчётная стоимость = 0; показываем только присланный cost.
- При `show_cost=false` UI не ломается: backend просто не возвращает cost-поля.

## Тестирование

- Unit-тесты Rust:
  - парсинг `usage.cost.total`;
  - fallback-расчёт по прайсу;
  - поиск прайса по полному имени и по `id`.
- Ручная проверка:
  - с `show_cost=false` колонка «Цена» и cost-секции отсутствуют;
  - с `show_cost=true` они появляются и суммы выглядят разумно.

## Не делаем

- Не добавляем переключатель в меню трея.
- Не меняем формат `Report` или расширение `pi-tray-reporter.ts`.
- Не реализуем автообновление цен из интернета.
- Не добавляем мульти-валютный конвертер (только символ).
