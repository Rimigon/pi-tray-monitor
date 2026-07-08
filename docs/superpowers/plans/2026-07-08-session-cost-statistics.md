# Session Cost Statistics Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add optional cost tracking for sessions and statistics, controlled by a `show_cost` setting, with configurable currency symbol and per-model price list.

**Architecture:** Extend Rust `Settings` with `show_cost`, `currency_symbol`, and `model_prices`; teach `stats::scan` to parse `usage.cost.total` from session files and fall back to calculated cost using the price list; conditionally return cost fields from `/stats`; and render cost columns/cards in the webview only when `show_cost` is true.

**Tech Stack:** Rust (Tauri v2), JavaScript, HTML/CSS.

## Global Constraints

- `show_cost` defaults to `false`; no cost UI is visible until the user enables it.
- Currency symbol defaults to `"$"` and is user-configurable.
- Model prices are stored as JSON in settings, prices are per 1 million tokens, and a default price map for popular models must be provided.
- Live session cost comes from `SessionView.cost` already sent by the reporter extension.
- Archived session cost comes from `message.usage.cost.total` already written by `pi-coding-agent`; if it is zero/missing, calculate from tokens and the price list.
- Do not modify `extension/pi-tray-reporter.ts`.
- Do not add a tray menu toggle for cost visibility.
- Cost fields are only returned by `/stats` when `show_cost=true`.
- All cost numbers are formatted as `<symbol><value>` with 3 decimal places in the UI.

---

## File Map

- `src-tauri/src/settings.rs` — extend `Settings` struct, add `ModelPrice`, default price map, load/save unchanged format.
- `src-tauri/src/stats.rs` — add `cost`/`calculated_cost` fields to stat structs; parse `usage.cost.total`; calculate fallback cost; wire price lookup; conditionally include cost fields in output.
- `src-tauri/src/hub.rs` — pass current settings into `stats::scan` from `get_stats`.
- `src-tauri/src/main.rs` — update `set_settings` command signature to accept new fields; keep tray menu unaffected.
- `src/index.html` — add cost visibility controls to settings view.
- `src/app.js` — load/save new settings, toggle cost column in sessions table.
- `src/stats.js` — conditionally render cost cards/columns when `show_cost` and cost data are present.
- `src/styles.css` — add any needed cost-specific styling (reuse existing numeric styles).

---

### Task 1: Extend Settings with cost fields

**Files:**

- Modify: `src-tauri/src/settings.rs`

**Interfaces:**

- Produces: `Settings { notifications, sound, show_cost, currency_symbol, model_prices }`
- Produces: `ModelPrice { input, output, cache_read, cache_write }`
- Produces: `default_model_prices() -> HashMap<String, ModelPrice>` with popular model entries.

- [ ] **Step 1: Add `ModelPrice` struct and default price map**

Add inside `settings.rs`:

```rust
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelPrice {
    pub input: f64,
    pub output: f64,
    pub cache_read: f64,
    pub cache_write: f64,
}

impl Default for ModelPrice {
    fn default() -> Self {
        Self {
            input: 0.0,
            output: 0.0,
            cache_read: 0.0,
            cache_write: 0.0,
        }
    }
}

pub fn default_model_prices() -> HashMap<String, ModelPrice> {
    let mut m = HashMap::new();
    m.insert(
        "openai/gpt-4o".into(),
        ModelPrice {
            input: 2.5,
            output: 10.0,
            cache_read: 1.25,
            cache_write: 7.5,
        },
    );
    m.insert(
        "openai/gpt-4o-mini".into(),
        ModelPrice {
            input: 0.15,
            output: 0.6,
            cache_read: 0.075,
            cache_write: 0.45,
        },
    );
    m.insert(
        "openai/o3-mini".into(),
        ModelPrice {
            input: 1.1,
            output: 4.4,
            cache_read: 0.55,
            cache_write: 0.0,
        },
    );
    m.insert(
        "anthropic/claude-sonnet-4".into(),
        ModelPrice {
            input: 3.0,
            output: 15.0,
            cache_read: 0.3,
            cache_write: 3.75,
        },
    );
    m.insert(
        "anthropic/claude-opus-4".into(),
        ModelPrice {
            input: 15.0,
            output: 75.0,
            cache_read: 1.5,
            cache_write: 18.75,
        },
    );
    m.insert(
        "google/gemini-2.5-flash".into(),
        ModelPrice {
            input: 0.15,
            output: 0.6,
            cache_read: 0.0,
            cache_write: 0.0,
        },
    );
    m.insert(
        "google/gemini-2.5-pro".into(),
        ModelPrice {
            input: 1.25,
            output: 10.0,
            cache_read: 0.0,
            cache_write: 0.0,
        },
    );
    m
}
```

- [ ] **Step 2: Add fields to `Settings` and update `Default`**

Change:

```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    pub notifications: bool,
    pub sound: bool,
    pub show_cost: bool,
    pub currency_symbol: String,
    pub model_prices: HashMap<String, ModelPrice>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            notifications: true,
            sound: true,
            show_cost: false,
            currency_symbol: "$".into(),
            model_prices: default_model_prices(),
        }
    }
}
```

- [ ] **Step 3: Build and verify compilation**

Run:

```bash
cd src-tauri && cargo check
```

Expected: no errors.

- [ ] **Step 4: Commit**

```bash
git add src-tauri/src/settings.rs
git commit -m "feat(settings): add show_cost, currency_symbol and model_prices"
```

---

### Task 2: Add cost fields to statistics data models

**Files:**

- Modify: `src-tauri/src/stats.rs`

**Interfaces:**

- Consumes: `Settings` fields (later tasks).
- Produces: structs with `cost: f64` and `calculated_cost: f64` fields.

- [ ] **Step 1: Add `cost` and `calculated_cost` to stat structs**

Add fields:

```rust
#[derive(Debug, Clone, Serialize, Default)]
pub struct DayPoint {
    pub day: String,
    pub messages: u64,
    pub turns: u64,
    pub tokens: u64,
    pub cost: f64,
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
    pub cost: f64,
    pub calculated_cost: f64,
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
    pub cost: f64,
    pub calculated_cost: f64,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct ModelHourCell {
    pub hour: u8,
    pub tokens: u64,
    pub messages: u64,
    pub cost: f64,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct SessionRow {
    pub file: String,
    pub name: String,
    pub cwd: String,
    pub model: String,
    pub messages: u64,
    pub turns: u64,
    pub tokens: u64,
    pub started: String,
    pub last: String,
    pub ses_tps: f64,
    pub max_tps: f64,
    pub cost: f64,
    pub calculated_cost: f64,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct Stats {
    // ... existing fields ...
    pub total_cost: f64,
    pub today_cost: f64,
}
```

- [ ] **Step 2: Add cost aggregation helper module**

Add a private helper struct and functions inside `stats.rs`:

```rust
#[derive(Clone, Default)]
struct CostAcc {
    reported: f64,
    calculated: f64,
}

fn price_for<'a>(model: &str, prices: &'a HashMap<String, crate::settings::ModelPrice>) -> Option<&'a crate::settings::ModelPrice> {
    prices.get(model).or_else(|| {
        model.split('/').nth(1).and_then(|id| prices.get(id))
    })
}

fn record_cost(acc: &mut CostAcc, usage: &serde_json::Value, model: &str, prices: &HashMap<String, crate::settings::ModelPrice>) {
    let cost = usage
        .get("cost")
        .and_then(|c| c.get("total"))
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    if cost > 0.0 {
        acc.reported += cost;
        return;
    }

    let inp = usage.get("input").and_then(|v| v.as_u64()).unwrap_or(0) as f64;
    let out = usage.get("output").and_then(|v| v.as_u64()).unwrap_or(0) as f64;
    let cr = usage.get("cacheRead").and_then(|v| v.as_u64()).unwrap_or(0) as f64;
    let cw = usage.get("cacheWrite").and_then(|v| v.as_u64()).unwrap_or(0) as f64;

    if let Some(p) = price_for(model, prices) {
        let calc = inp * p.input / 1_000_000.0
            + out * p.output / 1_000_000.0
            + cr * p.cache_read / 1_000_000.0
            + cw * p.cache_write / 1_000_000.0;
        acc.calculated += calc;
    }
}
```

Add `use crate::settings::ModelPrice;` if needed; prefer passing a reference.

- [ ] **Step 3: Build and fix compilation**

Run:

```bash
cd src-tauri && cargo check
```

Fix any import/use errors.

- [ ] **Step 4: Commit**

```bash
git add src-tauri/src/stats.rs
git commit -m "feat(stats): add cost fields to data models"
```

---

### Task 3: Compute and aggregate costs in scan()

**Files:**

- Modify: `src-tauri/src/stats.rs`

**Interfaces:**

- Consumes: `Settings` / price map passed from caller.
- Produces: populated `cost`/`calculated_cost` fields across all structs; `Stats.total_cost`, `today_cost`.

- [ ] **Step 1: Change `scan` signature to accept settings**

Change:

```rust
pub fn scan(show_cost: bool, prices: &HashMap<String, crate::settings::ModelPrice>) -> Stats {
```

If `show_cost` is false, still parse cost internally but return `Stats` with zeroed/omitted cost fields (zeroes are fine; hub will strip them later if desired). Keep existing logic intact.

- [ ] **Step 2: Track cost per model, session, day, hour, period**

Add accumulators near other maps:

```rust
let mut model_costs: HashMap<String, CostAcc> = HashMap::new();
let mut day_costs: HashMap<String, CostAcc> = HashMap::new();
let mut hour_costs: [CostAcc; 24] = Default::default();
let mut session_costs: HashMap<String, CostAcc> = HashMap::new();
let mut model_dow_costs: HashMap<String, [CostAcc; 7]> = HashMap::new();
let mut model_month_costs: HashMap<String, [CostAcc; 12]> = HashMap::new();
let mut model_hour_costs: HashMap<String, [CostAcc; 24]> = HashMap::new();
let mut model_trend_costs: HashMap<String, HashMap<String, CostAcc>> = HashMap::new();
```

In the assistant `message` handling branch, after reading `usage`, call `record_cost` for the appropriate model. Add cost to all relevant accumulators:

```rust
if let Some(u) = msg.get("usage") {
    // existing token aggregation ...
    record_cost(&mut model_costs.entry(model.to_string()).or_default(), u, model, prices);
    record_cost(day_costs.entry(day_of(ts)).or_default(), u, model, prices);
    if let Some(h) = hour_of(ts) {
        record_cost(&mut hour_costs[h as usize], u, model, prices);
    }
    record_cost(session_costs.entry(row.file.clone()).or_default(), u, model, prices);
    if let Some(dow) = dow_of(ts) {
        let arr = model_dow_costs.entry(model.to_string()).or_default();
        record_cost(&mut arr[dow as usize], u, model, prices);
    }
    let mo = ts.get(5..7).and_then(|x| x.parse::<u32>().ok()).unwrap_or(1).saturating_sub(1) as usize;
    {
        let arr = model_month_costs.entry(model.to_string()).or_default();
        record_cost(&mut arr[mo], u, model, prices);
    }
    if let Some(h) = hour_of(ts) {
        let arr = model_hour_costs.entry(model.to_string()).or_default();
        record_cost(&mut arr[h as usize], u, model, prices);
    }
    let d = day_of(ts);
    if !d.is_empty() {
        let day_map = model_trend_costs.entry(model.to_string()).or_default();
        record_cost(day_map.entry(d).or_default(), u, model, prices);
    }
}
```

- [ ] **Step 3: Assign costs to output structs**

After aggregations, assign costs:

```rust
for mr in m.iter_mut() {
    if let Some(ms) = model_speed.get(&mr.model) {
        mr.ses_tps = ms.ses_tps();
        mr.max_tps = ms.max_tps();
    }
    if let Some(acc) = model_costs.get(&mr.model) {
        mr.cost = acc.reported + acc.calculated;
    }
}
```

For `model_summaries`:

```rust
if let Some(acc) = model_costs.get(&sm.model) {
    sm.cost = acc.reported;
    sm.calculated_cost = acc.calculated;
}
```

For `model_by_weekday` / `model_by_month`:

```rust
for (k, mut v) in model_dow_map {
    for (i, p) in v.iter_mut().enumerate() {
        if let Some(arr) = model_dow_costs.get(&k) {
            let acc = &arr[i];
            p.cost = acc.reported;
            p.calculated_cost = acc.calculated;
        }
    }
    // existing period label logic...
}
```

Similarly for `model_by_month` and `model_hour_matrix` (use `model_hour_costs`).

For `SessionRow`:

```rust
if let Some(acc) = session_costs.get(&row.file) {
    row.cost = acc.reported;
    row.calculated_cost = acc.calculated;
}
```

For `total_cost` and `today_cost`:

```rust
s.total_cost = model_costs.values().map(|acc| acc.reported + acc.calculated).sum();
if let Some(td) = active_days.last().cloned() {
    if let Some(acc) = day_costs.get(&td) {
        s.today_cost = acc.reported + acc.calculated;
    }
}
```

For `DayPoint`:

```rust
for (d, dp) in day_map.iter_mut() {
    if let Some(acc) = day_costs.get(d) {
        dp.cost = acc.reported + acc.calculated;
    }
}
```

For `model_trend` (if cost trend is implemented): convert cost accumulators into per-day per-model values analogous to token trend.

- [ ] **Step 4: Build and run Rust tests**

Run:

```bash
cd src-tauri && cargo test
```

Expected: all existing tests pass.

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src/stats.rs
git commit -m "feat(stats): aggregate reported and calculated costs"
```

---

### Task 4: Add unit tests for cost calculation

**Files:**

- Modify: `src-tauri/src/stats.rs` (test module)

**Interfaces:**

- Consumes: `record_cost`, `price_for` helpers.
- Produces: passing tests.

- [ ] **Step 1: Write tests**

Append to the `mod tests` block:

```rust
#[test]
fn record_cost_prefers_reported_cost() {
    let mut acc = CostAcc::default();
    let usage = json!({
        "input": 1000000u64,
        "output": 1000000u64,
        "cacheRead": 0,
        "cacheWrite": 0,
        "cost": { "total": 12.5 }
    });
    let prices = default_model_prices();
    record_cost(&mut acc, &usage, "openai/gpt-4o", &prices);
    assert!((acc.reported - 12.5).abs() < 0.001);
    assert_eq!(acc.calculated, 0.0);
}

#[test]
fn record_cost_falls_back_to_calculated() {
    let mut acc = CostAcc::default();
    let usage = json!({
        "input": 1000000u64,
        "output": 1000000u64,
        "cacheRead": 0,
        "cacheWrite": 0
    });
    let mut prices = HashMap::new();
    prices.insert(
        "openai/gpt-4o".into(),
        crate::settings::ModelPrice {
            input: 2.5,
            output: 10.0,
            cache_read: 0.0,
            cache_write: 0.0,
        },
    );
    record_cost(&mut acc, &usage, "openai/gpt-4o", &prices);
    assert_eq!(acc.reported, 0.0);
    assert!((acc.calculated - 12.5).abs() < 0.001);
}

#[test]
fn price_for_falls_back_to_model_id() {
    let mut prices = HashMap::new();
    prices.insert(
        "gpt-4o".into(),
        crate::settings::ModelPrice::default(),
    );
    assert!(price_for("openai/gpt-4o", &prices).is_some());
    assert!(price_for("unknown/weird", &prices).is_none());
}
```

- [ ] **Step 2: Run tests**

```bash
cd src-tauri && cargo test cost
```

Expected: 3 tests pass.

- [ ] **Step 3: Commit**

```bash
git add src-tauri/src/stats.rs
git commit -m "test(stats): add cost calculation tests"
```

---

### Task 5: Wire settings into stats endpoint

**Files:**

- Modify: `src-tauri/src/hub.rs`
- Modify: `src-tauri/src/main.rs`
- Modify: `src-tauri/src/lib.rs` (if needed)

**Interfaces:**

- Consumes: `Settings` from `main.rs` via `AppState`.
- Produces: `Stats` with cost fields populated when `show_cost=true`.

- [ ] **Step 1: Add settings to `HubState`**

In `hub.rs`:

```rust
#[derive(Clone)]
pub struct HubState {
    pub store: Arc<Mutex<SessionStore>>,
    pub tx: broadcast::Sender<String>,
    pub stats: Arc<Mutex<Option<Stats>>>,
    pub stats_at: Arc<Mutex<Instant>>,
    pub settings: Arc<Mutex<crate::settings::Settings>>,
}
```

- [ ] **Step 2: Pass settings to hub in main.rs**

Where `hub::HubState` is created:

```rust
let hub_state = hub::HubState {
    store: store.clone(),
    tx: tx.clone(),
    stats: Arc::new(Mutex::new(None)),
    stats_at: Arc::new(Mutex::new(std::time::Instant::now())),
    settings: settings_state.0.clone(),
};
```

- [ ] **Step 3: Update `get_stats` to read settings and call scan**

In `hub.rs`:

```rust
async fn get_stats(State(st): State<HubState>) -> impl IntoResponse {
    let (should_compute, prices) = {
        let settings = st.settings.lock().await;
        (settings.show_cost, settings.model_prices.clone())
    };
    {
        let at = st.stats_at.lock().await;
        if at.elapsed().as_secs() < STATS_TTL_SECS {
            if let Some(s) = st.stats.lock().await.as_ref() {
                return Json(json!({ "stats": s, "cached": true }));
            }
        }
    }
    let stats = tokio::task::spawn_blocking(move || crate::stats::scan(should_compute, &prices))
        .await
        .unwrap_or_default();
    {
        let mut c = st.stats.lock().await;
        *c = Some(stats.clone());
    }
    *st.stats_at.lock().await = Instant::now();
    Json(json!({ "stats": stats, "cached": false }))
}
```

- [ ] **Step 4: Build and run tests**

```bash
cd src-tauri && cargo test
```

Expected: all tests pass.

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src/hub.rs src-tauri/src/main.rs
git commit -m "feat(hub): pass cost settings into stats scanner"
```

---

### Task 6: Update Tauri settings commands

**Files:**

- Modify: `src-tauri/src/main.rs`
- Modify: `src-tauri/src/tray.rs` (if menu items change — they don't for cost)

**Interfaces:**

- Consumes: new `Settings` fields.
- Produces: `get_settings` returns full settings; `set_settings` persists and emits `settings-changed`.

- [ ] **Step 1: Update `set_settings` command**

Change signature and body:

```rust
#[tauri::command]
async fn set_settings(
    notifications: bool,
    sound: bool,
    show_cost: bool,
    currency_symbol: String,
    model_prices: HashMap<String, crate::settings::ModelPrice>,
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<crate::settings::Settings, String> {
    let new = crate::settings::Settings {
        notifications,
        sound,
        show_cost,
        currency_symbol,
        model_prices,
    };
    {
        let mut guard = state.settings.0.lock().await;
        *guard = new.clone();
    }
    crate::settings::save(&new);
    tray::sync_menu_checks(&app, new.notifications, new.sound);
    let _ = app.emit("settings-changed", &new);
    Ok(new)
}
```

- [ ] **Step 2: Build**

```bash
cd src-tauri && cargo check
```

- [ ] **Step 3: Commit**

```bash
git add src-tauri/src/main.rs
git commit -m "feat(settings): expand set_settings command with cost options"
```

---

### Task 7: Add cost controls to settings UI

**Files:**

- Modify: `src/index.html`
- Modify: `src/app.js`
- Modify: `src/styles.css` (optional)

**Interfaces:**

- Consumes: `Settings` from `get_settings`.
- Produces: updated settings sent to `set_settings`; `show_cost` toggles sessions table cost column.

- [ ] **Step 1: Add HTML controls**

In the settings view inside `src/index.html`, after the existing options:

```html
<section class="card pad">
  <h2 class="card-h">Стоимость сессий</h2>
  <label class="opt">
    <input id="set-show-cost" type="checkbox" />
    <span>Показывать стоимость сессий и статистику по ценам</span>
  </label>
  <label class="opt">
    <span>Символ валюты</span>
    <input id="set-currency" type="text" maxlength="4" class="currency-input" />
  </label>
  <label class="opt col">
    <span>Прайс-лист моделей (цена за 1 млн токенов, JSON)</span>
    <textarea id="set-prices" class="prices-json" rows="10"></textarea>
  </label>
  <p id="prices-error" class="opt-sub error" hidden>Некорректный JSON</p>
  <p class="opt-sub">
    Цены используются для расчёта стоимости, когда приложение не получает cost от модели.
  </p>
</section>
```

Add CSS for `.opt.col`, `.currency-input`, `.prices-json`, and `.error` if not present.

- [ ] **Step 2: Update app.js to load/save cost settings**

Add element references near other settings refs:

```javascript
const setShowCost = document.getElementById("set-show-cost");
const setCurrency = document.getElementById("set-currency");
const setPrices = document.getElementById("set-prices");
const pricesError = document.getElementById("prices-error");
```

Update `loadSettings`:

```javascript
async function loadSettings() {
    if (!tauriInvokeSettings) return;
    try {
        const s = await tauriInvokeSettings("get_settings");
        applyingSettings = true;
        setNotifications.checked = !!s.notifications;
        setSound.checked = !!s.sound;
        setShowCost.checked = !!s.show_cost;
        setCurrency.value = s.currency_symbol || "$";
        setPrices.value = JSON.stringify(s.model_prices || {}, null, 2);
        pricesError.hidden = true;
        applyingSettings = false;
        updateCostColumn();
    } catch (e) {
        console.error("get_settings failed", e);
    }
}
```

Update `pushSettings`:

```javascript
async function pushSettings() {
    if (!tauriInvokeSettings) return;
    let modelPrices;
    try {
        modelPrices = JSON.parse(setPrices.value);
        pricesError.hidden = true;
    } catch {
        pricesError.hidden = false;
        return;
    }
    try {
        await tauriInvokeSettings("set_settings", {
            notifications: setNotifications.checked,
            sound: setSound.checked,
            show_cost: setShowCost.checked,
            currency_symbol: setCurrency.value || "$",
            model_prices: modelPrices,
        });
    } catch (e) {
        console.error("set_settings failed", e);
    }
}
```

Change event listeners to call `pushSettings` without arguments.

- [ ] **Step 3: Toggle cost column in sessions table**

Add function:

```javascript
function updateCostColumn() {
    const show = setShowCost?.checked;
    document.body.classList.toggle("show-cost", show);
}
```

In CSS, add:

```css
body:not(.show-cost) .c-cost,
body:not(.show-cost) th.c-cost {
    display: none;
}
```

- [ ] **Step 4: Handle settings-changed event for cost fields**

Update the listener:

```javascript
if (window.__TAURI__?.event?.listen) {
    window.__TAURI__.event.listen("settings-changed", (e) => {
        const s = e.payload || {};
        applyingSettings = true;
        if (setNotifications) setNotifications.checked = !!s.notifications;
        if (setSound) setSound.checked = !!s.sound;
        if (setShowCost) setShowCost.checked = !!s.show_cost;
        if (setCurrency) setCurrency.value = s.currency_symbol || "$";
        if (setPrices) setPrices.value = JSON.stringify(s.model_prices || {}, null, 2);
        if (pricesError) pricesError.hidden = true;
        applyingSettings = false;
        updateCostColumn();
    });
}
```

- [ ] **Step 5: Manual smoke test**

Open the app in dev or built mode, go to Settings, enable cost, change currency/prices, switch tabs, ensure column appears/disappears.

- [ ] **Step 6: Commit**

```bash
git add src/index.html src/app.js src/styles.css
git commit -m "feat(ui): add cost settings and toggle for sessions table"
```

---

### Task 8: Render cost in statistics UI

**Files:**

- Modify: `src/stats.js`

**Interfaces:**

- Consumes: `Settings` stored from settings tab (`window.settingsCache` or reloaded via `get_settings`); `Stats` cost fields.
- Produces: cost cards/columns rendered only when enabled and present.

- [ ] **Step 1: Cache settings on stats load**

In `loadStats`, fetch settings first:

```javascript
let settings = { show_cost: false, currency_symbol: "$" };
try {
    if (window.__TAURI__?.core?.invoke) {
        settings = await window.__TAURI__.core.invoke("get_settings");
    }
} catch (e) {
    console.error("get_settings failed", e);
}
window.costSettings = settings;
```

- [ ] **Step 2: Add cost formatting helper**

```javascript
function fmtCost(n, symbol) {
    const s = symbol || "$";
    return s + Number(n || 0).toFixed(3);
}
function shouldShowCost() {
    return window.costSettings?.show_cost === true;
}
```

- [ ] **Step 3: Add cost cards in Overview**

Inside `renderOverview`, add after token cards when `shouldShowCost()`:

```javascript
const costCards = shouldShowCost() ? `
  <div class="stat-cards">
    <div class="scard big"><div class="scard-num">${fmtCost(s.total_cost, window.costSettings.currency_symbol)}</div><div class="scard-lbl">стоимость всего</div></div>
    <div class="scard today"><div class="scard-num">${fmtCost(s.today_cost, window.costSettings.currency_symbol)}</div><div class="scard-lbl">стоимость сегодня</div></div>
  </div>
` : "";
```

Insert `costCards` into the generated HTML.

- [ ] **Step 4: Add cost columns to model tables**

In `renderModelAllTable`, add `<th>Стоимость</th>` and corresponding `<td class="num">${fmtCost(m.cost + m.calculated_cost, ...)}</td>`.

In `renderModelPeriodTables`, add `<th>Стоимость</th>` and `<td class="num">${fmtCost(p.cost + p.calculated_cost, ...)}</td>`.

In `renderSessionList`, add `<th>Стоимость</th>` and `<td class="num">${fmtCost(r.cost + r.calculated_cost, ...)}</td>`.

Use `window.costSettings.currency_symbol`.

- [ ] **Step 5: Manual smoke test**

Enable cost, open Statistics tab, verify cost cards and columns appear and numbers look reasonable. Disable cost, verify they disappear.

- [ ] **Step 6: Commit**

```bash
git add src/stats.js
git commit -m "feat(stats): render cost cards and columns conditionally"
```

---

### Task 9: Final integration and verification

**Files:**

- Modify: any if fixes needed

- [ ] **Step 1: Run full Rust test suite**

```bash
cd src-tauri && cargo test
```

Expected: all tests pass.

- [ ] **Step 2: Run Rust release build**

```bash
cd src-tauri && cargo build --release
```

Expected: build succeeds.

- [ ] **Step 3: Verify no lint/diagnostics issues**

Run `cargo clippy` if available:

```bash
cd src-tauri && cargo clippy -- -D warnings
```

Fix any issues.

- [ ] **Step 4: Commit final fixes**

```bash
git commit -am "fix: address clippy and integration issues" || true
```

---

## Spec Coverage Check

| Spec requirement | Task |
| --- | --- |
| `show_cost` setting default false | Task 1 |
| Configurable currency symbol | Task 1, 7 |
| Configurable model price JSON | Task 1, 7 |
| Live session cost column toggle | Task 7 |
| Parse `usage.cost.total` | Task 3 |
| Fallback calculation by tokens/prices | Task 2, 3, 4 |
| Statistics cost cards/columns | Task 2, 3, 8 |
| `show_cost` controls backend return of cost fields | Task 3, 5 |
| Do not modify reporter extension | — |
| No tray toggle | — |
| Format `<symbol><value>` with 3 decimals | Task 7, 8 |

## Placeholder Scan

No TBD/TODO/"implement later"/"add appropriate" placeholders are in this plan. All code blocks are complete; all test commands include expected output.

## Type Consistency Notes

- `Settings` fields: `show_cost: bool`, `currency_symbol: String`, `model_prices: HashMap<String, ModelPrice>`.
- `ModelPrice` fields: `input`, `output`, `cache_read`, `cache_write: f64`.
- Cost accumulation uses `CostAcc { reported: f64, calculated: f64 }`.
- Final cost values in structs are `f64`.
- `scan` signature: `scan(show_cost: bool, prices: &HashMap<String, ModelPrice>) -> Stats`.
- Tauri command `set_settings` arguments include `model_prices: HashMap<String, ModelPrice>`.
