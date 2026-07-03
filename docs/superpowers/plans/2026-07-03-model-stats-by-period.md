# Статистика по моделям (всё / день недели / месяц) — план реализации

> **Для агентов‑исполнителей:** обязательный саб‑скилл — `superpowers:subagent-driven-development` (рекомендуется) или `superpowers:executing-plans`. Шаги отмечаются чекбоксами `- [ ]`.

**Цель:** расширить вкладку «Статистика» Pi Tray Monitor подробной статистикой по каждой модели с переключением агрегирования: всё время / день недели / месяц.

**Архитектура:** бэкенд (`src-tauri/src/stats.rs`) в одном проходе по JSONL накапливает агрегаты по моделям (сводка, дни недели, месяцы, часы, тренд за 21 день). Endpoint `/stats` отдаёт расширенный JSON, кешируемый 5 минут. Фронт (`src/stats.js` + `src/styles.css` + `src/index.html`) рендерит селектор периода, адаптивные таблицы и визуализации поверх уже загруженных данных.

**Стек:** Rust (Tauri v2, serde, axum), JavaScript (vanilla), CSS.

## Глобальные ограничения

- Стоимость (`cost`) не добавляется; метрики только в токенах/сообщениях/ходах/сессиях/скорости.
- День недели и месяц берутся из ISO timestamp сообщения (UTC).
- Фильтр периода чисто презентационный; бэкенд отдаёт все разрезы сразу.
- Кеш `/stats` 5 минут сохраняется.
- Старые поля `Stats::models` остаются для обратной совместимости.
- Rust unit‑тесты добавляются/обновляются в `src-tauri/src/stats.rs` под `#[cfg(test)]`.

---

### Task 1: Расширить структуры данных в Rust

**Файлы:**

- Modify: `src-tauri/src/stats.rs:20-80` (область структур `Tokens`, `DayPoint`, `ModelRow`)
- Modify: `src-tauri/src/stats.rs:80-120` (область структуры `Stats`)

**Интерфейсы:**

- Consumes: нет.
- Produces: структуры `ModelPeriodRow`, `ModelTrendPoint`, `ModelHourCell`, `ModelSummary` и новые поля в `Stats`.

- [ ] **Step 1: Добавить новые структуры**

Вставить после `ModelRow`:

```rust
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

#[derive(Debug, Clone, Serialize, Default)]
pub struct ModelPeriodRow {
    pub period: String,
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
pub struct ModelHourCell {
    pub hour: u8,
    pub tokens: u64,
    pub messages: u64,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct ModelTrendPoint {
    pub day: String,
    pub model_tokens: Vec<(String, u64)>,
}
```

- [ ] **Step 2: Добавить поля в `Stats`**

Внутри `pub struct Stats` добавить:

```rust
    pub model_summaries: Vec<ModelSummary>,
    pub model_by_weekday: HashMap<String, Vec<ModelPeriodRow>>,
    pub model_by_month: HashMap<String, Vec<ModelPeriodRow>>,
    pub model_hour_matrix: HashMap<String, Vec<ModelHourCell>>,
    pub model_trend: Vec<ModelTrendPoint>,
```

- [ ] **Step 3: Скомпилировать и убедиться, что нет ошибок синтаксиса**

Run: `cd C:/Users/nikit/pi-tray-monitor/src-tauri && cargo check`
Expected: `error: could not compile` отсутствует; возможны предупреждения о неиспользуемых полях — допустимо.

- [ ] **Step 4: Commit**

```bash
git add src-tauri/src/stats.rs
git commit -m "feat(stats): add model period/summary/trend structures"
```

---

### Task 2: Вспомогательные функции даты/времени и тесты

**Файлы:**

- Modify: `src-tauri/src/stats.rs` (область вспомогательных функций `day_of`, `hour_of`)
- Modify: `src-tauri/src/stats.rs` (секция `#[cfg(test)]` в конце)

**Интерфейсы:**

- Consumes: ISO timestamp строки.
- Produces: `dow_of(ts: &str) -> u8` (0=Вс...6=Сб), `month_label(ts: &str) -> String` ("Янв"), `ym_of(ts: &str) -> String` ("2026-06").

- [ ] **Step 1: Добавить функции**

Вставить после `hour_of`:

```rust
fn dow_of(ts: &str) -> Option<u8> {
    let s = ts.get(0..10)?;
    let p: Vec<&str> = s.split('-').collect();
    if p.len() != 3 { return None; }
    let y: i32 = p[0].parse().ok()?;
    let m: u32 = p[1].parse().ok()?;
    let d: u32 = p[2].parse().ok()?;
    // алгоритм Зеллера, 0=Воскресенье
    let (y, m) = if m < 3 { (y - 1, m + 12) } else { (y, m) };
    let k = y % 100;
    let j = y / 100;
    let h = (d as i32 + (13 * (m + 1) as i32) / 5 + k + k / 4 + j / 4 + 5 * j) % 7;
    Some(((h + 6) % 7) as u8) // 0=Вс, 1=Пн, ..., 6=Сб
}

fn month_label(ts: &str) -> String {
    const NAMES: [&str; 12] = ["Янв", "Фев", "Мар", "Апр", "Май", "Июн", "Июл", "Авг", "Сен", "Окт", "Ноя", "Дек"];
    let m = ts.get(5..7).and_then(|x| x.parse::<u32>().ok()).unwrap_or(1) as usize;
    NAMES[(m.saturating_sub(1)) % 12].to_string()
}

fn ym_of(ts: &str) -> String {
    ts.get(0..7).unwrap_or("").to_string()
}
```

- [ ] **Step 2: Написать тест**

В секции `#[cfg(test)]` добавить:

```rust
    #[test]
    fn dow_and_month_helpers() {
        let ts = "2026-06-08T08:10:38.649Z"; // понедельник
        assert_eq!(dow_of(ts), Some(1));
        assert_eq!(month_label(ts), "Июн");
        assert_eq!(ym_of(ts), "2026-06");

        let ts2 = "2026-06-07T00:00:00Z"; // воскресенье
        assert_eq!(dow_of(ts2), Some(0));
    }
```

- [ ] **Step 3: Запустить тест**

Run: `cd C:/Users/nikit/pi-tray-monitor/src-tauri && cargo test dow_and_month_helpers -- --nocapture`
Expected: `test stats::tests::dow_and_month_helpers ... ok`

- [ ] **Step 4: Commit**

```bash
git add src-tauri/src/stats.rs
git commit -m "feat(stats): add dow/month helpers and tests"
```

---

### Task 3: Накопление агрегатов по моделям в scan()

**Файлы:**

- Modify: `src-tauri/src/stats.rs` (тело `pub fn scan()`)

**Интерфейсы:**

- Consumes: `dow_of`, `month_label`, `ym_of`, `hour_of`, `day_of`, `SpeedAcc`, `epoch_secs`.
- Produces: заполненные `s.model_summaries`, `s.model_by_weekday`, `s.model_by_month`, `s.model_hour_matrix`, `s.model_trend`.

- [ ] **Step 1: Добавить накопители в начало `scan()`**

После объявления `let mut session_rows: Vec<SessionRow> = Vec::new();` добавить:

```rust
    let mut model_summary_map: HashMap<String, ModelSummary> = HashMap::new();
    let mut model_dow_map: HashMap<String, [ModelPeriodRow; 7]> = HashMap::new();
    let mut model_month_map: HashMap<String, [ModelPeriodRow; 12]> = HashMap::new();
    let mut model_hour_map: HashMap<String, [ModelHourCell; 24]> = HashMap::new();
    let mut model_trend_map: HashMap<String, HashMap<String, u64>> = HashMap::new();
    let mut model_first_ts: HashMap<String, Option<String>> = HashMap::new();
    let mut model_last_ts: HashMap<String, Option<String>> = HashMap::new();
    let mut model_dow_counts: HashMap<String, [u64; 7]> = HashMap::new();
    let mut model_hour_counts: HashMap<String, [u64; 24]> = HashMap::new();
```

- [ ] **Step 2: Заполнить периодные массивы при обработке assistant‑сообщения**

Внутри ветки `if role == "assistant"` и после инкремента `s.turns`/`row.turns` добавить блок (после определения `model`):

```rust
                        let model = msg.get("model").and_then(|x| x.as_str()).unwrap_or("");
                        if !model.is_empty() {
                            row.model = model.to_string();
                            if let Some(t) = epoch_secs(ts) {
                                model_speed
                                    .entry(model.to_string())
                                    .or_default()
                                    .record(t, out);
                            }
                            let m = model_map.entry(model.to_string()).or_default();
                            m.model = model.to_string();
                            m.messages += 1;
                            m.tokens += tot;
                            m.cache_read += cr;
                            m.input += inp;
                            if !model_counted_for_session {
                                m.sessions += 1;
                                model_counted_for_session = true;
                            }

                            // ModelSummary
                            let sm = model_summary_map.entry(model.to_string()).or_insert_with(|| ModelSummary {
                                model: model.to_string(),
                                ..Default::default()
                            });
                            sm.messages += 1;
                            sm.turns += 1;
                            sm.tokens += tot;
                            sm.input += inp;
                            sm.output += out;
                            sm.cache_read += cr;
                            sm.cache_write += cw;
                            bump_max(model_first_ts.entry(model.to_string()).or_default(), ts, false);
                            bump_max(model_last_ts.entry(model.to_string()).or_default(), ts, true);

                            // weekday
                            if let Some(dow) = dow_of(ts) {
                                let arr = model_dow_map.entry(model.to_string()).or_insert_with(|| Default::default());
                                let p = &mut arr[dow as usize];
                                p.period = ["Вс", "Пн", "Вт", "Ср", "Чт", "Пт", "Суб"][dow as usize].to_string();
                                p.messages += 1;
                                p.turns += 1;
                                p.tokens += tot;
                                p.input += inp;
                                p.output += out;
                                p.cache_read += cr;
                                p.cache_write += cw;
                                model_dow_counts.entry(model.to_string()).or_default()[dow as usize] += 1;
                            }
                            // month
                            let mo = ts.get(5..7).and_then(|x| x.parse::<u32>().ok()).unwrap_or(1).saturating_sub(1) as usize;
                            {
                                let arr = model_month_map.entry(model.to_string()).or_insert_with(|| Default::default());
                                let p = &mut arr[mo];
                                p.period = ["Янв", "Фев", "Мар", "Апр", "Май", "Июн", "Июл", "Авг", "Сен", "Окт", "Ноя", "Дек"][mo].to_string();
                                p.messages += 1;
                                p.turns += 1;
                                p.tokens += tot;
                                p.input += inp;
                                p.output += out;
                                p.cache_read += cr;
                                p.cache_write += cw;
                            }
                            // hour
                            if let Some(h) = hour_of(ts) {
                                let arr = model_hour_map.entry(model.to_string()).or_insert_with(|| Default::default());
                                let c = &mut arr[h as usize];
                                c.hour = h as u8;
                                c.messages += 1;
                                c.tokens += tot;
                                model_hour_counts.entry(model.to_string()).or_default()[h as usize] += 1;
                            }
                            // trend by day
                            let d = day_of(ts);
                            if !d.is_empty() {
                                *model_trend_map
                                    .entry(model.to_string())
                                    .or_default()
                                    .entry(d)
                                    .or_insert(0) += tot;
                            }
                        }
```

- [ ] **Step 3: Убедиться, что старые поля модели не сломаны**

Старые `m.messages`, `m.tokens` и т.д. должны остаться; новый блок расширяет их, не заменяет.

- [ ] **Step 4: Скомпилировать**

Run: `cd C:/Users/nikit/pi-tray-monitor/src-tauri && cargo check`
Expected: успешная компиляция (возможны предупреждения о неиспользуемых `model_*`_map).

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src/stats.rs
git commit -m "feat(stats): collect model aggregates during scan"
```

---

### Task 4: Постпроцессинг агрегатов и заполнение `Stats`

**Файлы:**

- Modify: `src-tauri/src/stats.rs` (конец `scan()`, перед `session_rows.sort_by`)

**Интерфейсы:**

- Consumes: `model_summary_map`, `model_dow_map`, `model_month_map`, `model_hour_map`, `model_trend_map`, `model_speed`.
- Produces: финальные поля `Stats`.

- [ ] **Step 1: Заполнить `model_summaries`**

После блока `s.models = { ... }` добавить:

```rust
    s.model_summaries = {
        let mut v: Vec<ModelSummary> = model_summary_map.into_iter().map(|(model, mut sm)| {
            sm.avg_turn_tokens = if sm.turns > 0 { sm.tokens / sm.turns } else { 0 };
            sm.avg_session_tokens = if sm.sessions > 0 { sm.tokens / sm.sessions } else { 0 };
            if let Some(ms) = model_speed.get(&sm.model) {
                sm.ses_tps = ms.ses_tps();
                sm.max_tps = ms.max_tps();
            }
            if sm.tokens > 0 {
                sm.pct_input = ((sm.input as f64 / sm.tokens as f64) * 100.0) as u8;
                sm.pct_output = ((sm.output as f64 / sm.tokens as f64) * 100.0) as u8;
                sm.pct_cache = (((sm.cache_read + sm.cache_write) as f64 / sm.tokens as f64) * 100.0) as u8;
            }
            sm.favorite_day_of_week = model_dow_counts.get(&sm.model)
                .and_then(|counts| counts.iter().enumerate().max_by_key(|(_, c)| **c).map(|(i, _)| ["Вс", "Пн", "Вт", "Ср", "Чт", "Пт", "Суб"][i].to_string()));
            sm.favorite_hour = model_hour_counts.get(&sm.model)
                .and_then(|counts| counts.iter().enumerate().max_by_key(|(_, c)| **c).map(|(i, _)| i as u8));
            sm.first_used = model_first_ts.remove(&sm.model).unwrap_or_default();
            sm.last_used = model_last_ts.remove(&sm.model).unwrap_or_default();
            sm
        }).collect();
        v.sort_by(|a, b| b.tokens.cmp(&a.tokens));
        v
    };
```

- [ ] **Step 2: Заполнить периодные и часовые матрицы**

Добавить далее:

```rust
    s.model_by_weekday = model_dow_map.into_iter()
        .map(|(k, mut v)| {
            v.iter_mut().enumerate().for_each(|(i, p)| {
                if p.period.is_empty() { p.period = ["Вс", "Пн", "Вт", "Ср", "Чт", "Пт", "Суб"][i].to_string(); }
            });
            (k, v.to_vec())
        })
        .collect();
    s.model_by_month = model_month_map.into_iter()
        .map(|(k, mut v)| {
            v.iter_mut().enumerate().for_each(|(i, p)| {
                if p.period.is_empty() { p.period = ["Янв", "Фев", "Мар", "Апр", "Май", "Июн", "Июл", "Авг", "Сен", "Окт", "Ноя", "Дек"][i].to_string(); }
            });
            (k, v.to_vec())
        })
        .collect();
    s.model_hour_matrix = model_hour_map.into_iter()
        .map(|(k, mut v)| {
            v.iter_mut().enumerate().for_each(|(i, c)| {
                if c.hour == 0 && c.tokens == 0 && c.messages == 0 { c.hour = i as u8; }
            });
            (k, v.to_vec())
        })
        .collect();
```

- [ ] **Step 3: Построить `model_trend` за последние 21 день**

Добавить:

```rust
    s.model_trend = {
        let mut all_days: BTreeSet<String> = BTreeSet::new();
        for days in model_trend_map.values() {
            for d in days.keys() { all_days.insert(d.clone()); }
        }
        let mut all_days: Vec<String> = all_days.into_iter().collect();
        all_days.sort();
        let last21: Vec<String> = all_days.into_iter().rev().take(21).collect::<Vec<_>>().into_iter().rev().collect();
        let top_models: Vec<String> = s.model_summaries.iter().take(8).map(|m| m.model.clone()).collect();
        last21.into_iter().map(|day| {
            let mut model_tokens: Vec<(String, u64)> = top_models.iter()
                .map(|m| (m.clone(), model_trend_map.get(m).and_then(|d| d.get(&day).copied()).unwrap_or(0)))
                .collect();
            let other: u64 = model_trend_map.iter()
                .filter(|(m, _)| !top_models.contains(m))
                .map(|(_, d)| d.get(&day).copied().unwrap_or(0))
                .sum();
            model_tokens.push(("другие".to_string(), other));
            ModelTrendPoint { day, model_tokens }
        }).collect()
    };
```

- [ ] **Step 4: Скомпилировать и запустить тесты**

Run: `cd C:/Users/nikit/pi-tray-monitor/src-tauri && cargo test`
Expected: все существующие тесты + новый проходят.

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src/stats.rs
git commit -m "feat(stats): finalize model summaries, periods, hours and trend"
```

---

### Task 5: HTML-структура переключателя периода

**Файлы:**

- Modify: `src/index.html` (блок `view-stats`)

**Интерфейсы:**

- Produces: контейнер `#stats-period-bar` внутри `#view-stats`.

- [ ] **Step 1: Вставить переключатель**

Заменить/дополнить раздел `view-stats`:

```html
      <section id="view-stats" class="view" hidden>
        <div id="stats-loading" class="empty">
          Собираю статистику по сессиям…
        </div>
        <div id="stats-body" hidden>
          <div id="stats-period-bar" class="period-bar" hidden>
            <button class="period-btn active" data-period="all" type="button">Всё время</button>
            <button class="period-btn" data-period="weekday" type="button">По дням недели</button>
            <button class="period-btn" data-period="month" type="button">По месяцам</button>
          </div>
          <div id="stats-content"></div>
        </div>
      </section>
```

- [ ] **Step 2: Проверить, что id `stats-body` сохраняется для `stats.js`**

Старый `stats-body` без внутренних детей заменяется на контейнер с `#stats-period-bar` и `#stats-content`. `renderStats` должен писать в `#stats-content`.

- [ ] **Step 3: Commit**

```bash
git add src/index.html
git commit -m "feat(ui): add model stats period selector markup"
```

---

### Task 6: Стили переключателя, heatmap моделей и тренда

**Файлы:**

- Modify: `src/styles.css`

**Интерфейсы:**

- Produces: классы `.period-bar`, `.period-btn`, `.model-heatmap`, `.trend-chart`, `.mperiod-table`.

- [ ] **Step 1: Добавить стили переключателя**

Вставить в произвольное место CSS:

```css
.period-bar {
  display: flex;
  gap: 0.5rem;
  padding: 0.75rem 1rem;
  border-bottom: 1px solid var(--border);
}
.period-btn {
  background: var(--panel);
  border: 1px solid var(--border);
  color: var(--text);
  padding: 0.35rem 0.75rem;
  border-radius: 999px;
  cursor: pointer;
  font-size: 0.85rem;
}
.period-btn.active,
.period-btn:hover {
  background: var(--accent);
  border-color: var(--accent);
  color: #fff;
}
```

- [ ] **Step 2: Добавить стили модельного heatmap**

```css
.model-heatmap {
  display: grid;
  grid-template-columns: auto repeat(24, 1fr);
  gap: 1px;
  align-items: center;
}
.model-heatmap .hm-label {
  font-size: 0.75rem;
  padding-right: 0.5rem;
  white-space: nowrap;
}
.model-heatmap .hm-cell {
  height: 16px;
  border-radius: 2px;
}
```

- [ ] **Step 3: Добавить стили тренда**

```css
.trend-chart { position: relative; height: 180px; }
.trend-chart svg { width: 100%; height: 100%; }
.trend-line { fill: none; stroke-width: 2; }
.trend-area { opacity: 0.15; }
```

- [ ] **Step 4: Добавить стили таблицы периодов**

```css
.mperiod-table th,
.mperiod-table td { text-align: right; padding: 0.35rem 0.5rem; }
.mperiod-table td:first-child,
.mperiod-table th:first-child { text-align: left; }
.model-group + .model-group { margin-top: 1rem; }
.model-group-h { font-size: 0.9rem; font-weight: 600; margin-bottom: 0.25rem; }
```

- [ ] **Step 5: Commit**

```bash
git add src/styles.css
git commit -m "feat(ui): styles for period selector, model heatmap and trend"
```

---

### Task 7: Функции рендера фронтенда

**Файлы:**

- Modify: `src/stats.js`

**Интерфейсы:**

- Consumes: `s.model_summaries`, `s.model_by_weekday`, `s.model_by_month`, `s.model_hour_matrix`, `s.model_trend`.
- Produces: HTML в `#stats-content`; управление периодом через `data-period`.

- [ ] **Step 1: Рефактор `renderStats` для разделения загрузки и рендера**

Сохранить глобальную переменную последних данных:

```js
let lastStatsData = null;
let currentPeriod = 'all';
```

В `renderStats(s)`:

- сохранить `lastStatsData = s;`
- показать `#stats-period-bar`;
- вызвать `renderPeriod(currentPeriod, s)`.

- [ ] **Step 2: Добавить `renderPeriod(period, s)`**

```js
function renderPeriod(period, s) {
  const container = document.getElementById('stats-content');
  container.innerHTML = '';
  if (!s) return;
  container.appendChild(renderOverviewCards(s));
  container.appendChild(renderModelSection(period, s));
  container.appendChild(renderTrendSection(s));
  container.appendChild(renderModelHourHeatmap(s));
  container.appendChild(renderToolFileSections(s));
  container.appendChild(renderSessionList(s));
}
```

- [ ] **Step 3: Вынести старые секции в отдельные функции**

Переписать существующие карточки/графики/таблицы как возвращающие `HTMLElement` или строку. Например:

```js
function renderOverviewCards(s) { /* стат-карточки + heatmap дней + топ программ/файлов */ }
function renderToolFileSections(s) { /* tools/programs/files */ }
function renderSessionList(s) { /* топ сессий */ }
```

- [ ] **Step 4: Добавить `renderModelSection(period, s)`**

```js
function renderModelSection(period, s) {
  const wrap = document.createElement('section');
  wrap.className = 'card pad';
  const h = document.createElement('h3');
  h.className = 'card-h';
  h.textContent = period === 'weekday' ? 'Модели по дням недели' : period === 'month' ? 'Модели по месяцам' : 'Модели';
  wrap.appendChild(h);

  const summaries = s.model_summaries || [];
  const palette = PALETTE;

  // donut всегда
  const items = summaries.slice(0, 8).map((m, i) => ({ label: m.model, value: m.tokens, color: palette[i % palette.length] }));
  const donutDiv = document.createElement('div');
  donutDiv.className = 'donut-wrap';
  donutDiv.innerHTML = donut(items, 170, 28) + legendHtml(items);
  wrap.appendChild(donutDiv);

  if (period === 'all') {
    wrap.innerHTML += renderModelAllTable(summaries);
  } else if (period === 'weekday') {
    wrap.appendChild(renderModelPeriodTables(s.model_by_weekday, summaries));
  } else if (period === 'month') {
    wrap.appendChild(renderModelPeriodTables(s.model_by_month, summaries));
  }
  return wrap;
}
```

- [ ] **Step 5: Добавить вспомогательные функции рендера**

```js
function legendHtml(items) {
  return `<div class="legend">${items.map((m, i) => `<div class="legend-row"><span class="legend-dot" style="background:${m.color || PALETTE[i % PALETTE.length]}"></span><span class="legend-lbl">${esc(m.label)}</span><b>${fmtNum(m.value)}</b></div>`).join('')}</div>`;
}

function renderModelAllTable(summaries) {
  const rows = summaries.map(m => `<tr>
    <td class="m-name">${esc(m.model)}</td>
    <td class="num">${m.sessions}</td>
    <td class="num">${fmtNum(m.messages)}</td>
    <td class="num">${fmtNum(m.turns)}</td>
    <td class="num">${fmtNum(m.tokens)}</td>
    <td class="num">${fmtNum(m.input)}</td>
    <td class="num">${fmtNum(m.output)}</td>
    <td class="num">${fmtNum(m.cache_read + m.cache_write)}</td>
    <td class="num">${fmtNum(m.avg_turn_tokens)}</td>
    <td class="num">${fmtNum(m.avg_session_tokens)}</td>
    <td class="num">${fmtTps(m.ses_tps)}</td>
    <td class="num">${fmtTps(m.max_tps)}</td>
    <td class="num">${esc(m.favorite_day_of_week || '—')}</td>
    <td class="num">${m.favorite_hour != null ? m.favorite_hour + ':00' : '—'}</td>
    <td class="num">${fmtDate(m.first_used)}</td>
    <td class="num">${fmtDate(m.last_used)}</td>
  </tr>`).join('');
  return `<table class="mtable mperiod-table">
    <thead><tr><th>Модель</th><th>Сессий</th><th>Сообщ.</th><th>Ходов</th><th>Токенов</th><th>In</th><th>Out</th><th>Cache</th><th>ср./ход</th><th>ср./сесс.</th><th>Ses</th><th>Max</th><th>День</th><th>Час</th><th>Первый</th><th>Последний</th></tr></thead>
    <tbody>${rows || '<tr><td colspan="16">—</td></tr>'}</tbody>
  </table>`;
}

function renderModelPeriodTables(map, summaries) {
  const wrap = document.createElement('div');
  for (const m of summaries.slice(0, 16)) {
    const rows = (map[m.model] || []).map(p => `<tr>
      <td>${esc(p.period)}</td>
      <td class="num">${p.sessions}</td>
      <td class="num">${fmtNum(p.messages)}</td>
      <td class="num">${fmtNum(p.turns)}</td>
      <td class="num">${fmtNum(p.tokens)}</td>
      <td class="num">${fmtNum(p.input)}</td>
      <td class="num">${fmtNum(p.output)}</td>
      <td class="num">${fmtNum(p.cache_read + p.cache_write)}</td>
    </tr>`).join('');
    const group = document.createElement('div');
    group.className = 'model-group';
    group.innerHTML = `<div class="model-group-h">${esc(m.model)} — ${fmtNum(m.tokens)} токенов</div>
      <table class="mtable mperiod-table">
        <thead><tr><th>Период</th><th>Сессий</th><th>Сообщ.</th><th>Ходов</th><th>Токенов</th><th>In</th><th>Out</th><th>Cache</th></tr></thead>
        <tbody>${rows || '<tr><td colspan="8">—</td></tr>'}</tbody>
      </table>`;
    wrap.appendChild(group);
  }
  return wrap;
}
```

- [ ] **Step 6: Добавить тренд и модельный heatmap**

```js
function renderTrendSection(s) {
  const wrap = document.createElement('section');
  wrap.className = 'card pad';
  wrap.innerHTML = '<h3 class="card-h">Токены по моделям за 21 день</h3>' + trendChart(s.model_trend || []);
  return wrap;
}

function trendChart(points) {
  if (!points.length) return '<p>—</p>';
  const labels = points.map(p => p.day.slice(5));
  const models = points[0].model_tokens.map(([name]) => name);
  const h = 150, w = 600, pad = { t: 10, r: 10, b: 30, l: 40 };
  const chartW = w - pad.l - pad.r, chartH = h - pad.t - pad.b;
  const max = Math.max(1, ...points.flatMap(p => p.model_tokens.map(([, v]) => v)));
  const x = i => pad.l + (i / (points.length - 1)) * chartW;
  const y = v => pad.t + chartH - (v / max) * chartH;
  const paths = models.map((m, mi) => {
    const d = points.map((p, i) => `${i === 0 ? 'M' : 'L'} ${x(i).toFixed(1)} ${y(p.model_tokens[mi][1]).toFixed(1)}`).join(' ');
    const color = PALETTE[mi % PALETTE.length];
    return `<path class="trend-line" d="${d}" stroke="${color}" />`;
  }).join('');
  const xAxis = points.map((p, i) => `<text x="${x(i)}" y="${h - 8}" text-anchor="middle" font-size="10" fill="currentColor">${i % 3 === 0 ? esc(p.day.slice(5)) : ''}</text>`).join('');
  return `<div class="trend-chart"><svg viewBox="0 0 ${w} ${h}" preserveAspectRatio="none">${paths}${xAxis}</svg></div>`;
}

function renderModelHourHeatmap(s) {
  const wrap = document.createElement('section');
  wrap.className = 'card pad';
  const summaries = (s.model_summaries || []).slice(0, 12);
  if (!summaries.length) {
    wrap.innerHTML = '<h3 class="card-h">Активность моделей по часам</h3><p>—</p>';
    return wrap;
  }
  const max = Math.max(1, ...summaries.map(m => (s.model_hour_matrix[m.model] || []).reduce((a, c) => a + c.tokens, 0)));
  let grid = '';
  for (let h = 0; h < 24; h++) {
    grid += `<div class="hm-label" style="grid-column: ${h + 2}; grid-row: 1;">${h}</div>`;
  }
  summaries.forEach((m, ri) => {
    const cells = (s.model_hour_matrix[m.model] || []);
    grid += `<div class="hm-label" style="grid-column: 1; grid-row: ${ri + 2};">${esc(m.model)}</div>`;
    for (let h = 0; h < 24; h++) {
      const t = cells[h]?.tokens || 0;
      const lvl = t === 0 ? 0 : Math.min(4, Math.ceil((t / max) * 4));
      grid += `<div class="hm-cell hm-l${lvl}" style="grid-column: ${h + 2}; grid-row: ${ri + 2};" title="${esc(m.model)} ${h}:00 — ${fmtNum(t)}"></div>`;
    }
  });
  wrap.innerHTML = `<h3 class="card-h">Активность моделей по часам</h3><div class="model-heatmap" style="grid-template-rows: auto repeat(${summaries.length}, 16px)">${grid}</div>
    <div class="hm-legend"><span>меньше</span><span class="hm-cell hm-l1"></span><span class="hm-cell hm-l2"></span><span class="hm-cell hm-l3"></span><span class="hm-cell hm-l4"></span><span>больше</span></div>`;
  return wrap;
}
```

- [ ] **Step 7: Подключить обработчики переключателя**

В `loadStats` после получения данных:

```js
    document.getElementById('stats-period-bar').hidden = false;
    document.querySelectorAll('.period-btn').forEach(btn => {
      btn.onclick = () => {
        document.querySelectorAll('.period-btn').forEach(b => b.classList.toggle('active', b === btn));
        currentPeriod = btn.dataset.period;
        renderPeriod(currentPeriod, lastStatsData);
      };
    });
```

- [ ] **Step 8: Commit**

```bash
git add src/stats.js src/index.html src/styles.css
git commit -m "feat(ui): render model stats by period with selector"
```

---

### Task 8: Интеграция и ручное тестирование

**Файлы:**

- Modify: `src-tauri/src/hub.rs` — без изменений, но проверить, что `/stats` сериализует новые поля.
- Modify: `src-tauri/Cargo.toml` — без изменений.

- [ ] **Step 1: Собрать бэкенд**

Run: `cd C:/Users/nikit/pi-tray-monitor/src-tauri && cargo build`
Expected: `Compiling pi-tray-monitor` завершается без ошибок.

- [ ] **Step 2: Запустить хуб вручную или через Tauri**

Run: `cd C:/Users/nikit/pi-tray-monitor/src-tauri && cargo run`
Или открыть приложение; дождаться загрузки.

- [ ] **Step 3: Открыть `http://127.0.0.1:48217/stats` в браузере**

Проверить JSON: присутствуют `model_summaries`, `model_by_weekday`, `model_by_month`, `model_hour_matrix`, `model_trend`.

- [ ] **Step 4: Открыть вкладку «Статистика» в приложении**

Проверить:

- переключатель периода виден;
- «Всё время» показывает расширенную таблицу;
- «По дням недели» и «По месяцам» показывают таблицы по моделям;
- heatmap по часам и тренд за 21 день видны.

- [ ] **Step 5: Commit**

```bash
git commit -m "chore: integration checkpoint for model stats by period"
```

---

### Task 9: Обновить AGENTS.md и финальная проверка

**Файлы:**

- Modify: `AGENTS.md` (разделы Tech Stack / Testing Instructions)

- [ ] **Step 1: Добавить заметку о новой функции**

В разделе Testing Instructions добавить:

```markdown
- Проверьте вкладку «Статистика»: переключение «Всё время / По дням недели / По месяцам» отображает агрегаты по моделям.
```

- [ ] **Step 2: Запустить полный набор тестов**

Run: `cd C:/Users/nikit/pi-tray-monitor/src-tauri && cargo test`
Expected: все тесты `ok`.

- [ ] **Step 3: Финальный commit**

```bash
git add AGENTS.md
git commit -m "docs: update AGENTS.md with model stats testing note"
```

---

## Саморевью плана

### Покрытие спецификации

- Новые структуры `ModelSummary`, `ModelPeriodRow`, `ModelHourCell`, `ModelTrendPoint` — Task 1.
- Заполнение в одном проходе `scan()` — Task 3.
- Постпроцессинг (средние, проценты, любимый день/час, тренд за 21 день) — Task 4.
- Селектор периода и HTML — Task 5.
- Стили — Task 6.
- Рендер таблиц, тренда, heatmap — Task 7.
- Интеграция и тесты — Task 8.
- Документация — Task 9.

### Проверка на плейсхолдеры

План содержит конкретные структуры, функции, команды, ожидаемые выводы. Нет `TBD` или `TODO`.

### Согласованность типов

- `ModelSummary.favorite_hour: Option<u8>` — фронт проверяет `m.favorite_hour != null`.
- `model_by_weekday: HashMap<String, Vec<ModelPeriodRow>>` — фронт использует `map[m.model]`.
- `model_trend: Vec<ModelTrendPoint>` — фронт читает `p.day` и `p.model_tokens`.

## Передача в исполнение

**План сохранён в `docs/superpowers/plans/2026-07-03-model-stats-by-period.md`.** Два варианта исполнения:

1. **Subagent-Driven (рекомендуется)** — на каждую задачу запускается отдельный агент, между задачами ревью.
2. **Inline Execution** — исполнять прямо в этой сессии пачками с чекпоинтами.

Какой подход выбираешь?
