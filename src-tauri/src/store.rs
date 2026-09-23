use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Report {
    Register {
        session_file: String,
        pid: u32,
        cwd: String,
        session_name: Option<String>,
        model: Option<String>,
        thinking_level: Option<String>,
    },
    Event {
        session_file: String,
        status: String,         // working|idle|needs-you|error|done
        detail: Option<String>, // краткое описание (last tool / message)
        model: Option<String>,
        thinking_level: Option<String>,
        context_pct: Option<f32>,
        cost: Option<f64>,
        tokens_in: Option<u64>,
        tokens_out: Option<u64>,
        message_count: Option<u32>,
        turn_index: Option<u32>,
    },
    Heartbeat {
        session_file: String,
    },
    Unregister {
        session_file: String,
    },
}

#[derive(Debug, Clone, Serialize)]
pub struct SessionView {
    pub session_file: String,
    pub pid: u32,
    pub cwd: String,
    pub session_name: Option<String>,
    pub model: Option<String>,
    pub thinking_level: Option<String>,
    pub status: String,
    pub detail: Option<String>,
    pub context_pct: Option<f32>,
    pub cost: Option<f64>,
    pub tokens_in: Option<u64>,
    pub tokens_out: Option<u64>,
    pub message_count: Option<u32>,
    pub turn_index: Option<u32>,
    pub last_seen_ms: u128,
}

#[derive(Debug, Clone, Serialize)]
pub struct Aggregate {
    pub total: usize,
    pub working: usize,
    pub needs_you: usize,
    pub error: usize,
    pub idle: usize,
    pub priority: String, // error > needs-you > working > idle | calm
}

pub const HEARTBEAT_TIMEOUT: Duration = Duration::from_secs(10);
pub const STUB_TIMEOUT: Duration = Duration::from_secs(60);

pub struct SessionStore {
    sessions: HashMap<String, SessionView>,
    last_tick: Option<Instant>,
}

impl Default for SessionStore {
    fn default() -> Self {
        Self::new()
    }
}

impl SessionStore {
    pub fn new() -> Self {
        Self {
            sessions: HashMap::new(),
            last_tick: None,
        }
    }

    pub fn handle_report(&mut self, r: Report, _now: Instant) {
        match r {
            Report::Register {
                session_file,
                pid,
                cwd,
                session_name,
                model,
                thinking_level,
            } => {
                let view = SessionView {
                    session_file: session_file.clone(),
                    pid,
                    cwd,
                    session_name,
                    model,
                    thinking_level,
                    status: "idle".into(),
                    detail: None,
                    context_pct: None,
                    cost: None,
                    tokens_in: None,
                    tokens_out: None,
                    message_count: None,
                    turn_index: None,
                    last_seen_ms: 0,
                };
                self.sessions.insert(session_file, view);
            }
            Report::Event {
                session_file,
                status,
                detail,
                model,
                thinking_level,
                context_pct,
                cost,
                tokens_in,
                tokens_out,
                message_count,
                turn_index,
            } => {
                if let Some(v) = self.sessions.get_mut(&session_file) {
                    v.status = status;
                    v.detail = detail;
                    if model.is_some() {
                        v.model = model;
                    }
                    if thinking_level.is_some() {
                        v.thinking_level = thinking_level;
                    }
                    // context_pct / message_count / turn_index обновляем только
                    // когда событие реально их несёт — иначе расширение, которое
                    // всегда шлёт null по этим полям, затирало бы последние
                    // реальные значения при следующем event (см. audit: латент-баг).
                    // cost/tokens_*/turn_index — это per-message значения, их None
                    // означает «в этом сообщении не было usage», оставляем как есть.
                    if context_pct.is_some() {
                        v.context_pct = context_pct;
                    }
                    v.cost = cost;
                    v.tokens_in = tokens_in;
                    v.tokens_out = tokens_out;
                    if message_count.is_some() {
                        v.message_count = message_count;
                    }
                    if turn_index.is_some() {
                        v.turn_index = turn_index;
                    }
                    v.last_seen_ms = 0;
                } else {
                    // Хаб мог стартовать после session_start расширения —
                    // события приходят без предварительного Register. Создаём
                    // минимальный placeholder, чтобы сессия была видна; настоящий
                    // Register (если придёт) перезапишет его.
                    let key = session_file.clone();
                    let view = SessionView {
                        session_file,
                        pid: 0,
                        cwd: String::new(),
                        session_name: None,
                        model,
                        thinking_level,
                        status,
                        detail,
                        context_pct,
                        cost,
                        tokens_in,
                        tokens_out,
                        message_count,
                        turn_index,
                        last_seen_ms: 0,
                    };
                    self.sessions.insert(key, view);
                }
            }
            Report::Heartbeat { session_file } => {
                if let Some(v) = self.sessions.get_mut(&session_file) {
                    v.last_seen_ms = 0;
                }
            }
            Report::Unregister { session_file } => {
                self.sessions.remove(&session_file);
            }
        }
    }

    pub fn tick_reaper(&mut self, now: Instant) {
        // Учитываем РЕАЛЬНОЕ прошедшее время с прошлого тика, чтобы таймаут
        // был точным независимо от каденса вызова (раньше добавляли +1000мс
        // за вызов при каденсе 2с — таймаут 20с превращался в ~40с).
        let elapsed = self
            .last_tick
            .map(|t| now.saturating_duration_since(t).as_millis())
            .unwrap_or(0);
        self.last_tick = Some(now);
        if elapsed > 0 {
            self.sessions
                .values_mut()
                .for_each(|v| v.last_seen_ms += elapsed);
            self.sessions.retain(|_, v| {
                let timeout = if v.session_file.starts_with("pid://") {
                    STUB_TIMEOUT
                } else {
                    HEARTBEAT_TIMEOUT
                };
                v.last_seen_ms <= timeout.as_millis()
            });
        }
    }

    pub fn snapshot(&self) -> Vec<SessionView> {
        self.sessions.values().cloned().collect()
    }

    pub fn aggregate(&self) -> Aggregate {
        let (mut w, mut n, mut e, mut i) = (0, 0, 0, 0);
        for s in self.sessions.values() {
            match s.status.as_str() {
                "working" => w += 1,
                "needs-you" => n += 1,
                "error" => e += 1,
                _ => i += 1,
            }
        }
        let priority = if e > 0 {
            "error"
        } else if n > 0 {
            "needs-you"
        } else if w > 0 {
            "working"
        } else if self.sessions.is_empty() {
            "calm"
        } else {
            "idle"
        };
        Aggregate {
            total: self.sessions.len(),
            working: w,
            needs_you: n,
            error: e,
            idle: i,
            priority: priority.into(),
        }
    }

    pub fn seed_from_process(&mut self, pid: u32, cwd: String, _now: Instant) {
        let key = format!("pid://{pid}");
        if self.sessions.contains_key(&key) {
            return;
        }
        // Если для этого PID уже есть реальная сессия (зарегистрированная
        // расширением), не создаём стаб: merge_register удалила стаб ранее,
        // а периодический сканер иначе будет бесконечно создавать дубли.
        if self
            .sessions
            .values()
            .any(|v| v.pid == pid && !v.session_file.starts_with("pid://"))
        {
            return;
        }
        let view = SessionView {
            session_file: key,
            pid,
            cwd,
            session_name: None,
            model: None,
            thinking_level: None,
            status: "idle".into(),
            detail: Some("обнаружен запущенный процесс".into()),
            context_pct: None,
            cost: None,
            tokens_in: None,
            tokens_out: None,
            message_count: None,
            turn_index: None,
            last_seen_ms: 0,
        };
        self.sessions.insert(view.session_file.clone(), view);
    }

    pub fn merge_register(&mut self, pid: u32, _now: Instant) {
        let stub_key = format!("pid://{pid}");
        let Some(stub) = self.sessions.remove(&stub_key) else {
            return;
        };
        // Найти реальную сессию с тем же PID (должна быть добавлена handle_report).
        // Переносим возраст стаба только если он "свежее" (меньше last_seen_ms),
        // чтобы не состарить уже активную реальную сессию при повторном Register.
        if let Some(real) = self
            .sessions
            .values_mut()
            .find(|v| v.pid == pid && v.session_file != stub_key)
        {
            if stub.last_seen_ms < real.last_seen_ms {
                real.last_seen_ms = stub.last_seen_ms;
            }
        }
    }

    /// Сканер обнаружил запущенный процесс pi с указанным PID.
    /// Сбрасываем возраст всех реальных сессий с этим PID, если они есть;
    /// иначе сбрасываем возраст всех стабов с этим PID, чтобы они не были
    /// удалёны, пока процесс жив.
    pub fn touch_pid(&mut self, pid: u32) {
        let mut found_real = false;
        for v in self.sessions.values_mut() {
            if v.pid == pid && !v.session_file.starts_with("pid://") {
                v.last_seen_ms = 0;
                found_real = true;
            }
        }
        if !found_real {
            for v in self.sessions.values_mut() {
                if v.pid == pid && v.session_file.starts_with("pid://") {
                    v.last_seen_ms = 0;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn reg(sf: &str) -> Report {
        Report::Register {
            session_file: sf.into(),
            pid: 1,
            cwd: "/p".into(),
            session_name: None,
            model: None,
            thinking_level: None,
        }
    }

    #[test]
    fn register_then_event_updates_status() {
        let mut s = SessionStore::new();
        s.handle_report(reg("/a.jsonl"), Instant::now());
        s.handle_report(
            Report::Event {
                session_file: "/a.jsonl".into(),
                status: "working".into(),
                detail: Some("bash".into()),
                model: None,
                thinking_level: None,
                context_pct: None,
                cost: None,
                tokens_in: None,
                tokens_out: None,
                message_count: None,
                turn_index: None,
            },
            Instant::now(),
        );
        let agg = s.aggregate();
        assert_eq!(agg.working, 1);
        assert_eq!(agg.priority, "working");
    }

    #[test]
    fn priority_error_beats_needs_you() {
        let mut s = SessionStore::new();
        s.handle_report(reg("/a.jsonl"), Instant::now());
        s.handle_report(reg("/b.jsonl"), Instant::now());
        s.handle_report(
            Report::Event {
                session_file: "/a.jsonl".into(),
                status: "needs-you".into(),
                detail: None,
                model: None,
                thinking_level: None,
                context_pct: None,
                cost: None,
                tokens_in: None,
                tokens_out: None,
                message_count: None,
                turn_index: None,
            },
            Instant::now(),
        );
        s.handle_report(
            Report::Event {
                session_file: "/b.jsonl".into(),
                status: "error".into(),
                detail: None,
                model: None,
                thinking_level: None,
                context_pct: None,
                cost: None,
                tokens_in: None,
                tokens_out: None,
                message_count: None,
                turn_index: None,
            },
            Instant::now(),
        );
        assert_eq!(s.aggregate().priority, "error");
    }

    #[test]
    fn reaper_drops_dead_sessions() {
        let mut s = SessionStore::new();
        s.handle_report(reg("/a.jsonl"), Instant::now());
        // Двигаем синтетическое время вперёд на 12с (HEARTBEAT_TIMEOUT = 10с):
        // первый tick_reaper задаёт last_tick, второй прибавляет elapsed > таймаута.
        let base = Instant::now();
        s.tick_reaper(base); // зафиксировать точку отсчёта (elapsed = 0)
        s.tick_reaper(base + std::time::Duration::from_secs(12)); // +12с -> вылет
        assert!(s.snapshot().is_empty());
    }

    #[test]
    fn reaper_keeps_session_within_timeout() {
        let mut s = SessionStore::new();
        s.handle_report(reg("/keep.jsonl"), Instant::now());
        let base = Instant::now();
        s.tick_reaper(base);
        s.tick_reaper(base + std::time::Duration::from_secs(8)); // < 10с
        assert_eq!(s.snapshot().len(), 1);
    }

    #[test]
    fn reaper_keeps_stub_within_stub_timeout() {
        let mut s = SessionStore::new();
        s.seed_from_process(1234, "C:/p".into(), Instant::now());
        // Стабы живут 60 с, а не 10 с: 30 с должны быть безопасны.
        let base = Instant::now();
        s.tick_reaper(base);
        s.tick_reaper(base + std::time::Duration::from_secs(30));
        assert_eq!(s.snapshot().len(), 1);
    }

    #[test]
    fn reaper_drops_stub_after_stub_timeout() {
        let mut s = SessionStore::new();
        s.seed_from_process(1234, "C:/p".into(), Instant::now());
        // После 70 с стаб должен быть удалён (STUB_TIMEOUT = 60 с).
        let base = Instant::now();
        s.tick_reaper(base);
        s.tick_reaper(base + std::time::Duration::from_secs(70));
        assert!(s.snapshot().is_empty());
    }

    #[test]
    fn seed_from_process_creates_stub_session() {
        let mut s = SessionStore::new();
        s.seed_from_process(1234, "C:/p".into(), Instant::now());
        let snap = s.snapshot();
        assert_eq!(snap.len(), 1);
        assert_eq!(snap[0].session_file, "pid://1234");
        assert_eq!(snap[0].status, "idle");
        assert_eq!(snap[0].cwd, "C:/p");
    }

    #[test]
    fn merge_register_replaces_stub_with_real() {
        let mut s = SessionStore::new();
        s.seed_from_process(42, "C:/p".into(), Instant::now());
        s.handle_report(
            Report::Register {
                session_file: "/a.jsonl".into(),
                pid: 42,
                cwd: "/p".into(),
                session_name: Some("x".into()),
                model: Some("openai/gpt-4".into()),
                thinking_level: None,
            },
            Instant::now(),
        );
        s.merge_register(42, Instant::now());
        let snap = s.snapshot();
        assert_eq!(snap.len(), 1);
        assert_eq!(snap[0].session_file, "/a.jsonl");
        assert_eq!(snap[0].session_name, Some("x".into()));
        assert_eq!(snap[0].model, Some("openai/gpt-4".into()));
    }

    #[test]
    fn merge_register_does_not_age_active_real_session() {
        let mut s = SessionStore::new();
        s.seed_from_process(42, "C:/p".into(), Instant::now());

        // "Состариваем" стаб на 5 с.
        let base = Instant::now();
        s.tick_reaper(base);
        s.tick_reaper(base + std::time::Duration::from_secs(5));

        // Реальная сессия только что зарегистрирована — у неё last_seen_ms = 0.
        s.handle_report(
            Report::Register {
                session_file: "/a.jsonl".into(),
                pid: 42,
                cwd: "/p".into(),
                session_name: None,
                model: None,
                thinking_level: None,
            },
            Instant::now(),
        );
        s.merge_register(42, Instant::now());

        let snap = s.snapshot();
        assert_eq!(snap.len(), 1);
        // Не должны перенести возраст стаба в уже активную реальную сессию:
        // real.last_seen_ms (0) меньше stub.last_seen_ms (5000).
        assert_eq!(snap[0].last_seen_ms, 0);
    }

    #[test]
    fn touch_pid_resets_last_seen_ms_for_real_session() {
        let mut s = SessionStore::new();
        s.handle_report(
            Report::Register {
                session_file: "/a.jsonl".into(),
                pid: 42,
                cwd: "/p".into(),
                session_name: None,
                model: None,
                thinking_level: None,
            },
            Instant::now(),
        );

        // Состариваем реальную сессию на 5 с.
        let base = Instant::now();
        s.tick_reaper(base);
        s.tick_reaper(base + std::time::Duration::from_secs(5));
        assert_eq!(s.snapshot()[0].last_seen_ms, 5000);

        // Сканер обнаружил тот же PID — сбрасываем возраст.
        s.touch_pid(42);
        assert_eq!(s.snapshot()[0].last_seen_ms, 0);
    }

    #[test]
    fn touch_pid_resets_stub_last_seen_ms() {
        let mut s = SessionStore::new();
        s.seed_from_process(1234, "C:/p".into(), Instant::now());

        // Состариваем стаб на 30 с.
        let base = Instant::now();
        s.tick_reaper(base);
        s.tick_reaper(base + std::time::Duration::from_secs(30));
        assert_eq!(s.snapshot()[0].last_seen_ms, 30000);

        // Сканер снова видит процесс — стаб тоже должен остаться живым.
        s.touch_pid(1234);
        assert_eq!(s.snapshot()[0].last_seen_ms, 0);
    }

    #[test]
    fn touch_pid_keeps_real_session_alive_across_reaper() {
        let mut s = SessionStore::new();
        s.handle_report(
            Report::Register {
                session_file: "/a.jsonl".into(),
                pid: 42,
                cwd: "/p".into(),
                session_name: None,
                model: None,
                thinking_level: None,
            },
            Instant::now(),
        );

        let base = Instant::now();
        s.tick_reaper(base);
        // Реальная сессия без heartbeat "доживает" последние секунды.
        s.tick_reaper(base + std::time::Duration::from_secs(9));
        assert_eq!(s.snapshot().len(), 1);

        // Сканер подтверждает, что процесс всё ещё запущен.
        s.touch_pid(42);

        // Сразу после touch сессия не должна быть удалена, даже если reaper
        // сработает с тем же Instant (last_seen_ms = 0).
        s.tick_reaper(base + std::time::Duration::from_secs(15));
        let snap = s.snapshot();
        assert_eq!(snap.len(), 1);
        assert_eq!(snap[0].session_file, "/a.jsonl");
    }

    #[test]
    fn seed_from_process_does_not_duplicate_real_session() {
        let mut s = SessionStore::new();
        // 1. Периодический сканер находит запущенный pi-процесс.
        s.seed_from_process(42, "C:/p".into(), Instant::now());
        assert_eq!(s.snapshot().len(), 1);
        assert_eq!(s.snapshot()[0].session_file, "pid://42");

        // 2. Расширение регистрирует реальную сессию с тем же PID;
        //    merge_register убирает стаб.
        s.handle_report(
            Report::Register {
                session_file: "/a.jsonl".into(),
                pid: 42,
                cwd: "/p".into(),
                session_name: Some("x".into()),
                model: None,
                thinking_level: None,
            },
            Instant::now(),
        );
        s.merge_register(42, Instant::now());
        assert_eq!(s.snapshot().len(), 1);
        assert_eq!(s.snapshot()[0].session_file, "/a.jsonl");

        // 3. Сканер снова видит тот же процесс — не должен создать дубль.
        s.seed_from_process(42, "C:/p".into(), Instant::now());
        let snap = s.snapshot();
        assert_eq!(snap.len(), 1);
        assert_eq!(snap[0].session_file, "/a.jsonl");
    }

    fn event(sf: &str, status: &str, model: Option<&str>) -> Report {
        Report::Event {
            session_file: sf.into(),
            status: status.into(),
            detail: None,
            model: model.map(|m| m.to_string()),
            thinking_level: None,
            context_pct: None,
            cost: None,
            tokens_in: None,
            tokens_out: None,
            message_count: None,
            turn_index: None,
        }
    }

    #[test]
    fn event_without_register_creates_placeholder() {
        // Хаб стартовал после session_start расширения: Register не пришёл,
        // события должны создать минимальный placeholder, чтобы сессия
        // была видна в списке.
        let mut s = SessionStore::new();
        s.handle_report(
            event("/late.jsonl", "working", Some("openai/gpt-4o")),
            Instant::now(),
        );
        let snap = s.snapshot();
        assert_eq!(snap.len(), 1);
        assert_eq!(snap[0].session_file, "/late.jsonl");
        assert_eq!(snap[0].status, "working");
        assert_eq!(snap[0].model.as_deref(), Some("openai/gpt-4o"));
        assert_eq!(snap[0].pid, 0);
    }

    #[test]
    fn register_after_placeholder_overwrites() {
        let mut s = SessionStore::new();
        s.handle_report(event("/late.jsonl", "working", None), Instant::now());
        // Позже пришёл настоящий Register — он должен перезаписать placeholder.
        s.handle_report(
            Report::Register {
                session_file: "/late.jsonl".into(),
                pid: 99,
                cwd: "/proj".into(),
                session_name: Some("real".into()),
                model: Some("openai/gpt-4o".into()),
                thinking_level: None,
            },
            Instant::now(),
        );
        let snap = s.snapshot();
        assert_eq!(snap.len(), 1);
        assert_eq!(snap[0].pid, 99);
        assert_eq!(snap[0].session_name.as_deref(), Some("real"));
        assert_eq!(snap[0].cwd, "/proj");
        // Register сбрасывает статус в idle и поля метрик в None.
        assert_eq!(snap[0].status, "idle");
    }
}
