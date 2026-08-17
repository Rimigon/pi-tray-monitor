// Сканер session-файлов pi (~/.pi/agent/sessions/**/*.jsonl) для статистики.
// Метрики — токены/сообщения/ходы/время/инструменты (не деньги: у пользователя подписки).

use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Default)]
pub struct Tokens {
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    pub total: u64,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct DayPoint {
    pub day: String,
    pub messages: u64,
    pub turns: u64,
    pub tokens: u64,
    #[serde(skip_serializing_if = "is_zero")]
    pub cost: f64,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct ModelRow {
    pub model: String,
    pub sessions: u64,
    pub messages: u64,
    pub tokens: u64,
    pub cache_read: u64,
    pub input: u64,
    pub ses_tps: f64,
    pub max_tps: f64,
    #[serde(skip_serializing_if = "is_zero")]
    pub cost: f64,
    #[serde(skip_serializing_if = "is_zero")]
    pub calculated_cost: f64,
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
    #[serde(skip_serializing_if = "is_zero")]
    pub cost: f64,
    #[serde(skip_serializing_if = "is_zero")]
    pub calculated_cost: f64,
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
    #[serde(skip_serializing_if = "is_zero")]
    pub cost: f64,
    #[serde(skip_serializing_if = "is_zero")]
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
    #[serde(skip_serializing_if = "is_zero")]
    pub cost: f64,
    #[serde(skip_serializing_if = "is_zero")]
    pub calculated_cost: f64,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct ModelHourCell {
    pub hour: u8,
    pub tokens: u64,
    pub messages: u64,
    #[serde(skip_serializing_if = "is_zero")]
    pub cost: f64,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct ModelTrendPoint {
    pub day: String,
    pub model_tokens: Vec<(String, u64)>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct Stats {
    pub sessions: u64,
    pub messages: u64,
    pub turns: u64,
    pub tokens: Tokens,
    #[serde(skip_serializing_if = "is_zero")]
    pub total_cost: f64,
    #[serde(skip_serializing_if = "is_zero")]
    pub today_cost: f64,
    pub today_tokens: u64,
    pub today_messages: u64,
    pub today_turns: u64,
    pub today_sessions: u64,
    pub days: Vec<DayPoint>,
    pub models: Vec<ModelRow>,
    pub model_summaries: Vec<ModelSummary>,
    pub model_by_weekday: HashMap<String, Vec<ModelPeriodRow>>,
    pub model_by_month: HashMap<String, Vec<ModelPeriodRow>>,
    pub model_hour_matrix: HashMap<String, Vec<ModelHourCell>>,
    pub model_trend: Vec<ModelTrendPoint>,
    pub tools: Vec<(String, u64)>,
    pub top_programs: Vec<(String, u64)>,
    pub top_files: Vec<(String, u64)>,
    pub hour_counts: [u64; 24],
    pub streak: u64,
    pub first_activity: Option<String>,
    pub last_activity: Option<String>,
    pub favorite_model: Option<String>,
    pub favorite_project: Option<String>,
    pub favorite_hour: Option<u64>,
    pub session_list: Vec<SessionRow>,
    pub scanned_sessions: u64,
    pub errors: u64,
    pub speed_ses: f64,
    pub speed_max: f64,
}

fn sessions_dir() -> Option<PathBuf> {
    let home = std::env::var("USERPROFILE")
        .ok()
        .or_else(|| std::env::var("HOME").ok())?;
    Some(PathBuf::from(home).join(".pi/agent/sessions"))
}

fn day_of(ts: &str) -> String {
    ts.get(0..10).unwrap_or("").to_string()
}
fn hour_of(ts: &str) -> Option<u64> {
    ts.get(11..13)?.parse().ok()
}
fn dow_of(ts: &str) -> Option<u8> {
    let s = ts.get(0..10)?;
    let p: Vec<&str> = s.split('-').collect();
    if p.len() != 3 {
        return None;
    }
    let y: i32 = p[0].parse().ok()?;
    let m: u32 = p[1].parse().ok()?;
    let d: u32 = p[2].parse().ok()?;
    // алгормит Зеллера; 0=Воскресенье, 1=Понедельник, ..., 6=Суббота
    let (y, m) = if m < 3 { (y - 1, m + 12) } else { (y, m) };
    let k = y % 100;
    let j = y / 100;
    let h = (d as i32 + (13 * (m + 1) as i32) / 5 + k + k / 4 + j / 4 + 5 * j) % 7;
    Some(((h + 6) % 7) as u8)
}
#[cfg(test)]
fn month_label(ts: &str) -> String {
    const NAMES: [&str; 12] = [
        "Янв", "Фев", "Мар", "Апр", "Май", "Июн", "Июл", "Авг", "Сен", "Окт", "Ноя", "Дек",
    ];
    let m = ts
        .get(5..7)
        .and_then(|x| x.parse::<u32>().ok())
        .unwrap_or(1) as usize;
    NAMES[(m.saturating_sub(1)) % 12].to_string()
}
#[cfg(test)]
fn ym_of(ts: &str) -> String {
    ts.get(0..7).unwrap_or("").to_string()
}
fn first_word(s: &str) -> String {
    s.split_whitespace().next().unwrap_or("").to_string()
}

/// Дни от 1970-01-01 для гражданской даты (алгоритм Говарда Хиннанта).
fn days_from_civil(y: i32, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp as u64 + 2) / 5 + d as u64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era as i64 * 146097 + doe as i64 - 719468
}

/// Парсит ISO-8601 вида "2026-06-08T08:10:38.649Z" в секунды от эпохи (UTC, f64).
fn epoch_secs(ts: &str) -> Option<f64> {
    let s = ts;
    let y: i32 = s.get(0..4)?.parse().ok()?;
    let mo: u32 = s.get(5..7)?.parse().ok()?;
    let d: u32 = s.get(8..10)?.parse().ok()?;
    let h: u32 = s.get(11..13)?.parse().ok()?;
    let mi: u32 = s.get(14..16)?.parse().ok()?;
    let se: u32 = s.get(17..19)?.parse().ok()?;
    let ms: f64 = s
        .get(20..23)
        .and_then(|x| x.parse::<f64>().ok())
        .unwrap_or(0.0);
    let days = days_from_civil(y, mo, d);
    Some(days as f64 * 86400.0 + h as f64 * 3600.0 + mi as f64 * 60.0 + se as f64 + ms / 1000.0)
}

/// Накопитель для стоимости: присланная моделью + расчётная по прайсу.
#[derive(Default, Clone)]
struct CostAcc {
    reported: f64,
    calculated: f64,
}

fn price_for<'a>(
    model: &str,
    prices: &'a HashMap<String, crate::settings::ModelPrice>,
) -> Option<&'a crate::settings::ModelPrice> {
    prices
        .get(model)
        .or_else(|| model.split('/').nth(1).and_then(|id| prices.get(id)))
}

fn record_cost(
    acc: &mut CostAcc,
    usage: &Value,
    model: &str,
    prices: &HashMap<String, crate::settings::ModelPrice>,
) {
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
    let cw = usage
        .get("cacheWrite")
        .and_then(|v| v.as_u64())
        .unwrap_or(0) as f64;

    if let Some(p) = price_for(model, prices) {
        let calc = inp * p.input / 1_000_000.0
            + out * p.output / 1_000_000.0
            + cr * p.cache_read / 1_000_000.0
            + cw * p.cache_write / 1_000_000.0;
        acc.calculated += calc;
    }
}

/// Накопитель для расчёта скорости (Ses = токены/длительность, Max = максимальная скорость хода).
#[derive(Default, Clone)]
struct SpeedAcc {
    first: Option<f64>,
    last: Option<f64>,
    prev: Option<f64>,
    total_tokens: u64,
    max_tps: f64,
}
impl SpeedAcc {
    fn record(&mut self, ts: f64, out_tokens: u64) {
        if self.first.is_none() {
            self.first = Some(ts);
        }
        if let Some(p) = self.prev {
            let dur = ts - p;
            if dur >= 1.0 {
                let tps = out_tokens as f64 / dur;
                if tps > self.max_tps {
                    self.max_tps = tps;
                }
            }
        }
        self.prev = Some(ts);
        self.last = Some(ts);
        self.total_tokens += out_tokens;
    }
    fn ses_tps(&self) -> f64 {
        match (self.first, self.last) {
            (Some(a), Some(b)) if b > a => self.total_tokens as f64 / (b - a),
            _ => 0.0,
        }
    }
    fn max_tps(&self) -> f64 {
        self.max_tps
    }
}

fn collect_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect_files(&p, out);
        } else if p.extension().and_then(|e| e.to_str()) == Some("jsonl") {
            out.push(p);
        }
    }
}

fn bump_max(cur: &mut Option<String>, ts: &str, is_max: bool) {
    if ts.is_empty() {
        return;
    }
    match cur {
        Some(c) => {
            let better = if is_max {
                ts > c.as_str()
            } else {
                ts < c.as_str()
            };
            if better {
                *c = ts.to_string();
            }
        }
        None => *cur = Some(ts.to_string()),
    }
}

pub fn scan(_show_cost: bool, prices: &HashMap<String, crate::settings::ModelPrice>) -> Stats {
    let mut s = Stats::default();
    let Some(base) = sessions_dir() else { return s };

    let mut files = Vec::new();
    collect_files(&base, &mut files);
    s.scanned_sessions = files.len() as u64;

    let mut day_map: HashMap<String, DayPoint> = HashMap::new();
    let mut hour_counts = [0u64; 24];
    let mut model_map: HashMap<String, ModelRow> = HashMap::new();
    let mut tool_map: HashMap<String, u64> = HashMap::new();
    let mut prog_map: HashMap<String, u64> = HashMap::new();
    let mut file_map: HashMap<String, u64> = HashMap::new();
    let mut project_map: HashMap<String, u64> = HashMap::new();
    let mut active_days: BTreeSet<String> = BTreeSet::new();
    let mut first_ts: Option<String> = None;
    let mut last_ts: Option<String> = None;
    let mut session_rows: Vec<SessionRow> = Vec::new();

    // Новые накопители по моделям: сводка, дни недели, месяцы, часы, тренд.
    let mut model_summary_map: HashMap<String, ModelSummary> = HashMap::new();
    let mut model_dow_map: HashMap<String, [ModelPeriodRow; 7]> = HashMap::new();
    let mut model_month_map: HashMap<String, [ModelPeriodRow; 12]> = HashMap::new();
    let mut model_hour_map: HashMap<String, [ModelHourCell; 24]> = HashMap::new();
    let mut model_trend_map: HashMap<String, HashMap<String, u64>> = HashMap::new();
    let mut model_first_ts: HashMap<String, Option<String>> = HashMap::new();
    let mut model_last_ts: HashMap<String, Option<String>> = HashMap::new();
    let mut model_dow_counts: HashMap<String, [u64; 7]> = HashMap::new();
    let mut model_hour_counts: HashMap<String, [u64; 24]> = HashMap::new();

    // Скорость: общий накопитель + по моделям.
    let mut g_speed = SpeedAcc::default();
    let mut model_speed: HashMap<String, SpeedAcc> = HashMap::new();

    // Стоимость: накопители.
    let mut model_costs: HashMap<String, CostAcc> = HashMap::new();
    let mut day_costs: HashMap<String, CostAcc> = HashMap::new();
    let mut hour_costs: [CostAcc; 24] = Default::default();
    let mut session_costs: HashMap<String, CostAcc> = HashMap::new();
    let mut model_dow_costs: HashMap<String, [CostAcc; 7]> = HashMap::new();
    let mut model_month_costs: HashMap<String, [CostAcc; 12]> = HashMap::new();
    let mut model_hour_costs: HashMap<String, [CostAcc; 24]> = HashMap::new();

    for f in &files {
        let txt = match std::fs::read_to_string(f) {
            Ok(t) => t,
            Err(_) => {
                s.errors += 1;
                continue;
            }
        };
        let mut row = SessionRow {
            file: f.to_string_lossy().to_string(),
            ..Default::default()
        };
        let mut models_in_session: BTreeSet<String> = BTreeSet::new();
        let mut name = String::new();
        let mut sess_speed = SpeedAcc::default();

        for line in txt.lines() {
            if line.trim().is_empty() {
                continue;
            }
            let v: Value = match serde_json::from_str(line) {
                Ok(v) => v,
                Err(_) => {
                    s.errors += 1;
                    continue;
                }
            };
            match v.get("type").and_then(|t| t.as_str()) {
                Some("session") => {
                    s.sessions += 1;
                    row.cwd = v
                        .get("cwd")
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string();
                    row.started = v
                        .get("timestamp")
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string();
                    row.last = row.started.clone();
                    bump_max(&mut first_ts, &row.started, false);
                    bump_max(&mut last_ts, &row.started, true);
                }
                Some("session_info") => {
                    if let Some(n) = v.get("name").and_then(|x| x.as_str()) {
                        name = n.to_string();
                    }
                }
                Some("message") => {
                    let msg = match v.get("message") {
                        Some(m) => m,
                        None => continue,
                    };
                    let role = msg.get("role").and_then(|r| r.as_str()).unwrap_or("");
                    let ts = v.get("timestamp").and_then(|x| x.as_str()).unwrap_or("");
                    if !ts.is_empty() {
                        bump_max(&mut first_ts, ts, false);
                        bump_max(&mut last_ts, ts, true);
                        if row.last.is_empty() || ts > row.last.as_str() {
                            row.last = ts.to_string();
                        }
                    }
                    s.messages += 1;
                    row.messages += 1;
                    let d = day_of(ts);
                    if !d.is_empty() {
                        let dp = day_map.entry(d.clone()).or_insert_with(|| DayPoint {
                            day: d,
                            ..Default::default()
                        });
                        dp.messages += 1;
                        active_days.insert(dp.day.clone());
                    }
                    if let Some(h) = hour_of(ts) {
                        hour_counts[h as usize] += 1;
                    }

                    if role == "assistant" {
                        s.turns += 1;
                        row.turns += 1;
                        if let Some(dp) = day_map.get_mut(&day_of(ts)) {
                            dp.turns += 1;
                        }
                        if let Some(u) = msg.get("usage") {
                            let inp = u.get("input").and_then(|x| x.as_u64()).unwrap_or(0);
                            let out = u.get("output").and_then(|x| x.as_u64()).unwrap_or(0);
                            let cr = u.get("cacheRead").and_then(|x| x.as_u64()).unwrap_or(0);
                            let cw = u.get("cacheWrite").and_then(|x| x.as_u64()).unwrap_or(0);
                            let tot = u
                                .get("totalTokens")
                                .and_then(|x| x.as_u64())
                                .unwrap_or(inp + out + cr + cw);
                            s.tokens.input += inp;
                            s.tokens.output += out;
                            s.tokens.cache_read += cr;
                            s.tokens.cache_write += cw;
                            s.tokens.total += tot;
                            row.tokens += tot;
                            if let Some(dp) = day_map.get_mut(&day_of(ts)) {
                                dp.tokens += tot;
                            }
                            // Скорость: общий/сессия/модель накопители (по output токенам).
                            if let Some(t) = epoch_secs(ts) {
                                sess_speed.record(t, out);
                                g_speed.record(t, out);
                            }
                            let model = msg.get("model").and_then(|x| x.as_str()).unwrap_or("");
                            if !model.is_empty() {
                                row.model = model.to_string();
                                if let Some(t) = epoch_secs(ts) {
                                    model_speed
                                        .entry(model.to_string())
                                        .or_default()
                                        .record(t, out);
                                }
                                let is_first_for_model =
                                    !models_in_session.iter().any(|x| x == model);
                                let m = model_map.entry(model.to_string()).or_default();
                                m.model = model.to_string();
                                m.messages += 1;
                                m.tokens += tot;
                                m.cache_read += cr;
                                m.input += inp;
                                if is_first_for_model {
                                    m.sessions += 1;
                                    models_in_session.insert(model.to_string());
                                }

                                // Стоимость: общая + по моделям/дням/часам/периодам.
                                record_cost(
                                    model_costs.entry(model.to_string()).or_default(),
                                    u,
                                    model,
                                    prices,
                                );
                                record_cost(
                                    day_costs.entry(day_of(ts)).or_default(),
                                    u,
                                    model,
                                    prices,
                                );
                                if let Some(h) = hour_of(ts) {
                                    record_cost(&mut hour_costs[h as usize], u, model, prices);
                                }
                                record_cost(
                                    session_costs.entry(row.file.clone()).or_default(),
                                    u,
                                    model,
                                    prices,
                                );

                                // Расширенная агрегация по моделям.
                                let sm = model_summary_map.entry(model.to_string()).or_insert_with(
                                    || ModelSummary {
                                        model: model.to_string(),
                                        ..Default::default()
                                    },
                                );
                                if is_first_for_model {
                                    sm.sessions += 1;
                                }
                                sm.messages += 1;
                                sm.turns += 1;
                                sm.tokens += tot;
                                sm.input += inp;
                                sm.output += out;
                                sm.cache_read += cr;
                                sm.cache_write += cw;
                                bump_max(
                                    model_first_ts.entry(model.to_string()).or_default(),
                                    ts,
                                    false,
                                );
                                bump_max(
                                    model_last_ts.entry(model.to_string()).or_default(),
                                    ts,
                                    true,
                                );

                                if let Some(dow) = dow_of(ts) {
                                    let arr = model_dow_map.entry(model.to_string()).or_default();
                                    let p = &mut arr[dow as usize];
                                    p.period = ["Вс", "Пн", "Вт", "Ср", "Чт", "Пт", "Суб"]
                                        [dow as usize]
                                        .to_string();
                                    p.messages += 1;
                                    p.turns += 1;
                                    p.tokens += tot;
                                    p.input += inp;
                                    p.output += out;
                                    p.cache_read += cr;
                                    p.cache_write += cw;
                                    model_dow_counts.entry(model.to_string()).or_default()
                                        [dow as usize] += 1;
                                    record_cost(
                                        &mut model_dow_costs.entry(model.to_string()).or_default()
                                            [dow as usize],
                                        u,
                                        model,
                                        prices,
                                    );
                                }

                                let mo = ts
                                    .get(5..7)
                                    .and_then(|x| x.parse::<u32>().ok())
                                    .unwrap_or(1)
                                    .saturating_sub(1)
                                    as usize;
                                {
                                    let arr = model_month_map.entry(model.to_string()).or_default();
                                    let p = &mut arr[mo];
                                    p.period = [
                                        "Янв", "Фев", "Мар", "Апр", "Май", "Июн", "Июл", "Авг",
                                        "Сен", "Окт", "Ноя", "Дек",
                                    ][mo]
                                        .to_string();
                                    p.messages += 1;
                                    p.turns += 1;
                                    p.tokens += tot;
                                    p.input += inp;
                                    p.output += out;
                                    p.cache_read += cr;
                                    p.cache_write += cw;
                                    record_cost(
                                        &mut model_month_costs
                                            .entry(model.to_string())
                                            .or_default()[mo],
                                        u,
                                        model,
                                        prices,
                                    );
                                }

                                if let Some(h) = hour_of(ts) {
                                    let arr = model_hour_map.entry(model.to_string()).or_default();
                                    let c = &mut arr[h as usize];
                                    c.hour = h as u8;
                                    c.messages += 1;
                                    c.tokens += tot;
                                    model_hour_counts.entry(model.to_string()).or_default()
                                        [h as usize] += 1;
                                    record_cost(
                                        &mut model_hour_costs.entry(model.to_string()).or_default()
                                            [h as usize],
                                        u,
                                        model,
                                        prices,
                                    );
                                }

                                let d = day_of(ts);
                                if !d.is_empty() {
                                    *model_trend_map
                                        .entry(model.to_string())
                                        .or_default()
                                        .entry(d)
                                        .or_insert(0) += tot;
                                }
                            }
                        }
                        if let Some(content) = msg.get("content").and_then(|c| c.as_array()) {
                            for blk in content {
                                if blk.get("type").and_then(|t| t.as_str()) != Some("toolCall") {
                                    continue;
                                }
                                let name = blk.get("name").and_then(|x| x.as_str()).unwrap_or("");
                                if !name.is_empty() {
                                    *tool_map.entry(name.to_string()).or_insert(0) += 1;
                                }
                                let args = blk.get("arguments");
                                if name == "bash" {
                                    if let Some(cmd) =
                                        args.and_then(|a| a.get("command")).and_then(|c| c.as_str())
                                    {
                                        let prog = first_word(cmd);
                                        if !prog.is_empty() {
                                            *prog_map.entry(prog).or_insert(0) += 1;
                                        }
                                    }
                                }
                                if matches!(
                                    name,
                                    "read"
                                        | "write"
                                        | "edit"
                                        | "edit_symbol"
                                        | "read_symbol"
                                        | "read_enclosing"
                                        | "module_report"
                                ) {
                                    if let Some(p) =
                                        args.and_then(|a| a.get("path")).and_then(|c| c.as_str())
                                    {
                                        *file_map.entry(p.to_string()).or_insert(0) += 1;
                                    }
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        }

        if row.name.is_empty() {
            row.name = name;
        }
        if row.name.is_empty() {
            row.name = Path::new(&row.file)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string();
        }
        *project_map.entry(row.cwd.clone()).or_insert(0) += row.messages;
        if let Some(acc) = session_costs.get(&row.file) {
            row.cost = acc.reported;
            row.calculated_cost = acc.calculated;
        }
        row.ses_tps = sess_speed.ses_tps();
        row.max_tps = sess_speed.max_tps();
        session_rows.push(row);
    }

    // today — последний день с активностью (ближайший к «сейчас»).
    if let Some(td) = active_days.last().cloned() {
        if let Some(dp) = day_map.get_mut(&td) {
            s.today_messages = dp.messages;
            s.today_turns = dp.turns;
            s.today_tokens = dp.tokens;
            if let Some(acc) = day_costs.get(&td) {
                s.today_cost = acc.reported + acc.calculated;
            }
        }
        s.today_sessions = session_rows
            .iter()
            .filter(|r| r.started.get(0..10) == Some(td.as_str()))
            .count() as u64;
    }

    s.days = {
        let mut v: Vec<DayPoint> = day_map.into_values().collect();
        for dp in v.iter_mut() {
            if let Some(acc) = day_costs.get(&dp.day) {
                dp.cost = acc.reported + acc.calculated;
            }
        }
        v.sort_by(|a, b| a.day.cmp(&b.day));
        v
    };
    s.hour_counts = hour_counts;
    s.tools = top_n(tool_map, 12);
    s.top_programs = top_n(prog_map, 10);
    s.top_files = top_n(file_map, 10);
    s.models = {
        let mut m: Vec<ModelRow> = model_map.into_values().collect();
        for mr in m.iter_mut() {
            if let Some(ms) = model_speed.get(&mr.model) {
                mr.ses_tps = ms.ses_tps();
                mr.max_tps = ms.max_tps();
            }
            if let Some(acc) = model_costs.get(&mr.model) {
                mr.cost = acc.reported;
                mr.calculated_cost = acc.calculated;
            }
        }
        m.sort_by_key(|a| std::cmp::Reverse(a.tokens));
        m
    };

    s.model_summaries = {
        let mut v: Vec<ModelSummary> = model_summary_map
            .into_values()
            .map(|mut sm| {
                sm.avg_turn_tokens = sm.tokens.checked_div(sm.turns).unwrap_or(0);
                sm.avg_session_tokens = sm.tokens.checked_div(sm.sessions).unwrap_or(0);
                if let Some(ms) = model_speed.get(&sm.model) {
                    sm.ses_tps = ms.ses_tps();
                    sm.max_tps = ms.max_tps();
                }
                if let Some(acc) = model_costs.get(&sm.model) {
                    sm.cost = acc.reported;
                    sm.calculated_cost = acc.calculated;
                }
                if sm.tokens > 0 {
                    sm.pct_input = ((sm.input as f64 / sm.tokens as f64) * 100.0) as u8;
                    sm.pct_output = ((sm.output as f64 / sm.tokens as f64) * 100.0) as u8;
                    sm.pct_cache = (((sm.cache_read + sm.cache_write) as f64 / sm.tokens as f64)
                        * 100.0) as u8;
                }
                sm.favorite_day_of_week = model_dow_counts.get(&sm.model).and_then(|counts| {
                    counts
                        .iter()
                        .enumerate()
                        .max_by_key(|(_, c)| **c)
                        .map(|(i, _)| ["Вс", "Пн", "Вт", "Ср", "Чт", "Пт", "Суб"][i].to_string())
                });
                sm.favorite_hour = model_hour_counts.get(&sm.model).and_then(|counts| {
                    counts
                        .iter()
                        .enumerate()
                        .max_by_key(|(_, c)| **c)
                        .map(|(i, _)| i as u8)
                });
                sm.first_used = model_first_ts.remove(&sm.model).unwrap_or_default();
                sm.last_used = model_last_ts.remove(&sm.model).unwrap_or_default();
                sm
            })
            .collect();
        v.sort_by_key(|a| std::cmp::Reverse(a.tokens));
        v
    };

    s.model_by_weekday = model_dow_map
        .into_iter()
        .map(|(k, mut v)| {
            v.iter_mut().enumerate().for_each(|(i, p)| {
                if p.period.is_empty() {
                    p.period = ["Вс", "Пн", "Вт", "Ср", "Чт", "Пт", "Суб"][i].to_string();
                }
                if let Some(arr) = model_dow_costs.get(&k) {
                    let acc = &arr[i];
                    p.cost = acc.reported;
                    p.calculated_cost = acc.calculated;
                }
            });
            (k, v.to_vec())
        })
        .collect();
    s.model_by_month = model_month_map
        .into_iter()
        .map(|(k, mut v)| {
            v.iter_mut().enumerate().for_each(|(i, p)| {
                if p.period.is_empty() {
                    p.period = [
                        "Янв", "Фев", "Мар", "Апр", "Май", "Июн", "Июл", "Авг", "Сен", "Окт",
                        "Ноя", "Дек",
                    ][i]
                        .to_string();
                }
                if let Some(arr) = model_month_costs.get(&k) {
                    let acc = &arr[i];
                    p.cost = acc.reported;
                    p.calculated_cost = acc.calculated;
                }
            });
            (k, v.to_vec())
        })
        .collect();
    s.model_hour_matrix = model_hour_map
        .into_iter()
        .map(|(k, mut v)| {
            v.iter_mut().enumerate().for_each(|(i, c)| {
                if c.hour == 0 && c.tokens == 0 && c.messages == 0 {
                    c.hour = i as u8;
                }
                if let Some(arr) = model_hour_costs.get(&k) {
                    c.cost = arr[i].reported + arr[i].calculated;
                }
            });
            (k, v.to_vec())
        })
        .collect();

    s.model_trend = {
        let mut all_days: BTreeSet<String> = BTreeSet::new();
        for days in model_trend_map.values() {
            for d in days.keys() {
                all_days.insert(d.clone());
            }
        }
        let all_days: Vec<String> = all_days.into_iter().collect();
        let last21: Vec<String> = all_days
            .into_iter()
            .rev()
            .take(21)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        let top_models: Vec<String> = s
            .model_summaries
            .iter()
            .take(8)
            .map(|m| m.model.clone())
            .collect();
        last21
            .into_iter()
            .map(|day| {
                let mut model_tokens: Vec<(String, u64)> = top_models
                    .iter()
                    .map(|m| {
                        (
                            m.clone(),
                            model_trend_map
                                .get(m)
                                .and_then(|d| d.get(&day).copied())
                                .unwrap_or(0),
                        )
                    })
                    .collect();
                let other: u64 = model_trend_map
                    .iter()
                    .filter(|(m, _)| !top_models.contains(m))
                    .map(|(_, d)| d.get(&day).copied().unwrap_or(0))
                    .sum();
                model_tokens.push(("другие".to_string(), other));
                ModelTrendPoint { day, model_tokens }
            })
            .collect()
    };

    s.total_cost = model_costs
        .values()
        .map(|acc| acc.reported + acc.calculated)
        .sum();
    s.speed_ses = g_speed.ses_tps();
    s.speed_max = g_speed.max_tps();
    s.favorite_model = s.models.first().map(|m| m.model.clone());
    s.favorite_project = project_map
        .iter()
        .max_by_key(|(_, c)| **c)
        .map(|(k, _)| k.clone());
    s.favorite_hour = hour_counts
        .iter()
        .enumerate()
        .max_by_key(|(_, c)| **c)
        .map(|(i, _)| i as u64);
    s.first_activity = first_ts;
    s.last_activity = last_ts;

    if let Some(last) = s
        .last_activity
        .as_ref()
        .and_then(|t| t.get(0..10).map(|s| s.to_string()))
    {
        let mut cur = last;
        let mut streak = 0u64;
        loop {
            if active_days.contains(&cur) {
                streak += 1;
                cur = prev_day(&cur);
            } else {
                break;
            }
        }
        s.streak = streak;
    }

    session_rows.sort_by(|a, b| b.last.cmp(&a.last));
    s.session_list = session_rows.into_iter().take(200).collect();
    s
}

fn top_n(map: HashMap<String, u64>, n: usize) -> Vec<(String, u64)> {
    let mut v: Vec<(String, u64)> = map.into_iter().collect();
    v.sort_by_key(|a| std::cmp::Reverse(a.1));
    v.truncate(n);
    v
}

fn prev_day(s: &str) -> String {
    let (y, m, d) = match parse_ymd(s) {
        Some(t) => t,
        None => return s.to_string(),
    };
    let (y, m, d) = if d > 1 {
        (y, m, d - 1)
    } else {
        let (ny, nm) = if m > 1 { (y, m - 1) } else { (y - 1, 12) };
        (ny, nm, days_in_month(ny, nm))
    };
    format!("{:04}-{:02}-{:02}", y, m, d)
}
fn parse_ymd(s: &str) -> Option<(i32, u32, u32)> {
    let p: Vec<&str> = s.split('-').collect();
    if p.len() != 3 {
        return None;
    }
    Some((p[0].parse().ok()?, p[1].parse().ok()?, p[2].parse().ok()?))
}
fn days_in_month(y: i32, m: u32) -> u32 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap(y) {
                29
            } else {
                28
            }
        }
        _ => 30,
    }
}
fn is_leap(y: i32) -> bool {
    (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn epoch_secs_parses_iso() {
        let ts = "2026-06-08T08:10:38.649Z";
        let secs = epoch_secs(ts).unwrap();
        // 2026-06-08 08:10:38 UTC
        assert!(secs > 1_777_000_000.0);
        // Проверяем миллисекунды.
        assert!((secs - secs.floor() - 0.649).abs() < 0.001);
    }

    #[test]
    fn speed_acc_computes_max() {
        let mut acc = SpeedAcc::default();
        acc.record(100.0, 50); // базовая точка
        acc.record(110.0, 80); // dur=10 → 8 t/s
        acc.record(115.0, 100); // dur=5 → 20 t/s (максимум)
        acc.record(115.5, 1000); // dur=0.5 < 1 → игнорируется для max
        assert!((acc.ses_tps() - 79.354_839).abs() < 0.001);
        assert!((acc.max_tps() - 20.0).abs() < 0.001);
    }

    #[test]
    fn speed_acc_zero_with_single_point() {
        let mut acc = SpeedAcc::default();
        acc.record(100.0, 50);
        assert_eq!(acc.ses_tps(), 0.0);
        assert_eq!(acc.max_tps(), 0.0);
    }

    #[test]
    fn dow_and_month_helpers() {
        let ts = "2026-06-08T08:10:38.649Z"; // понедельник
        assert_eq!(dow_of(ts), Some(1));
        assert_eq!(month_label(ts), "Июн");
        assert_eq!(ym_of(ts), "2026-06");

        let ts2 = "2026-06-07T00:00:00Z"; // воскресенье
        assert_eq!(dow_of(ts2), Some(0));
    }

    #[test]
    fn record_cost_prefers_reported_cost() {
        let mut acc = CostAcc::default();
        let usage = serde_json::json!({
            "input": 1000000u64,
            "output": 1000000u64,
            "cacheRead": 0,
            "cacheWrite": 0,
            "cost": { "total": 12.5 }
        });
        let prices = crate::settings::default_model_prices();
        record_cost(&mut acc, &usage, "openai/gpt-4o", &prices);
        assert!((acc.reported - 12.5).abs() < 0.001);
        assert_eq!(acc.calculated, 0.0);
    }

    #[test]
    fn record_cost_falls_back_to_calculated() {
        let mut acc = CostAcc::default();
        let usage = serde_json::json!({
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
        prices.insert("gpt-4o".into(), crate::settings::ModelPrice::default());
        assert!(price_for("openai/gpt-4o", &prices).is_some());
        assert!(price_for("unknown/weird", &prices).is_none());
    }
}
