// Сканер session-файлов pi (~/.pi/agent/sessions/**/*.jsonl) для статистики.
// Метрики — токены/сообщения/ходы/время/инструменты (не деньги: у пользователя подписки).

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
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

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct DayPoint {
    pub day: String,
    pub messages: u64,
    pub turns: u64,
    pub tokens: u64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub cost: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct ModelRow {
    pub model: String,
    pub sessions: u64,
    pub messages: u64,
    pub tokens: u64,
    pub cache_read: u64,
    pub input: u64,
    pub ses_tps: f64,
    pub max_tps: f64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub cost: f64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub calculated_cost: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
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
    #[serde(default, skip_serializing_if = "is_zero")]
    pub cost: f64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub calculated_cost: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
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
    #[serde(default, skip_serializing_if = "is_zero")]
    pub cost: f64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub calculated_cost: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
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
    #[serde(default, skip_serializing_if = "is_zero")]
    pub cost: f64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub calculated_cost: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct ModelHourCell {
    pub hour: u8,
    pub tokens: u64,
    pub messages: u64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub cost: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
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
    #[serde(default, skip_serializing_if = "is_zero")]
    pub total_cost: f64,
    #[serde(default, skip_serializing_if = "is_zero")]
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

pub(crate) fn sessions_dir() -> Option<PathBuf> {
    let home = std::env::var("USERPROFILE")
        .ok()
        .or_else(|| std::env::var("HOME").ok())?;
    Some(PathBuf::from(home).join(".pi/agent/sessions"))
}

fn day_of(ts: &str) -> String {
    ts.get(0..10).unwrap_or("").to_string()
}
fn hour_of(ts: &str) -> Option<u64> {
    // Бин-чек обязателен: значение далее индексирует [u64; 24] / [ModelHourCell; 24].
    // Повреждённый/вручную-отредактированный JSONL с "25" в поле часа иначе
    // вызывает panic в spawn_blocking, а unwrap_or_default() проглатывает её
    // молча — статистика тихо обнуляется. Поэтому отсекаем всё вне 0..23.
    let h: u64 = ts.get(11..13)?.parse().ok()?;
    (h < 24).then_some(h)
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
/// Толерантен к явному смещению часового пояса (±HH:MM): pi всегда пишет Z,
/// но ручная правка/другие источники могут дать локальное время — тогда
/// приводим к UTC, вычитая смещение, чтобы hour_counts/ses_tps не дрейфали.
fn epoch_secs(ts: &str) -> Option<f64> {
    let s = ts;
    let y: i32 = s.get(0..4)?.parse().ok()?;
    let mo: u32 = s.get(5..7)?.parse().ok()?;
    let d: u32 = s.get(8..10)?.parse().ok()?;
    let h: u32 = s.get(11..13)?.parse().ok()?;
    let mi: u32 = s.get(14..16)?.parse().ok()?;
    let se: u32 = s.get(17..19)?.parse().ok()?;
    let bytes = s.as_bytes();
    // Первый с индекса 19 символ-терминатор: 'Z' (UTC) или '+'/'-' (смещение).
    // Смещение может идти после миллисекунд ("...38.000+03:00"), поэтому ищем
    // терминатор сканированием, а не по фиксированному индексу.
    let (sep_idx, is_offset) = match bytes.get(19..).and_then(|t| {
        t.iter()
            .position(|b| *b == b'Z' || *b == b'+' || *b == b'-')
    }) {
        Some(p) => {
            let idx = 19 + p;
            (idx, bytes[idx] != b'Z')
        }
        None => (s.len(), false),
    };
    // Миллисекунды между '.' и терминатором (если точка стоит сразу после секунд).
    // Храним сразу как дробную часть секунды: "649" -> 0.649, "000649" -> 0.000649.
    let mut frac_secs: f64 = 0.0;
    if bytes.get(19) == Some(&b'.') {
        if let Some(ms_str) = s.get(20..sep_idx) {
            let len = ms_str.len();
            let frac: f64 = ms_str.parse().unwrap_or(0.0);
            frac_secs = if len > 0 {
                frac / 10f64.powi(len as i32)
            } else {
                0.0
            };
        }
    }
    let offset_secs: i64 = if is_offset {
        let sign = if bytes[sep_idx] == b'+' { 1i64 } else { -1i64 };
        let oh: i64 = s
            .get(sep_idx + 1..sep_idx + 3)
            .and_then(|x| x.parse::<i64>().ok())
            .unwrap_or(0);
        let om: i64 = s
            .get(sep_idx + 4..sep_idx + 6)
            .and_then(|x| x.parse::<i64>().ok())
            .unwrap_or(0);
        sign * (oh * 3600 + om * 60)
    } else {
        0
    };
    let days = days_from_civil(y, mo, d);
    Some(
        days as f64 * 86400.0 + h as f64 * 3600.0 + mi as f64 * 60.0 + se as f64 + frac_secs
            - offset_secs as f64,
    )
}

/// Накопитель для стоимости: присланная моделью + расчётная по прайсу.
#[derive(Default, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct CostAcc {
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
#[derive(Default, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct SpeedAcc {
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
    collect_files_depth(dir, out, 0);
}

const MAX_SCAN_DEPTH: usize = 16;

fn collect_files_depth(dir: &Path, out: &mut Vec<PathBuf>, depth: usize) {
    // Глубина ограничивает рекурсию, а symlink_metadata — чтение метаданных
    // самого входа, а не его цели. Символические ссылки на каталоги (в т.ч.
    // образующие петлю) не обходятся: они учитываются как файлы и не
    // проваливаются вниз. Так symlink-петля в ~/.pi/agent/sessions не вызывает
    // переполнение стека в spawn_blocking.
    if depth > MAX_SCAN_DEPTH {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let p = entry.path();
        let meta = match std::fs::symlink_metadata(&p) {
            Ok(m) => m,
            Err(_) => continue,
        };
        let ft = meta.file_type();
        if ft.is_symlink() {
            // Не следуем символическим ссылкам — петли и внешние каталоги
            // не должны раздувать/зацикливать сканер. Файл-симлинк на .jsonl
            // тоже игнорируем ради простоты и предсказуемости.
            continue;
        }
        if ft.is_dir() {
            collect_files_depth(&p, out, depth + 1);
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

/// Накопитель per-model агрегатов. Раньше scan_dir держал ~16 параллельных
/// `HashMap<String, [T; N]>`/`HashMap<String, X>` и на каждое сообщение делал
/// отдельный `.entry(model).or_default()` по каждому из них. Теперь всё
/// колируется в одну структуру под одним ключом модели — один lookup на
/// сообщение, карта одна вместо шестнадцати (Fowler: «Long Method» /
/// «Primitive Obsession» → извлечь аккумулятор).
#[derive(Default, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct ModelAccum {
    /// Список моделей (s.models, ModelRow).
    row: ModelRow,
    /// Сводка по модели (s.model_summaries).
    summary: ModelSummary,
    /// По дням недели (s.model_by_weekday).
    dow: [ModelPeriodRow; 7],
    /// По месяцам (s.model_by_month).
    month: [ModelPeriodRow; 12],
    /// Уникальные session-файлы на (модель, день недели) — колонка «Сессий».
    dow_sessions: [BTreeSet<String>; 7],
    /// Уникальные session-файлы на (модель, месяц).
    month_sessions: [BTreeSet<String>; 12],
    /// По часам (s.model_hour_matrix).
    hour: [ModelHourCell; 24],
    /// Тренд по дням (s.model_trend).
    trend: HashMap<String, u64>,
    /// Первая/последняя метка модели (summary.first_used/last_used).
    first_ts: Option<String>,
    last_ts: Option<String>,
    /// Скорость модели.
    speed: SpeedAcc,
    /// Стоимость модели (reported + calculated).
    costs: CostAcc,
    /// Стоимость по дням недели/месяцам/часам.
    dow_costs: [CostAcc; 7],
    month_costs: [CostAcc; 12],
    hour_costs: [CostAcc; 24],
}

const DOW_NAMES: [&str; 7] = ["Вс", "Пн", "Вт", "Ср", "Чт", "Пт", "Суб"];
const MONTH_NAMES: [&str; 12] = [
    "Янв", "Фев", "Мар", "Апр", "Май", "Июн", "Июл", "Авг", "Сен", "Окт", "Ноя", "Дек",
];

/// Скан с накопительным журналом. Каждая живая сессия пересканируется и
/// ЗАМЕНЯЕТ свою запись в журнале (ключ — id сессии), а итог собирается из
/// журнала целиком. Поэтому вклад удалённых файлов сохраняется, а повторный
/// скан и продолжение сессии не удваивают суммы.
/// `ledger_path = None` — без журнала (только живые файлы).
pub fn scan_with_ledger(
    base: &Path,
    show_cost: bool,
    prices: &HashMap<String, crate::settings::ModelPrice>,
    ledger_path: Option<&Path>,
) -> Stats {
    let Some(lp) = ledger_path else {
        return scan_dir(base, show_cost, prices);
    };
    let mut files = Vec::new();
    collect_files(base, &mut files);
    let scanned_sessions = files.len() as u64;

    let mut ledger = crate::stats_ledger::load_from(lp);
    let loaded = ledger.clone();
    let mut errors = 0u64;
    for f in &files {
        let mut one = Agg::default();
        scan_files(
            std::slice::from_ref(f),
            show_cost,
            prices,
            &mut one,
            &mut errors,
        );
        // insert, а не push: повторный скан той же сессии заменяет её вклад.
        ledger.insert(session_id(f), one);
    }
    // Перезапись на диск — только если содержимое изменилось: скан без
    // изменений иначе писал бы журнал каждые 5 минут вместе с пересчётом.
    if ledger != loaded {
        crate::stats_ledger::save_to(&ledger, lp);
    }

    let mut total = Agg::default();
    for entry in ledger.into_values() {
        merge(&mut total, entry);
    }
    if !show_cost {
        // Журнал может хранить стоимость, накопленную при включённой опции.
        // При выключенной cost-поля в /stats не должны появляться.
        zero_costs(&mut total);
    }
    let mut s = finalize(total);
    s.scanned_sessions = scanned_sessions;
    s.errors = errors;
    s
}

/// Дешёвая подпись каталога сессий (только stat, без чтения файлов):
/// `count:size:max_mtime`. Используется хабом, чтобы не перечитывать сотни
/// JSONL, если с прошлого пересчёта ничего не изменилось.
pub fn dir_signature() -> String {
    let mut files = Vec::new();
    let Some(base) = sessions_dir() else {
        return "0:0:0".to_string();
    };
    collect_files(&base, &mut files);
    let mut size: u64 = 0;
    let mut max_mtime: i64 = 0;
    let mut count: u64 = 0;
    for f in &files {
        if let Ok(md) = std::fs::metadata(f) {
            count += 1;
            size += md.len();
            if let Ok(m) = md.modified() {
                if let Ok(d) = m.duration_since(std::time::UNIX_EPOCH) {
                    let s = d.as_secs() as i64;
                    if s > max_mtime {
                        max_mtime = s;
                    }
                }
            }
        }
    }
    format!("{count}:{size}:{max_mtime}")
}

/// Текущая дата в UTC как "YYYY-MM-DD" — для метрик «сегодня». Все метки
/// времени в session-файлах хранятся в UTC (Z), поэтому «сегодня» тоже в UTC,
/// чтобы совпадать с ключами day_map.
fn utc_today() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    civil_from_days(secs / 86400)
}

/// Обратное преобразование дней от эпохи -> гражданская дата (Хиннант).
fn civil_from_days(days: i64) -> String {
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{:04}-{:02}-{:02}", y, m, d)
}

/// Все накопители одного скана. Вынесены из `scan_dir` в отдельный тип,
/// чтобы: (1) одну сессию можно было отсканировать в свежий Agg и положить
/// записью в журнал статистики; (2) итог собирался как сумма журнальных
/// записей (`merge` + `finalize`). Логика подсчёта не менялась.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Agg {
    pub(crate) sessions: u64,
    pub(crate) messages: u64,
    pub(crate) turns: u64,
    pub(crate) tokens: Tokens,
    pub(crate) day_map: HashMap<String, DayPoint>,
    pub(crate) hour_counts: [u64; 24],
    pub(crate) tool_map: HashMap<String, u64>,
    pub(crate) prog_map: HashMap<String, u64>,
    pub(crate) file_map: HashMap<String, u64>,
    pub(crate) project_map: HashMap<String, u64>,
    pub(crate) active_days: BTreeSet<String>,
    pub(crate) first_ts: Option<String>,
    pub(crate) last_ts: Option<String>,
    pub(crate) session_rows: Vec<SessionRow>,
    pub(crate) models: HashMap<String, ModelAccum>,
    pub(crate) g_speed: SpeedAcc,
    pub(crate) day_costs: HashMap<String, CostAcc>,
    pub(crate) hour_costs: [CostAcc; 24],
    pub(crate) session_costs: HashMap<String, CostAcc>,
}

/// Ключ записи журнала: UUID из имени файла `<timestamp>_<uuid>.jsonl`.
/// Ключ не зависит от каталога, поэтому перенос файла не создаёт вторую
/// запись и не удваивает вклад сессии. Всё, что не похоже на UUID,
/// ключуется полным путём.
pub fn session_id(path: &Path) -> String {
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    let id = stem.rsplit_once('_').map(|(_, u)| u).unwrap_or("");
    if is_uuid(id) {
        return id.to_string();
    }
    path.to_string_lossy().to_string()
}

/// Форма UUID (8-4-4-4-12 из hex) — версия/вариант не проверяются.
fn is_uuid(s: &str) -> bool {
    s.len() == 36
        && s.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        })
}

/// Тело цикла `scan_dir` по файлам: наполняет `agg`, ошибки чтения считает в
/// `errors`. Подсчёт не менялся — поля берутся деструктуризацией, чтобы тело
/// осталось прежним.
pub fn scan_files(
    files: &[PathBuf],
    show_cost: bool,
    prices: &HashMap<String, crate::settings::ModelPrice>,
    agg: &mut Agg,
    errors: &mut u64,
) {
    let Agg {
        sessions,
        messages,
        turns,
        tokens,
        day_map,
        hour_counts,
        tool_map,
        prog_map,
        file_map,
        project_map,
        active_days,
        first_ts,
        last_ts,
        session_rows,
        models,
        g_speed,
        day_costs,
        hour_costs,
        session_costs,
    } = agg;

    for f in files {
        // Стримим файл построчно через BufReader вместо read_to_string: длинные
        // сессии (сотни MB) не загружаются в память целиком — пик потребления
        // снижается до размера одной строки.
        let file = match std::fs::File::open(f) {
            Ok(fl) => fl,
            Err(_) => {
                *errors += 1;
                continue;
            }
        };
        use std::io::BufRead;
        let txt = std::io::BufReader::new(file);
        let mut row = SessionRow {
            file: f.to_string_lossy().to_string(),
            ..Default::default()
        };
        let mut models_in_session: BTreeSet<String> = BTreeSet::new();
        let mut name = String::new();
        let mut sess_speed = SpeedAcc::default();

        for line in txt.lines() {
            // BufReader::lines() отдаёт io::Result<String> (а не &str, как у
            // str::lines()): раскрываем Result, битую строку пропускаем.
            let line = match line {
                Ok(l) => l,
                Err(_) => continue,
            };
            if line.trim().is_empty() {
                continue;
            }
            let v: Value = match serde_json::from_str(&line) {
                Ok(v) => v,
                Err(_) => {
                    *errors += 1;
                    continue;
                }
            };
            match v.get("type").and_then(|t| t.as_str()) {
                Some("session") => {
                    *sessions += 1;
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
                    bump_max(&mut *first_ts, &row.started, false);
                    bump_max(&mut *last_ts, &row.started, true);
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
                        bump_max(&mut *first_ts, ts, false);
                        bump_max(&mut *last_ts, ts, true);
                        if row.last.is_empty() || ts > row.last.as_str() {
                            row.last = ts.to_string();
                        }
                    }
                    *messages += 1;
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
                        *turns += 1;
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
                            tokens.input += inp;
                            tokens.output += out;
                            tokens.cache_read += cr;
                            tokens.cache_write += cw;
                            tokens.total += tot;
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
                                let is_first_for_model =
                                    !models_in_session.iter().any(|x| x == model);
                                if is_first_for_model {
                                    models_in_session.insert(model.to_string());
                                }
                                // Один lookup модели на сообщение — раньше было
                                // ~16 отдельных .entry(model).or_default() по картам.
                                let ma = models.entry(model.to_string()).or_default();
                                ma.row.model = model.to_string();
                                ma.row.messages += 1;
                                ma.row.tokens += tot;
                                ma.row.cache_read += cr;
                                ma.row.input += inp;
                                if is_first_for_model {
                                    ma.row.sessions += 1;
                                }
                                if let Some(t) = epoch_secs(ts) {
                                    ma.speed.record(t, out);
                                }

                                // Сводка по модели.
                                ma.summary.model = model.to_string();
                                if is_first_for_model {
                                    ma.summary.sessions += 1;
                                }
                                ma.summary.messages += 1;
                                ma.summary.turns += 1;
                                ma.summary.tokens += tot;
                                ma.summary.input += inp;
                                ma.summary.output += out;
                                ma.summary.cache_read += cr;
                                ma.summary.cache_write += cw;
                                bump_max(&mut ma.first_ts, ts, false);
                                bump_max(&mut ma.last_ts, ts, true);

                                // Стоимость: общая + per-model/дни/часы/периоды.
                                // Накопление только при show_cost=true; иначе
                                // cost-поля остаются 0 и не сериализуются.
                                if show_cost {
                                    record_cost(&mut ma.costs, u, model, prices);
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
                                }

                                if let Some(dow) = dow_of(ts) {
                                    let p = &mut ma.dow[dow as usize];
                                    p.period = DOW_NAMES[dow as usize].to_string();
                                    p.messages += 1;
                                    p.turns += 1;
                                    p.tokens += tot;
                                    p.input += inp;
                                    p.output += out;
                                    p.cache_read += cr;
                                    p.cache_write += cw;
                                    // Уникальные сессии на (модель, день недели).
                                    ma.dow_sessions[dow as usize].insert(row.file.clone());
                                    if show_cost {
                                        record_cost(
                                            &mut ma.dow_costs[dow as usize],
                                            u,
                                            model,
                                            prices,
                                        );
                                    }
                                }

                                // Месяц далее индексирует [ModelPeriodRow; 12] и массив
                                // названий [..12], поэтому отсекаем вне 1..=12 — иначе
                                // OOB-panic в spawn_blocking ("13" → 12 → arr[12]).
                                let mo = ts
                                    .get(5..7)
                                    .and_then(|x| x.parse::<u32>().ok())
                                    .filter(|m| (1..=12).contains(m))
                                    .unwrap_or(1)
                                    .saturating_sub(1)
                                    as usize;
                                {
                                    let p = &mut ma.month[mo];
                                    p.period = MONTH_NAMES[mo].to_string();
                                    p.messages += 1;
                                    p.turns += 1;
                                    p.tokens += tot;
                                    p.input += inp;
                                    p.output += out;
                                    p.cache_read += cr;
                                    p.cache_write += cw;
                                    // Уникальные сессии на (модель, месяц).
                                    ma.month_sessions[mo].insert(row.file.clone());
                                    if show_cost {
                                        record_cost(&mut ma.month_costs[mo], u, model, prices);
                                    }
                                }

                                if let Some(h) = hour_of(ts) {
                                    let c = &mut ma.hour[h as usize];
                                    c.hour = h as u8;
                                    c.messages += 1;
                                    c.tokens += tot;
                                    if show_cost {
                                        record_cost(
                                            &mut ma.hour_costs[h as usize],
                                            u,
                                            model,
                                            prices,
                                        );
                                    }
                                }

                                let d = day_of(ts);
                                if !d.is_empty() {
                                    *ma.trend.entry(d).or_insert(0) += tot;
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
}

/// Хвост прежнего `scan_dir`: свернуть накопители в готовый `Stats`
/// (сортировки, средние, любимые день/час, streak, матрицы по периодам).
/// `scanned_sessions`/`errors` сюда не входят — их проставляет вызывающий.
#[allow(clippy::field_reassign_with_default)]
pub fn finalize(agg: Agg) -> Stats {
    let Agg {
        sessions,
        messages,
        turns,
        tokens,
        day_map,
        hour_counts,
        tool_map,
        prog_map,
        file_map,
        project_map,
        active_days,
        first_ts,
        last_ts,
        mut session_rows,
        models,
        g_speed,
        day_costs,
        ..
    } = agg;
    let mut s = Stats {
        sessions,
        messages,
        turns,
        tokens,
        ..Default::default()
    };

    // «Сегодня» — реальная текущая UTC-дата (все метки в сессиях в UTC).
    // Если сегодня активности не было — метрики честно нулевые, а не
    // показывают вчерашний день как «сегодня».
    let today = utc_today();
    if let Some(dp) = day_map.get(&today) {
        s.today_messages = dp.messages;
        s.today_turns = dp.turns;
        s.today_tokens = dp.tokens;
    }
    if let Some(acc) = day_costs.get(&today) {
        s.today_cost = acc.reported + acc.calculated;
    }
    // Сессия считается «сегодняшней», если у неё была активность сегодня
    // (по последней метке), а не просто начата сегодня.
    s.today_sessions = session_rows
        .iter()
        .filter(|r| r.last.get(0..10) == Some(today.as_str()))
        .count() as u64;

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

    // Собираем per-model аккумуляторы в один вектор — дальше все срезы
    // (models/summaries/period-таблицы/trend/cost) строятся из него.
    let mut accums: Vec<(String, ModelAccum)> = models.into_iter().collect();

    // Сборка результата из единого ModelAccum. Раньше каждая секция лазила
    // в свою отдельную карту (model_map/model_speed/model_costs/...).
    s.models = {
        let mut m: Vec<ModelRow> = accums
            .iter_mut()
            .map(|(_, ma)| {
                let mut r = std::mem::take(&mut ma.row);
                r.ses_tps = ma.speed.ses_tps();
                r.max_tps = ma.speed.max_tps();
                r.cost = ma.costs.reported;
                r.calculated_cost = ma.costs.calculated;
                r
            })
            .collect();
        m.sort_by_key(|r| std::cmp::Reverse(r.tokens));
        m
    };

    s.model_summaries = {
        let mut v: Vec<ModelSummary> = accums
            .iter_mut()
            .map(|(_, ma)| {
                let mut sm = std::mem::take(&mut ma.summary);
                sm.avg_turn_tokens = sm.tokens.checked_div(sm.turns).unwrap_or(0);
                sm.avg_session_tokens = sm.tokens.checked_div(sm.sessions).unwrap_or(0);
                sm.ses_tps = ma.speed.ses_tps();
                sm.max_tps = ma.speed.max_tps();
                sm.cost = ma.costs.reported;
                sm.calculated_cost = ma.costs.calculated;
                if sm.tokens > 0 {
                    sm.pct_input = ((sm.input as f64 / sm.tokens as f64) * 100.0) as u8;
                    sm.pct_output = ((sm.output as f64 / sm.tokens as f64) * 100.0) as u8;
                    sm.pct_cache = (((sm.cache_read + sm.cache_write) as f64 / sm.tokens as f64)
                        * 100.0) as u8;
                }
                // favorite только при наличии данных — иначе None (семантика
                // «ключа нет в карте», сохранённая из исходной реализации).
                sm.favorite_day_of_week = if ma.dow.iter().any(|p| p.messages > 0) {
                    ma.dow
                        .iter()
                        .enumerate()
                        .max_by_key(|(_, p)| p.messages)
                        .map(|(i, _)| DOW_NAMES[i].to_string())
                } else {
                    None
                };
                sm.favorite_hour = if ma.hour.iter().any(|c| c.messages > 0) {
                    ma.hour
                        .iter()
                        .enumerate()
                        .max_by_key(|(_, c)| c.messages)
                        .map(|(i, _)| i as u8)
                } else {
                    None
                };
                sm.first_used = ma.first_ts.take();
                sm.last_used = ma.last_ts.take();
                sm
            })
            .collect();
        v.sort_by_key(|r| std::cmp::Reverse(r.tokens));
        v
    };

    // Период-таблицы: только модели, у которых есть данные по этому срезу
    // (сохраняем «отсутствие ключа» — см. scan_dir_model_absence_semantics).
    s.model_by_weekday = accums
        .iter()
        .filter(|(_, ma)| ma.dow.iter().any(|p| p.messages > 0))
        .map(|(k, ma)| {
            let mut v = ma.dow.clone();
            v.iter_mut().enumerate().for_each(|(i, p)| {
                if p.period.is_empty() {
                    p.period = DOW_NAMES[i].to_string();
                }
                p.sessions = ma.dow_sessions[i].len() as u64;
                p.cost = ma.dow_costs[i].reported;
                p.calculated_cost = ma.dow_costs[i].calculated;
            });
            (k.clone(), v.to_vec())
        })
        .collect();
    s.model_by_month = accums
        .iter()
        .map(|(k, ma)| {
            let mut v = ma.month.clone();
            v.iter_mut().enumerate().for_each(|(i, p)| {
                if p.period.is_empty() {
                    p.period = MONTH_NAMES[i].to_string();
                }
                p.sessions = ma.month_sessions[i].len() as u64;
                p.cost = ma.month_costs[i].reported;
                p.calculated_cost = ma.month_costs[i].calculated;
            });
            (k.clone(), v.to_vec())
        })
        .collect();
    s.model_hour_matrix = accums
        .iter()
        .filter(|(_, ma)| ma.hour.iter().any(|c| c.messages > 0))
        .map(|(k, ma)| {
            let mut v = ma.hour.clone();
            v.iter_mut().enumerate().for_each(|(i, c)| {
                if c.hour == 0 && c.tokens == 0 && c.messages == 0 {
                    c.hour = i as u8;
                }
                c.cost = ma.hour_costs[i].reported + ma.hour_costs[i].calculated;
            });
            (k.clone(), v.to_vec())
        })
        .collect();

    s.model_trend = {
        let mut all_days: BTreeSet<String> = BTreeSet::new();
        for (_, ma) in accums.iter() {
            for d in ma.trend.keys() {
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
                            accums
                                .iter()
                                .find(|(k, _)| k == m)
                                .and_then(|(_, ma)| ma.trend.get(&day).copied())
                                .unwrap_or(0),
                        )
                    })
                    .collect();
                let other: u64 = accums
                    .iter()
                    .filter(|(m, _)| !top_models.contains(m))
                    .map(|(_, ma)| ma.trend.get(&day).copied().unwrap_or(0))
                    .sum();
                model_tokens.push(("другие".to_string(), other));
                ModelTrendPoint { day, model_tokens }
            })
            .collect()
    };

    s.total_cost = accums
        .iter()
        .map(|(_, ma)| ma.costs.reported + ma.costs.calculated)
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

/// Полный скан каталога без журнала. Сигнатура и смысл прежние (на них
/// опираются тесты scan_dir*).
pub fn scan_dir(
    base: &Path,
    show_cost: bool,
    prices: &HashMap<String, crate::settings::ModelPrice>,
) -> Stats {
    let mut files = Vec::new();
    collect_files(base, &mut files);
    let mut agg = Agg::default();
    let mut errors = 0u64;
    scan_files(&files, show_cost, prices, &mut agg, &mut errors);
    let mut s = finalize(agg);
    s.scanned_sessions = files.len() as u64;
    s.errors = errors;
    s
}

/// Сложить вклад одной сессии (`from`) в общий накопитель (`into`): счётчики
/// складываются, карты и множества объединяются, first/last — min/max.
pub fn merge(into: &mut Agg, from: Agg) {
    into.sessions += from.sessions;
    into.messages += from.messages;
    into.turns += from.turns;
    into.tokens.input += from.tokens.input;
    into.tokens.output += from.tokens.output;
    into.tokens.cache_read += from.tokens.cache_read;
    into.tokens.cache_write += from.tokens.cache_write;
    into.tokens.total += from.tokens.total;

    for (i, c) in from.hour_counts.iter().enumerate() {
        into.hour_counts[i] += c;
    }
    for (k, v) in from.day_map {
        let e = into.day_map.entry(k).or_default();
        e.messages += v.messages;
        e.turns += v.turns;
        e.tokens += v.tokens;
        e.cost += v.cost;
        if e.day.is_empty() {
            e.day = v.day;
        }
    }
    add_counts(&mut into.tool_map, from.tool_map);
    add_counts(&mut into.prog_map, from.prog_map);
    add_counts(&mut into.file_map, from.file_map);
    add_counts(&mut into.project_map, from.project_map);
    into.active_days.extend(from.active_days);
    merge_ts(&mut into.first_ts, from.first_ts, false);
    merge_ts(&mut into.last_ts, from.last_ts, true);
    into.session_rows.extend(from.session_rows);
    for (model, ma) in from.models {
        merge_model(into.models.entry(model).or_default(), ma);
    }
    merge_speed(&mut into.g_speed, from.g_speed);
    for (day, c) in from.day_costs {
        add_cost(into.day_costs.entry(day).or_default(), c);
    }
    for (i, c) in from.hour_costs.into_iter().enumerate() {
        add_cost(&mut into.hour_costs[i], c);
    }
    for (file, c) in from.session_costs {
        add_cost(into.session_costs.entry(file).or_default(), c);
    }
}

fn add_counts(into: &mut HashMap<String, u64>, from: HashMap<String, u64>) {
    for (k, v) in from {
        *into.entry(k).or_insert(0) += v;
    }
}

fn add_cost(into: &mut CostAcc, from: CostAcc) {
    into.reported += from.reported;
    into.calculated += from.calculated;
}

/// Ранняя метка — минимум, поздняя — максимум (сравнение строк в формате,
/// который уже используется в scan_files).
fn merge_ts(into: &mut Option<String>, from: Option<String>, is_max: bool) {
    if let Some(t) = from {
        bump_max(into, &t, is_max);
    }
}

/// Склейка накопителей скорости: интервал — от самого раннего первого
/// касания до самого позднего последнего, токены — сумма, max — максимум.
fn merge_speed(into: &mut SpeedAcc, from: SpeedAcc) {
    into.first = match (into.first, from.first) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    };
    into.last = match (into.last, from.last) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (a, b) => a.or(b),
    };
    into.prev = into.last;
    into.total_tokens += from.total_tokens;
    into.max_tps = into.max_tps.max(from.max_tps);
}

fn merge_model(into: &mut ModelAccum, from: ModelAccum) {
    // Имя модели — ключ карты, но в самих записях оно тоже должно быть
    // заполнено: finalize отдаёт его в JSON как есть.
    if into.row.model.is_empty() {
        into.row.model = from.row.model.clone();
    }
    if into.summary.model.is_empty() {
        into.summary.model = from.summary.model.clone();
    }
    into.row.sessions += from.row.sessions;
    into.row.messages += from.row.messages;
    into.row.tokens += from.row.tokens;
    into.row.cache_read += from.row.cache_read;
    into.row.input += from.row.input;

    into.summary.sessions += from.summary.sessions;
    into.summary.messages += from.summary.messages;
    into.summary.turns += from.summary.turns;
    into.summary.tokens += from.summary.tokens;
    into.summary.input += from.summary.input;
    into.summary.output += from.summary.output;
    into.summary.cache_read += from.summary.cache_read;
    into.summary.cache_write += from.summary.cache_write;
    merge_ts(&mut into.first_ts, from.first_ts, false);
    merge_ts(&mut into.last_ts, from.last_ts, true);
    merge_speed(&mut into.speed, from.speed);
    add_cost(&mut into.costs, from.costs);

    for i in 0..7 {
        add_period(&mut into.dow[i], &from.dow[i]);
        add_cost(&mut into.dow_costs[i], from.dow_costs[i].clone());
        into.dow_sessions[i].extend(from.dow_sessions[i].iter().cloned());
    }
    for i in 0..12 {
        add_period(&mut into.month[i], &from.month[i]);
        add_cost(&mut into.month_costs[i], from.month_costs[i].clone());
        into.month_sessions[i].extend(from.month_sessions[i].iter().cloned());
    }
    for i in 0..24 {
        into.hour[i].messages += from.hour[i].messages;
        into.hour[i].tokens += from.hour[i].tokens;
        // Поле hour в ячейке проставляет scan_files; при склейке достаточно
        // максимума (ячейка с данными всегда хранит свой индекс).
        into.hour[i].hour = into.hour[i].hour.max(from.hour[i].hour);
        add_cost(&mut into.hour_costs[i], from.hour_costs[i].clone());
    }
    for (day, tokens) in from.trend {
        *into.trend.entry(day).or_insert(0) += tokens;
    }
}

/// Сложить счётчики строки периода (сессии считаются по множествам файлов
/// в merge_model, cost — отдельными накопителями).
fn add_period(into: &mut ModelPeriodRow, from: &ModelPeriodRow) {
    into.messages += from.messages;
    into.turns += from.turns;
    into.tokens += from.tokens;
    into.input += from.input;
    into.output += from.output;
    into.cache_read += from.cache_read;
    into.cache_write += from.cache_write;
    if into.period.is_empty() {
        into.period = from.period.clone();
    }
}

/// Обнулить стоимостные накопители агрегата (для show_cost=false: журнал
/// мог сохранить стоимость с прошлого скана с включённой опцией).
fn zero_costs(agg: &mut Agg) {
    agg.day_costs.clear();
    agg.hour_costs = Default::default();
    agg.session_costs.clear();
    for dp in agg.day_map.values_mut() {
        dp.cost = 0.0;
    }
    for r in agg.session_rows.iter_mut() {
        r.cost = 0.0;
        r.calculated_cost = 0.0;
    }
    for ma in agg.models.values_mut() {
        ma.costs = CostAcc::default();
        ma.dow_costs = Default::default();
        ma.month_costs = Default::default();
        ma.hour_costs = Default::default();
        ma.row.cost = 0.0;
        ma.row.calculated_cost = 0.0;
        ma.summary.cost = 0.0;
        ma.summary.calculated_cost = 0.0;
    }
}

fn top_n(map: HashMap<String, u64>, n: usize) -> Vec<(String, u64)> {
    let mut v: Vec<(String, u64)> = map.into_iter().collect();
    v.sort_by_key(|(_, v)| std::cmp::Reverse(*v));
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
    fn epoch_secs_handles_explicit_offset() {
        // Одно и то же мгновение в UTC и в +03:00 должно дать равные epoch.
        let utc = epoch_secs("2026-06-08T08:10:38.000Z").unwrap();
        let plus3 = epoch_secs("2026-06-08T11:10:38.000+03:00").unwrap();
        assert!((utc - plus3).abs() < 0.001, "utc={utc} plus3={plus3}");
        // Отрицательное смещение тоже приводится к UTC.
        let minus5 = epoch_secs("2026-06-08T03:10:38.000-05:00").unwrap();
        assert!((utc - minus5).abs() < 0.001, "utc={utc} minus5={minus5}");
    }

    #[test]
    fn epoch_secs_never_panics_on_garbage() {
        // Произвольные/битые строки не должны паниковать — только вернуть
        // None или корректное значение. Границы и мусор.
        let cases = [
            "",
            "garbage",
            "2026",
            "2026-13-45T25:61:99",
            "2026-06-08T08:10:38",
            "2026-06-08T08:10:38Z",
            "2026-06-08T08:10:38.5Z",
            "2026-06-08T08:10:38.1234567+00:00",
            "2026-06-08T08:10:38.000-23:59",
            "abcd-ef-ghTij:kl:mn.opqZ",
            "9999-12-31T23:59:59.999Z",
        ];
        for c in cases {
            let _ = epoch_secs(c); // не паникует
        }
        // Корректная метка с microseconds дробью парсится как 0.000649 с.
        let s = epoch_secs("2026-06-08T08:10:38.000649Z").unwrap();
        assert!((s - s.floor() - 0.000649).abs() < 1e-6, "s={s}");
    }

    #[test]
    fn scan_dir_survives_random_binary() {
        // Полностью бинарный мусор в .jsonl не должен ронять scan_dir.
        let dir = std::env::temp_dir().join(format!("pitray-bin-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("noise.jsonl");
        let mut bytes = vec![0u8; 4096];
        // псевдослучайный паттерн без внешних зависимостей
        for (i, b) in bytes.iter_mut().enumerate() {
            *b = (((i as u64) * 2654435761u64) >> 16) as u8;
        }
        bytes.extend(&[
            0x0a, 0x0a, 0x7b, 0x6e, 0x6f, 0x74, 0x20, 0x6a, 0x73, 0x6f, 0x6e, 0x7d, 0x0a, 0xff,
            0xfe, 0xfd, 0x0a,
        ]);
        std::fs::write(&f, &bytes).unwrap();
        let s = scan_dir(&dir, false, &crate::settings::default_model_prices());
        // Хотя бы не упало; ошибки учтены.
        assert!(s.scanned_sessions >= 1);
        let _ = std::fs::remove_dir_all(&dir);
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
    fn collect_files_respects_depth_cap() {
        // Глубокая nesting-петля (без symlink) тоже обрезается: файл глубже
        // MAX_SCAN_DEPTH не должен попасть в выборку, иначе рекурсия по
        // настоящей symlink-петле переполнила бы стек.
        let root = std::env::temp_dir().join(format!("pitray-depth-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let mut cur = root.clone();
        for _ in 0..(MAX_SCAN_DEPTH + 6) {
            cur = cur.join("d");
        }
        std::fs::create_dir_all(&cur).unwrap();
        // Кладём jsonl НА cap-глубине (должен попасть), а глубокий — нет.
        std::fs::write(cur.join("deep.jsonl"), "{}").unwrap();
        let mut out = Vec::new();
        collect_files(&root, &mut out);
        // deep.jsonl находится на глубине > MAX_SCAN_DEPTH → не собран.
        assert!(
            out.iter().all(|p| !p.ends_with("deep.jsonl")),
            "deep.jsonl не должен собираться за пределами лимита: {out:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn dow_helper() {
        let ts = "2026-06-08T08:10:38.649Z"; // понедельник
        assert_eq!(dow_of(ts), Some(1));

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

    #[test]
    fn scan_dir_parses_fixture_and_respects_show_cost() {
        use std::io::Write;
        let dir = std::env::temp_dir().join(format!("pitray-stats-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("s1.jsonl");
        let mut fh = std::fs::File::create(&f).unwrap();
        fh.write_all(b"{\"type\":\"session\",\"cwd\":\"C:/proj\",\"timestamp\":\"2026-07-09T10:00:00.000Z\"}\n").unwrap();
        fh.write_all(b"{\"type\":\"session_info\",\"name\":\"test\"}\n")
            .unwrap();
        fh.write_all(b"{\"type\":\"message\",\"timestamp\":\"2026-07-09T10:01:00.000Z\",\"message\":{\"role\":\"assistant\",\"model\":\"openai/gpt-4o\",\"usage\":{\"input\":1000,\"output\":500,\"cacheRead\":0,\"cacheWrite\":0,\"totalTokens\":1500,\"cost\":{\"total\":0.05}},\"content\":[]}}\n").unwrap();
        drop(fh);

        let prices = crate::settings::default_model_prices();
        let s = scan_dir(&dir, true, &prices);
        assert_eq!(s.sessions, 1);
        assert_eq!(s.messages, 1);
        assert_eq!(s.turns, 1);
        assert_eq!(s.tokens.total, 1500);
        assert_eq!(s.models.len(), 1);
        assert_eq!(s.models[0].model, "openai/gpt-4o");
        assert!((s.total_cost - 0.05).abs() < 1e-6);
        assert_eq!(s.session_list.len(), 1);
        assert_eq!(s.session_list[0].name, "test");

        // show_cost=false: cost-поля не считаются и не сериализуются.
        let s2 = scan_dir(&dir, false, &prices);
        assert_eq!(s2.total_cost, 0.0);
        let json = serde_json::to_string(&s2).unwrap();
        assert!(!json.contains("total_cost"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn period_tables_count_sessions() {
        // Колонка «Сессий» в weekday/month-таблицах раньше всегда была 0:
        // p.sessions никогда не инкрементировался. Теперь считаем уникальные
        // session-файлы на (модель, период).
        use std::io::Write;
        let dir = std::env::temp_dir().join(format!("pitray-period-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        // Две сессии, обе с моделью gpt-4o, в разные дни недели.
        let f1 = dir.join("s1.jsonl");
        let mut h = std::fs::File::create(&f1).unwrap();
        // 2026-07-06 — понедельник
        h.write_all(
            b"{\"type\":\"session\",\"cwd\":\"C:/a\",\"timestamp\":\"2026-07-06T10:00:00.000Z\"}\n",
        )
        .unwrap();
        h.write_all(b"{\"type\":\"message\",\"timestamp\":\"2026-07-06T10:01:00.000Z\",\"message\":{\"role\":\"assistant\",\"model\":\"openai/gpt-4o\",\"usage\":{\"input\":10,\"output\":10,\"totalTokens\":20},\"content\":[]}}\n").unwrap();
        drop(h);
        let f2 = dir.join("s2.jsonl");
        let mut h = std::fs::File::create(&f2).unwrap();
        // 2026-07-07 — вторник
        h.write_all(
            b"{\"type\":\"session\",\"cwd\":\"C:/b\",\"timestamp\":\"2026-07-07T10:00:00.000Z\"}\n",
        )
        .unwrap();
        h.write_all(b"{\"type\":\"message\",\"timestamp\":\"2026-07-07T10:01:00.000Z\",\"message\":{\"role\":\"assistant\",\"model\":\"openai/gpt-4o\",\"usage\":{\"input\":10,\"output\":10,\"totalTokens\":20},\"content\":[]}}\n").unwrap();
        drop(h);

        let prices = crate::settings::default_model_prices();
        let s = scan_dir(&dir, false, &prices);
        let wd = s
            .model_by_weekday
            .get("openai/gpt-4o")
            .expect("weekday rows");
        // Понедельник (индекс 1) и вторник (индекс 2) — по 1 сессии.
        assert_eq!(wd[1].sessions, 1, "monday sessions");
        assert_eq!(wd[2].sessions, 1, "tuesday sessions");
        // Остальные дни — 0.
        assert_eq!(wd[0].sessions, 0);
        // Июль (индекс 6) — обе сессии.
        let mo = s.model_by_month.get("openai/gpt-4o").expect("month rows");
        assert_eq!(mo[6].sessions, 2, "july sessions");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn dir_signature_is_stable_format() {
        // dir_signature() читает реальный sessions_dir пользователя; проверяем
        // только формат, без зависимости от наличия файлов.
        let sig = dir_signature();
        assert!(sig.contains(':'));
        let parts: Vec<&str> = sig.split(':').collect();
        assert_eq!(parts.len(), 3);
        assert!(parts[0].parse::<u64>().is_ok());
    }

    #[test]
    fn hour_of_bounds_check() {
        // Корректные часы проходят.
        assert_eq!(hour_of("2026-06-08T00:00:00.000Z"), Some(0));
        assert_eq!(hour_of("2026-06-08T23:59:59.000Z"), Some(23));
        // Вне диапазона/битые — None (раньше возвращали 25 и паниковали при
        // индексации hour_counts[25]).
        assert_eq!(hour_of("2026-06-08T25:10:38.000Z"), None);
        assert_eq!(hour_of("2026-06-08T99:10:38.000Z"), None);
        assert_eq!(hour_of("not-a-timestamp"), None);
    }

    #[test]
    fn scan_dir_survives_malformed_timestamps() {
        // Регресс: повреждённый JSONL с часом "25" и месяцем "13" раньше
        // вызывал OOB-panic в spawn_blocking, который проглатывался
        // unwrap_or_default() — статистика тихо обнулялась. Теперь строки
        // пропускаются, scan_dir возвращает нормальный результат без паники.
        use std::io::Write;
        let dir = std::env::temp_dir().join(format!("pitray-malformed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("bad.jsonl");
        let mut h = std::fs::File::create(&f).unwrap();
        h.write_all(
            b"{\"type\":\"session\",\"cwd\":\"C:/x\",\"timestamp\":\"2026-13-08T08:10:38.000Z\"}\n",
        )
        .unwrap();
        h.write_all(b"{\"type\":\"message\",\"timestamp\":\"2026-06-08T25:10:38.000Z\",\"message\":{\"role\":\"assistant\",\"model\":\"openai/gpt-4o\",\"usage\":{\"input\":10,\"output\":10,\"totalTokens\":20},\"content\":[]}}\n")
            .unwrap();
        drop(h);
        let prices = crate::settings::default_model_prices();
        // Не должно паниковать.
        let s = scan_dir(&dir, false, &prices);
        assert!(
            s.sessions >= 1,
            "сессия учтена несмотря на битые таймстампы"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Characterization-тест: фиксирует поведение per-model агрегации перед
    /// рефакторингом scan_dir (извлечение ModelAccum). Если рефактор что-то
    /// сломает — этот тест поймает расхождение в сводке/периодах/часах/тренде.
    #[test]
    fn scan_dir_model_aggregation_snapshot() {
        use std::io::Write;
        let dir = std::env::temp_dir().join(format!("pitray-snap-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("s.jsonl");
        let mut h = std::fs::File::create(&f).unwrap();
        // 2026-07-06 — понедельник (dow=1), июль (mo=6).
        h.write_all(b"{\"type\":\"session\",\"cwd\":\"C:/proj\",\"timestamp\":\"2026-07-06T10:00:00.000Z\"}\n").unwrap();
        // час 10, два сообщения
        h.write_all(b"{\"type\":\"message\",\"timestamp\":\"2026-07-06T10:01:00.000Z\",\"message\":{\"role\":\"assistant\",\"model\":\"openai/gpt-4o\",\"usage\":{\"input\":1000000,\"output\":500000,\"cacheRead\":0,\"cacheWrite\":0,\"totalTokens\":1500000,\"cost\":{\"total\":7.5}},\"content\":[]}}\n").unwrap();
        h.write_all(b"{\"type\":\"message\",\"timestamp\":\"2026-07-06T10:05:00.000Z\",\"message\":{\"role\":\"assistant\",\"model\":\"openai/gpt-4o\",\"usage\":{\"input\":2000000,\"output\":1000000,\"cacheRead\":0,\"cacheWrite\":0,\"totalTokens\":3000000,\"cost\":{\"total\":15.0}},\"content\":[]}}\n").unwrap();
        // час 11, одно сообщение
        h.write_all(b"{\"type\":\"message\",\"timestamp\":\"2026-07-06T11:02:00.000Z\",\"message\":{\"role\":\"assistant\",\"model\":\"openai/gpt-4o\",\"usage\":{\"input\":1000000,\"output\":500000,\"cacheRead\":0,\"cacheWrite\":0,\"totalTokens\":1500000,\"cost\":{\"total\":7.5}},\"content\":[]}}\n").unwrap();
        drop(h);

        let prices = crate::settings::default_model_prices();
        let s = scan_dir(&dir, true, &prices);

        // Общие метрики.
        assert_eq!(s.sessions, 1);
        assert_eq!(s.messages, 3);
        assert_eq!(s.turns, 3);
        assert_eq!(s.tokens.total, 6_000_000);
        assert_eq!(s.tokens.input, 4_000_000);
        assert_eq!(s.tokens.output, 2_000_000);
        assert!(
            (s.total_cost - 30.0).abs() < 0.001,
            "total_cost = {}",
            s.total_cost
        );

        // Сводка по модели.
        let sm = &s.model_summaries[0];
        assert_eq!(sm.model, "openai/gpt-4o");
        assert_eq!(sm.sessions, 1);
        assert_eq!(sm.messages, 3);
        assert_eq!(sm.turns, 3);
        assert_eq!(sm.tokens, 6_000_000);
        assert_eq!(sm.favorite_hour, Some(10), "любимый час = 10 (2 сообщения)");
        assert_eq!(sm.favorite_day_of_week.as_deref(), Some("Пн"));
        assert!((sm.cost - 30.0).abs() < 0.001);
        assert!((sm.calculated_cost - 0.0).abs() < 0.001);

        // models (ModelRow).
        let mr = &s.models[0];
        assert_eq!(mr.model, "openai/gpt-4o");
        assert_eq!(mr.sessions, 1);
        assert_eq!(mr.messages, 3);
        assert_eq!(mr.tokens, 6_000_000);
        assert!((mr.cost - 30.0).abs() < 0.001);

        // Период-таблицы.
        let wd = &s.model_by_weekday["openai/gpt-4o"];
        assert_eq!(wd[1].sessions, 1, "понедельник — 1 сессия");
        assert_eq!(wd[1].messages, 3);
        assert_eq!(wd[1].tokens, 6_000_000);
        let mo = &s.model_by_month["openai/gpt-4o"];
        assert_eq!(mo[6].sessions, 1, "июль — 1 сессия");
        assert_eq!(mo[6].messages, 3);

        // Матрица по часам.
        let hm = &s.model_hour_matrix["openai/gpt-4o"];
        assert_eq!(hm[10].messages, 2);
        assert_eq!(hm[10].tokens, 4_500_000);
        assert_eq!(hm[11].messages, 1);
        assert_eq!(hm[11].tokens, 1_500_000);

        // Тренд: один день, вся сумма токенов на gpt-4o.
        assert_eq!(s.model_trend.len(), 1);
        assert_eq!(s.model_trend[0].day, "2026-07-06");
        assert_eq!(s.model_trend[0].model_tokens[0].0, "openai/gpt-4o");
        assert_eq!(s.model_trend[0].model_tokens[0].1, 6_000_000);

        // Любимая модель/проект.
        assert_eq!(s.favorite_model.as_deref(), Some("openai/gpt-4o"));
        assert_eq!(s.favorite_project.as_deref(), Some("C:/proj"));

        // Скорость: 3 точки с интервалами > 1с → ненулевые метрики.
        assert!(s.speed_ses > 0.0, "speed_ses должно быть > 0");
        assert!(s.speed_max > 0.0, "speed_max должно быть > 0");

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Фиксирует семантику «отсутствия»: модель с сообщениями, но без
    /// валидных таймстампов не должна попадать в model_by_weekday и
    /// model_hour_matrix, а favorite_day_of_week/favorite_hour должны быть None.
    /// Рефакторинг scan_dir в ModelAccum не должен это сломать (поле-массив
    /// теперь всегда есть в структуре — нужен явный guard «есть данные»).
    #[test]
    fn scan_dir_model_absence_semantics() {
        use std::io::Write;
        let dir = std::env::temp_dir().join(format!("pitray-abs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("s.jsonl");
        let mut h = std::fs::File::create(&f).unwrap();
        // session с пустым таймстампом
        h.write_all(b"{\"type\":\"session\",\"cwd\":\"C:/p\",\"timestamp\":\"\"}\n")
            .unwrap();
        // assistant-сообщение с моделью, но пустой timestamp → нет dow/hour
        h.write_all(b"{\"type\":\"message\",\"timestamp\":\"\",\"message\":{\"role\":\"assistant\",\"model\":\"openai/gpt-4o\",\"usage\":{\"input\":10,\"output\":10,\"totalTokens\":20},\"content\":[]}}\n").unwrap();
        drop(h);
        let prices = crate::settings::default_model_prices();
        let s = scan_dir(&dir, false, &prices);

        let sm = &s.model_summaries[0];
        assert_eq!(sm.model, "openai/gpt-4o");
        assert_eq!(sm.messages, 1);
        assert_eq!(sm.favorite_day_of_week, None, "нет dow-данных → None");
        assert_eq!(sm.favorite_hour, None, "нет hour-данных → None");
        assert!(
            !s.model_by_weekday.contains_key("openai/gpt-4o"),
            "модель без валидных dow не должна быть в model_by_weekday"
        );
        assert!(
            !s.model_hour_matrix.contains_key("openai/gpt-4o"),
            "модель без валидных часов не должна быть в model_hour_matrix"
        );
        // Месяц, напротив, инкрементируется безусловно (fallback на Янв),
        // поэтому модель присутствует в model_by_month.
        assert!(
            s.model_by_month.contains_key("openai/gpt-4o"),
            "model_by_month присутствует (месяц считается даже при пустом ts)"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    // --- журнал статистики (переживает удаление файлов сессий) ---

    const UUID: &str = "019fe316-f265-73e8-a944-88ddbea4c919";

    fn session_line(cwd: &str, ts: &str) -> String {
        format!("{{\"type\":\"session\",\"cwd\":\"{cwd}\",\"timestamp\":\"{ts}\"}}")
    }

    /// Строка assistant-сообщения с заданным числом токенов и стоимостью 0.5.
    fn msg_line(ts: &str, total: u64) -> String {
        format!(
            "{{\"type\":\"message\",\"timestamp\":\"{ts}\",\"message\":{{\"role\":\"assistant\",\"model\":\"openai/gpt-4o\",\"usage\":{{\"input\":10,\"output\":{total},\"totalTokens\":{total},\"cost\":{{\"total\":0.5}}}},\"content\":[]}}}}"
        )
    }

    fn write_jsonl(p: &Path, lines: &[String]) {
        std::fs::write(p, lines.join("\n") + "\n").unwrap();
    }

    /// Временный каталог под скан (реальные ~/.pi/agent/sessions не трогаем).
    fn tmp_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("pitray-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// Временный путь журнала (рабочий журнал пользователя не трогаем).
    fn tmp_ledger(tag: &str) -> PathBuf {
        let p =
            std::env::temp_dir().join(format!("pitray-ledger-{tag}-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&p);
        p
    }

    #[test]
    fn session_id_prefers_uuid() {
        let named = Path::new(
            "C:/s/--proj--/2026-07-06T10-01-00-000Z_019fe316-f265-73e8-a944-88ddbea4c919.jsonl",
        );
        assert_eq!(session_id(named), UUID);
        // Без UUID в имени — ключом становится полный путь.
        let plain = Path::new("C:/s/plain_name.jsonl");
        assert_eq!(session_id(plain), plain.to_string_lossy().to_string());
    }

    #[test]
    fn agg_merge_is_additive() {
        let dir = tmp_dir("merge");
        let f1 = dir.join("a.jsonl");
        let f2 = dir.join("b.jsonl");
        // Разные дни (пн/вт), часы и суммы.
        write_jsonl(
            &f1,
            &[
                session_line("C:/a", "2026-07-06T10:00:00.000Z"),
                msg_line("2026-07-06T10:01:00.000Z", 1500),
                msg_line("2026-07-06T10:05:00.000Z", 500),
            ],
        );
        write_jsonl(
            &f2,
            &[
                session_line("C:/b", "2026-07-07T11:00:00.000Z"),
                msg_line("2026-07-07T11:02:00.000Z", 2500),
            ],
        );
        let prices = crate::settings::default_model_prices();
        // Эталон: прямой скан обоих файлов.
        let direct = scan_dir(&dir, true, &prices);

        // То же через раздельные агрегаты + merge + finalize.
        let mut agg = Agg::default();
        let mut errors = 0u64;
        for f in [&f1, &f2] {
            let mut one = Agg::default();
            scan_files(
                std::slice::from_ref(f),
                true,
                &prices,
                &mut one,
                &mut errors,
            );
            merge(&mut agg, one);
        }
        let merged = finalize(agg);
        assert_eq!(errors, 0);

        assert_eq!(merged.sessions, direct.sessions);
        assert_eq!(merged.messages, direct.messages);
        assert_eq!(merged.turns, direct.turns);
        assert_eq!(merged.tokens, direct.tokens);
        assert_eq!(merged.days, direct.days);
        assert_eq!(merged.hour_counts, direct.hour_counts);
        assert_eq!(merged.tools, direct.tools);
        assert_eq!(merged.top_programs, direct.top_programs);
        assert_eq!(merged.models, direct.models);
        assert_eq!(merged.model_summaries, direct.model_summaries);
        assert_eq!(merged.model_by_weekday, direct.model_by_weekday);
        assert_eq!(merged.model_by_month, direct.model_by_month);
        assert_eq!(merged.model_hour_matrix, direct.model_hour_matrix);
        assert_eq!(merged.model_trend, direct.model_trend);
        assert_eq!(merged.session_list, direct.session_list);
        assert_eq!(merged.streak, direct.streak);
        assert_eq!(merged.first_activity, direct.first_activity);
        assert_eq!(merged.last_activity, direct.last_activity);
        assert_eq!(merged.favorite_model, direct.favorite_model);
        assert_eq!(merged.favorite_project, direct.favorite_project);
        assert_eq!(merged.favorite_hour, direct.favorite_hour);
        assert!((merged.total_cost - direct.total_cost).abs() < 1e-9);
        assert!((merged.speed_ses - direct.speed_ses).abs() < 1e-9);
        assert!((merged.speed_max - direct.speed_max).abs() < 1e-9);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ledger_keeps_deleted_session() {
        let dir = tmp_dir("keep");
        let lp = tmp_ledger("keep");
        let f = dir.join(format!("2026-07-06T10-00-00-000Z_{UUID}.jsonl"));
        write_jsonl(
            &f,
            &[
                session_line("C:/a", "2026-07-06T10:00:00.000Z"),
                msg_line("2026-07-06T10:01:00.000Z", 1500),
            ],
        );
        let prices = crate::settings::default_model_prices();

        let first = scan_with_ledger(&dir, true, &prices, Some(&lp));
        assert_eq!(first.scanned_sessions, 1);
        assert_eq!(first.sessions, 1);
        assert_eq!(first.tokens.total, 1500);
        assert!(lp.exists(), "журнал должен появиться на диске");

        // Файл сессии удалили (вручную или через /resume + Ctrl+D) — вклад остаётся.
        std::fs::remove_file(&f).unwrap();
        let after = scan_with_ledger(&dir, true, &prices, Some(&lp));
        assert_eq!(after.scanned_sessions, 0, "живых файлов не осталось");
        assert_eq!(after.sessions, 1, "сессия осталась в журнале");
        assert_eq!(after.messages, 1);
        assert_eq!(
            after.tokens.total, 1500,
            "токены удалённой сессии сохранены"
        );
        assert!((after.total_cost - first.total_cost).abs() < 1e-9);
        assert_eq!(after.favorite_model.as_deref(), Some("openai/gpt-4o"));

        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_file(&lp);
    }

    #[test]
    fn ledger_replaces_resumed_session() {
        let dir = tmp_dir("resume");
        let lp = tmp_ledger("resume");
        let f = dir.join(format!("2026-07-06T10-00-00-000Z_{UUID}.jsonl"));
        let head = session_line("C:/a", "2026-07-06T10:00:00.000Z");
        write_jsonl(
            &f,
            &[head.clone(), msg_line("2026-07-06T10:01:00.000Z", 1500)],
        );
        let prices = crate::settings::default_model_prices();
        let first = scan_with_ledger(&dir, false, &prices, Some(&lp));
        assert_eq!(first.tokens.total, 1500);

        // Сессию продолжили: в тот же файл дописано ещё одно сообщение.
        write_jsonl(
            &f,
            &[
                head,
                msg_line("2026-07-06T10:01:00.000Z", 1500),
                msg_line("2026-07-06T10:09:00.000Z", 2500),
            ],
        );
        let after = scan_with_ledger(&dir, false, &prices, Some(&lp));
        assert_eq!(after.sessions, 1, "та же сессия, а не вторая");
        assert_eq!(after.messages, 2);
        assert_eq!(after.tokens.total, 4000, "запись заменена, а не сложена");
        assert_eq!(crate::stats_ledger::load_from(&lp).len(), 1);

        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_file(&lp);
    }

    #[test]
    fn ledger_avoids_double_count() {
        let dir = tmp_dir("double");
        let lp = tmp_ledger("double");
        let f = dir.join(format!("2026-07-06T10-00-00-000Z_{UUID}.jsonl"));
        write_jsonl(
            &f,
            &[
                session_line("C:/a", "2026-07-06T10:00:00.000Z"),
                msg_line("2026-07-06T10:01:00.000Z", 1500),
            ],
        );
        let prices = crate::settings::default_model_prices();
        let first = scan_with_ledger(&dir, false, &prices, Some(&lp));
        let again = scan_with_ledger(&dir, false, &prices, Some(&lp));
        assert_eq!(again.tokens.total, first.tokens.total);
        assert_eq!(again.tokens.total, 1500);
        assert_eq!(again.messages, 1);
        assert_eq!(again.sessions, 1);
        assert_eq!(again.scanned_sessions, 1);
        assert_eq!(crate::stats_ledger::load_from(&lp).len(), 1);

        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_file(&lp);
    }

    #[test]
    fn reset_clears_ledger() {
        let dir = tmp_dir("reset");
        let lp = tmp_ledger("reset");
        let f = dir.join(format!("2026-07-06T10-00-00-000Z_{UUID}.jsonl"));
        write_jsonl(
            &f,
            &[
                session_line("C:/a", "2026-07-06T10:00:00.000Z"),
                msg_line("2026-07-06T10:01:00.000Z", 1500),
            ],
        );
        let prices = crate::settings::default_model_prices();
        assert_eq!(
            scan_with_ledger(&dir, false, &prices, Some(&lp))
                .tokens
                .total,
            1500
        );

        std::fs::remove_file(&f).unwrap();
        let kept = scan_with_ledger(&dir, false, &prices, Some(&lp));
        assert_eq!(
            kept.tokens.total, 1500,
            "без сброса вклад удалённой сессии жив"
        );

        // Ровно то, что делает команда reset_stats_ledger.
        crate::stats_ledger::clear_at(&lp);
        let after = scan_with_ledger(&dir, false, &prices, Some(&lp));
        assert_eq!(after.tokens.total, 0, "после сброса — только живые файлы");
        assert_eq!(after.sessions, 0);
        assert_eq!(after.scanned_sessions, 0);
        assert!(crate::stats_ledger::load_from(&lp).is_empty());

        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_file(&lp);
    }
}
