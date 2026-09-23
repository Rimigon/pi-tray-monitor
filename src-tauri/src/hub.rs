use crate::stats::Stats;
use crate::store::{Report, SessionStore};
use axum::extract::Request;
use axum::{
    extract::ws::{Message, WebSocket, WebSocketUpgrade},
    extract::State,
    http::{HeaderValue, Method},
    middleware::Next,
    response::IntoResponse,
    routing::{get, post},
    Json, Router,
};
use serde_json::json;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::{broadcast, Mutex};
use tracing::{info, warn};

#[derive(Clone)]
pub struct HubState {
    pub store: Arc<Mutex<SessionStore>>,
    pub tx: broadcast::Sender<String>, // полный snapshot
    pub stats: Arc<Mutex<Option<Stats>>>,
    pub stats_at: Arc<Mutex<Instant>>,
    /// Подпись каталога сессий (count:size:max_mtime) — позволяет не
    /// перечитывать JSONL, если ничего не изменилось после истечения TTL.
    pub stats_sig: Arc<Mutex<Option<String>>>,
    pub settings: Arc<Mutex<crate::settings::Settings>>,
    /// Общий секрет хаба. Обязателен в заголовке `Authorization: Bearer`
    /// (или `?token=` для WS-стрима, где браузер не даёт задать заголовки).
    pub token: Arc<String>,
    /// Колбек «показать окно» — выставляется из bin (main.rs), чтобы не тянуть
    /// tauri-типы в lib-крейт (иначе тест-бинарь линкует WebView2 и не
    /// запускается). Вызывается эндпоинтом `/show` при старте второго экземпляра.
    pub show: ShowFn,
    /// Сигнал graceful shutdown хаба: при выходе приложения main берёт
    /// отсюда Sender и инициирует остановку axum::serve — WS-клиенты получают
    /// Close, а не обрыв связи.
    pub shutdown_tx: Arc<std::sync::Mutex<Option<tokio::sync::oneshot::Sender<()>>>>,
}

impl HubState {
    /// Сбросить кэш статистики — вызывается при изменении настроек (прайс,
    /// show_cost), чтобы новые данные применились сразу, а не через 5 мин.
    pub async fn invalidate_stats(&self) {
        *self.stats.lock().await = None;
        *self.stats_sig.lock().await = None;
        *self.stats_at.lock().await = Instant::now();
    }

    /// Вернуть актуальную Stats и флаг «из кеша». Логика кеширования (TTL +
    /// подпись каталога) вынесена сюда из get_stats, чтобы её мог
    /// переиспользовать budget-checker без дублирования и с тем же
    /// согласованным порядком захвата мьютексов (без дедлоков).
    /// `force=true` игнорирует TTL и подпись (кнопка «Обновить»).
    pub async fn ensure_stats(&self, force: bool) -> (Stats, bool) {
        if !force {
            // guard stats_at отпускаем до захвата stats (см. комментарий в get_stats).
            let fresh = self.stats_at.lock().await.elapsed().as_secs() < STATS_TTL_SECS;
            if fresh {
                if let Some(s) = self.stats.lock().await.as_ref() {
                    return (s.clone(), true);
                }
            }
        }
        let (show_cost, prices) = {
            let settings = self.settings.lock().await;
            (settings.show_cost, settings.model_prices.clone())
        };
        let sig = match tokio::task::spawn_blocking(crate::stats::dir_signature).await {
            Ok(s) => s,
            Err(e) => {
                warn!("dir_signature task panicked: {e}");
                String::new()
            }
        };
        if !force {
            let sig_match = self.stats_sig.lock().await.as_deref() == Some(sig.as_str());
            if sig_match {
                if let Some(s) = self.stats.lock().await.as_ref() {
                    // stats держим, stats_at берём под ним — безопасно (см. get_stats).
                    *self.stats_at.lock().await = Instant::now();
                    return (s.clone(), true);
                }
            }
        }
        // Скан идёт через накопительный журнал: вклад удалённых сессий остаётся
        // в статистике, а записи живых файлов обновляются (без двойного счёта).
        let ledger = crate::stats_ledger::path();
        let stats = match tokio::task::spawn_blocking(move || {
            crate::stats::sessions_dir()
                .map(|base| {
                    crate::stats::scan_with_ledger(&base, show_cost, &prices, ledger.as_deref())
                })
                .unwrap_or_default()
        })
        .await
        {
            Ok(s) => s,
            Err(e) => {
                warn!("stats scan task panicked: {e}");
                crate::stats::Stats::default()
            }
        };
        {
            let mut c = self.stats.lock().await;
            *c = Some(stats.clone());
        }
        *self.stats_sig.lock().await = Some(sig);
        *self.stats_at.lock().await = Instant::now();
        (stats, false)
    }
}

const STATS_TTL_SECS: u64 = 300;

/// Колбек «показать окно»: выставляется из bin, вызывается эндпоинтом /show.
/// Без алиаса clippy ругается на «very complex type».
pub type ShowFn = Arc<Mutex<Option<Box<dyn Fn() + Send + Sync>>>>;

pub fn build_router(state: HubState) -> Router {
    // CORS: webview живёт на origin http(s)://tauri.localhost, а хаб на
    // 127.0.0.1:<port> — cross-origin fetch без этих заголовков блокируется
    // браузером (WS обходит CORS, fetch — нет). Origin ограничен tauri, чтобы
    // произвольная локальная страница не могла читать/писать в хаб.
    let cors = tower_http::cors::CorsLayer::new()
        .allow_origin(tower_http::cors::AllowOrigin::list([
            HeaderValue::from_static("http://tauri.localhost"),
            HeaderValue::from_static("https://tauri.localhost"),
        ]))
        .allow_methods([Method::GET, Method::POST])
        .allow_headers(tower_http::cors::Any);
    // Авторизация: общий секрет на всех эндпоинтах. Без него любой локальный
    // процесс мог бы POST'ом регистрировать фейковые сессии или читать /state.
    // Для WS (stream) браузер не позволяет задать заголовок, поэтому
    // принимаем также `?token=` query-параметр.
    // Порядок слоёв: CORS — ВНЕШНИЙ (последний .layer()), require_token —
    // внутренний. Браузерный preflight (OPTIONS без Authorization) должен
    // обрабатываться CORS-слоем ДО проверки токена, иначе preflight получал
    // 401 и webview-fetch падал с «Failed to fetch» — сессии и статистика не
    // грузились, хотя curl работал (он не делает preflight). Реальный
    // GET/POST с заголовком authorization проходит сквозь CORS к require_token.
    let protected = Router::new()
        .route("/report", post(report))
        .route("/state", get(get_state))
        .route("/stats", get(get_stats))
        .route("/stream", get(stream))
        .route("/show", post(show_window))
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            require_token,
        ))
        .layer(cors);
    // /healthz — публичный (без токена): для самопроверки и E2E-тестов.
    Router::new()
        .route("/healthz", get(healthz))
        .merge(protected)
        .with_state(state)
}

/// Liveness-проба хаба. Без авторизации — используется для самодиагностики
/// и E2E-тестов; не раскрывает никаких данных, только факт «хаб жив».
async fn healthz() -> &'static str {
    "ok"
}

/// Сравнение строк за константное время, не зависящее от длины совпадения
/// (защита от тайминг-атаки на побайтовое сравнение `==`). Для локального
/// хаба ценность низкая, но токен ещё и читается same-user процессами, так что
/// перестраховка уместна.
fn token_eq(a: &str, b: &str) -> bool {
    // Длины всегда фиксированные (64 hex), но проверка дешёвая и корректная.
    if a.len() != b.len() {
        return false;
    }
    let mut acc: u8 = 0;
    for (x, y) in a.bytes().zip(b.bytes()) {
        acc |= x ^ y;
    }
    acc == 0
}

/// Проверка общего секрета. Источник: заголовок `Authorization: Bearer <t>`
/// или query `?token=<t>` (для WS). 401 при несовпадении.
async fn require_token(
    State(st): State<HubState>,
    req: Request,
    next: Next,
) -> axum::response::Response {
    let expected = st.token.as_str();
    let ok = req
        .headers()
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .map(|t| token_eq(t, expected))
        .unwrap_or(false)
        || req
            .uri()
            .query()
            .map(|q| {
                q.split('&').any(|kv| {
                    kv.strip_prefix("token=")
                        .map(|v| token_eq(v, expected))
                        .unwrap_or(false)
                })
            })
            .unwrap_or(false);
    if ok {
        next.run(req).await
    } else {
        axum::response::Response::builder()
            .status(axum::http::StatusCode::UNAUTHORIZED)
            .body(axum::body::Body::from("unauthorized"))
            .unwrap()
    }
}

async fn report(State(st): State<HubState>, body: Json<Report>) -> impl IntoResponse {
    let pid_for_merge = match &*body {
        Report::Register { pid, .. } => Some(*pid),
        _ => None,
    };
    // Сначала мутируем store под локом, потом сразу отпускаем лок и
    // сериализуем снимок вне критической секекции — параллельные /report
    // и reaper не ждут, пока мы кодируем JSON.
    let view_json = {
        let mut store = st.store.lock().await;
        store.handle_report(body.0, std::time::Instant::now());
        if let Some(pid) = pid_for_merge {
            store.merge_register(pid, std::time::Instant::now());
        }
        serde_json::to_string(&store.snapshot()).unwrap_or_default()
    };
    let _ = st.tx.send(view_json);
    (axum::http::StatusCode::OK, "ok")
}

async fn get_state(State(st): State<HubState>) -> impl IntoResponse {
    let store = st.store.lock().await;
    Json(json!({ "sessions": store.snapshot(), "aggregate": store.aggregate() }))
}

async fn get_stats(
    State(st): State<HubState>,
    q: axum::extract::Query<HashMap<String, String>>,
) -> impl IntoResponse {
    // ?force=1 — принудительно пересчитать, игнорируя TTL и подпись каталога
    // (кнопка «Обновить» в UI). Логика кеширования — в HubState::ensure_stats
    // (с тем же порядком захвата мьютексов, без дедлоков).
    let force = q.get("force").map(|v| v == "1").unwrap_or(false);
    let (stats, cached) = st.ensure_stats(force).await;
    Json(json!({ "stats": stats, "cached": cached }))
}

async fn stream(
    ws: WebSocketUpgrade,
    State(st): State<HubState>,
    headers: axum::http::HeaderMap,
) -> impl IntoResponse {
    // Defense-in-depth: браузеры применяют CORS к fetch, но не к WebSocket —
    // любой посещённый пользователем сайт может открыть ws://127.0.0.1. Токен
    // в query уже барьер, но при утечке секрета чужая страница получит стрим.
    // Если браузер прислал Origin (всегда для WS) и он не tauri — отказываем.
    // Non-browser клиенты (без Origin) пропускаем: их защищает токен.
    if let Some(origin) = headers.get(axum::http::header::ORIGIN) {
        if let Ok(o) = origin.to_str() {
            if o != "http://tauri.localhost" && o != "https://tauri.localhost" {
                return axum::response::Response::builder()
                    .status(axum::http::StatusCode::FORBIDDEN)
                    .body(axum::body::Body::from("forbidden origin"))
                    .unwrap();
            }
        }
    }
    ws.on_upgrade(|socket| client_loop(socket, st))
}

/// Показать и активировать окно уже запущенного приложения.
/// Вызывается вторым экземпляром при старте (когда bind порта падает) — чтобы
/// вместо второго трея пользователь увидел существующее окно.
async fn show_window(State(st): State<HubState>) -> impl IntoResponse {
    if let Some(f) = st.show.lock().await.as_ref() {
        f();
    }
    (axum::http::StatusCode::OK, "ok")
}

async fn client_loop(mut socket: WebSocket, st: HubState) {
    // отправить снимок при подключении
    let initial = {
        let s = st.store.lock().await;
        serde_json::to_string(&s.snapshot()).unwrap_or_default()
    };
    if socket.send(Message::Text(initial)).await.is_err() {
        return;
    }
    let mut rx = st.tx.subscribe();
    loop {
        tokio::select! {
            // Рассылка бродкаста подписчикам.
            res = rx.recv() => match res {
                Ok(msg) => {
                    if socket.send(Message::Text(msg)).await.is_err() {
                        break;
                    }
                }
                Err(_) => break, // канал закрыт — хаб завершается
            },
            // Читаем входящие кадры клиента: отвечаем на Ping и выходим по Close.
            // Раньше сокет не читался вообще — закрытый клиент висел зомби до
            // следующей неудачной отправки бродкаста.
            res = socket.recv() => match res {
                Some(Ok(Message::Close(_))) => break,
                Some(Ok(Message::Ping(p))) => { let _ = socket.send(Message::Pong(p)).await; }
                Some(Ok(Message::Pong(_))) => {}
                Some(Ok(_)) => {}, // Text/Binary от клиента игнорируем (протокол однонаправленный)
                Some(Err(_)) => break,
                None => break, // peer закрыл поток
            }
        }
    }
    // close() потребляет сокет и корректно закрывает WS-рукопожатие.
    let _ = socket.close().await;
}

pub async fn spawn_hub(
    state: HubState,
    shutdown_rx: tokio::sync::oneshot::Receiver<()>,
) -> Result<(), std::io::Error> {
    let token = state.token.clone();
    let app = build_router(state);
    let port = crate::settings::hub_port();
    let listener = tokio::net::TcpListener::bind(format!("127.0.0.1:{port}")).await?;
    // Токен пишем на диск ТОЛЬКО после успешного bind: если порт занят другим
    // экземпляром, мы не должны затереть его файл токена (иначе клиенты того
    // экземпляра начнут ходить с нашим секретом и получат 401).
    crate::settings::write_token(token.as_str());
    info!(port, "pi-tray hub listening");
    // Graceful shutdown: при получении сигнала axum прекращает принимать
    // новые соединения и закрывает существующие (WS-клиенты получают Close).
    axum::serve(listener, app)
        .with_graceful_shutdown(async move {
            let _ = shutdown_rx.await;
            info!("pi-tray hub shutting down");
        })
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::SessionStore;
    use tower::ServiceExt;

    fn state() -> HubState {
        let store = Arc::new(Mutex::new(SessionStore::new()));
        let (tx, _rx) = broadcast::channel::<String>(64);
        HubState {
            store,
            tx,
            stats: Arc::new(Mutex::new(None)),
            stats_at: Arc::new(Mutex::new(Instant::now())),
            stats_sig: Arc::new(Mutex::new(None)),
            settings: Arc::new(Mutex::new(crate::settings::Settings::default())),
            token: Arc::new("test-token".to_string()),
            show: Arc::new(Mutex::new(None)),
            shutdown_tx: Arc::new(std::sync::Mutex::new(None)),
        }
    }

    #[tokio::test]
    async fn report_then_state_returns_session() {
        let st = state();
        let app = build_router(st.clone());
        let body = json!({
            "type": "register",
            "session_file": "/a.jsonl", "pid": 42, "cwd": "/p",
            "session_name": null, "model": null, "thinking_level": null
        });
        // Без токена — 401.
        let resp = app
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .method("POST")
                    .uri("/report")
                    .header("content-type", "application/json")
                    .body(axum::body::Body::from(body.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), 401);
        // С токеном — 200.
        let resp = app
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .method("POST")
                    .uri("/report")
                    .header("content-type", "application/json")
                    .header("authorization", "Bearer test-token")
                    .body(axum::body::Body::from(body.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), 200);
        let resp = app
            .oneshot(
                axum::http::Request::builder()
                    .method("GET")
                    .uri("/state")
                    .header("authorization", "Bearer test-token")
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
            .await
            .unwrap();

        let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(v["sessions"][0]["session_file"], "/a.jsonl");
    }

    /// CORS preflight (OPTIONS) защищённых эндпоинтов должен обрабатываться
    /// CORS-слоем ДО проверки токена: браузерный preflight не несёт
    /// Authorization, и если require_token внешним слоем — webview-fetch
    /// падал с «Failed to fetch» (сессии и статистика не грузились).
    /// CORS должен быть внешним, preflight — публичный (не 401).
    #[tokio::test]
    async fn cors_preflight_is_public_not_401() {
        let st = state();
        let app = build_router(st);
        let resp = app
            .oneshot(
                axum::http::Request::builder()
                    .method("OPTIONS")
                    .uri("/stats")
                    .header("origin", "http://tauri.localhost")
                    .header("access-control-request-method", "GET")
                    .header("access-control-request-headers", "authorization")
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        // Не 401: preflight не должен доходить до require_token.
        assert_ne!(
            resp.status().as_u16(),
            401,
            "preflight не должен требовать токен"
        );
        // CORS-слой отвечает на preflight Allow-Origin для разрешённого origin.
        let allow_origin = resp
            .headers()
            .get("access-control-allow-origin")
            .map(|v| v.to_str().unwrap_or(""))
            .unwrap_or("");
        assert_eq!(allow_origin, "http://tauri.localhost");
    }

    /// /healthz доступен без токена — liveness-проба для самопроверки/E2E.
    #[tokio::test]
    async fn healthz_is_public() {
        let st = state();
        let app = build_router(st);
        let resp = app
            .oneshot(
                axum::http::Request::builder()
                    .method("GET")
                    .uri("/healthz")
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), 200);
        let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
            .await
            .unwrap();
        assert_eq!(&bytes[..], b"ok");
    }

    /// Полный lifecycle через реальный Router: register -> event -> heartbeat
    /// -> state (виден статус) -> unregister -> state (пусто). Эффективно E2E
    /// на уровне HTTP-слоя хаба.
    async fn post_json(app: Router, path: &str, auth: bool, body: serde_json::Value) -> u16 {
        let mut b = axum::http::Request::builder()
            .method("POST")
            .uri(path)
            .header("content-type", "application/json");
        if auth {
            b = b.header("authorization", "Bearer test-token");
        }
        let resp = app
            .oneshot(b.body(axum::body::Body::from(body.to_string())).unwrap())
            .await
            .unwrap();
        resp.status().as_u16()
    }

    #[tokio::test]
    async fn full_lifecycle_register_event_heartbeat_unregister() {
        let st = state();
        let app = build_router(st.clone());

        // register
        assert_eq!(
            post_json(
                app.clone(),
                "/report",
                true,
                json!({"type":"register","session_file":"/s.jsonl","pid":7,"cwd":"/p"}),
            )
            .await,
            200
        );
        // event -> working
        assert_eq!(
            post_json(
                app.clone(),
                "/report",
                true,
                json!({"type":"event","session_file":"/s.jsonl","status":"working","detail":null,"model":null,"thinking_level":null,"context_pct":null,"cost":null,"tokens_in":null,"tokens_out":null,"message_count":null,"turn_index":null}),
            ).await,
            200
        );
        // heartbeat
        assert_eq!(
            post_json(
                app.clone(),
                "/report",
                true,
                json!({"type":"heartbeat","session_file":"/s.jsonl"})
            )
            .await,
            200
        );
        // /state видит одну сессию в working
        let resp = app
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .method("GET")
                    .uri("/state")
                    .header("authorization", "Bearer test-token")
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
            .await
            .unwrap();
        let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(v["sessions"].as_array().unwrap().len(), 1);
        assert_eq!(v["sessions"][0]["status"], "working");
        assert_eq!(v["aggregate"]["priority"], "working");
        // unregister
        assert_eq!(
            post_json(
                app.clone(),
                "/report",
                true,
                json!({"type":"unregister","session_file":"/s.jsonl"})
            )
            .await,
            200
        );
        // /state пуст
        let resp = app
            .oneshot(
                axum::http::Request::builder()
                    .method("GET")
                    .uri("/state")
                    .header("authorization", "Bearer test-token")
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
            .await
            .unwrap();
        let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(v["sessions"].as_array().unwrap().len(), 0);
    }
}
