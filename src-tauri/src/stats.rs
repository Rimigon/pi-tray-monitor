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

#[derive(Debug, Clone, Serialize, Default)]
pub struct DayPoint {
    pub day: String,
    pub messages: u64,
    pub turns: u64,
    pub tokens: u64,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct ModelRow {
    pub model: String,
    pub sessions: u64,
    pub messages: u64,
    pub tokens: u64,
    pub cache_read: u64,
    pub input: u64,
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
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct Stats {
    pub sessions: u64,
    pub messages: u64,
    pub turns: u64,
    pub tokens: Tokens,
    pub today_tokens: u64,
    pub today_messages: u64,
    pub today_turns: u64,
    pub today_sessions: u64,
    pub days: Vec<DayPoint>,
    pub models: Vec<ModelRow>,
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
fn first_word(s: &str) -> String {
    s.split_whitespace().next().unwrap_or("").to_string()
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

pub fn scan() -> Stats {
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
        let mut model_counted_for_session = false; // чтобы sessions у модели +1 один раз
        let mut name = String::new();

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
                            let model = msg.get("model").and_then(|x| x.as_str()).unwrap_or("");
                            if !model.is_empty() {
                                row.model = model.to_string();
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
        session_rows.push(row);
    }

    // today — последний день с активностью (ближайший к «сейчас»).
    if let Some(td) = active_days.last().cloned() {
        if let Some(dp) = day_map.get(&td) {
            s.today_messages = dp.messages;
            s.today_turns = dp.turns;
            s.today_tokens = dp.tokens;
        }
        s.today_sessions = session_rows
            .iter()
            .filter(|r| r.started.get(0..10) == Some(td.as_str()))
            .count() as u64;
    }

    s.days = {
        let mut v: Vec<DayPoint> = day_map.into_values().collect();
        v.sort_by(|a, b| a.day.cmp(&b.day));
        v
    };
    s.hour_counts = hour_counts;
    s.tools = top_n(tool_map, 12);
    s.top_programs = top_n(prog_map, 10);
    s.top_files = top_n(file_map, 10);
    s.models = {
        let mut m: Vec<ModelRow> = model_map.into_values().collect();
        m.sort_by(|a, b| b.tokens.cmp(&a.tokens));
        m
    };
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
    v.sort_by(|a, b| b.1.cmp(&a.1));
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
