use crate::stats::Stats;
use crate::store::{Report, SessionStore};
use axum::{
    extract::ws::{Message, WebSocket, WebSocketUpgrade},
    extract::State,
    response::IntoResponse,
    routing::{get, post},
    Json, Router,
};
use serde_json::json;
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::{broadcast, Mutex};

#[derive(Clone)]
pub struct HubState {
    pub store: Arc<Mutex<SessionStore>>,
    pub tx: broadcast::Sender<String>, // полный snapshot
    pub stats: Arc<Mutex<Option<Stats>>>,
    pub stats_at: Arc<Mutex<Instant>>,
    pub settings: Arc<Mutex<crate::settings::Settings>>,
}

const STATS_TTL_SECS: u64 = 300;

pub fn build_router(state: HubState) -> Router {
    // CORS: webview живёт на origin http(s)://tauri.localhost, а хаб на 127.0.0.1:48217 —
    // cross-origin fetch без этих заголовков блокируется браузером (WS обходит CORS, fetch — нет).
    let cors = tower_http::cors::CorsLayer::new()
        .allow_origin(tower_http::cors::Any)
        .allow_methods(tower_http::cors::Any)
        .allow_headers(tower_http::cors::Any);
    Router::new()
        .route("/report", post(report))
        .route("/state", get(get_state))
        .route("/stats", get(get_stats))
        .route("/stream", get(stream))
        .layer(cors)
        .with_state(state)
}

async fn report(State(st): State<HubState>, body: Json<serde_json::Value>) -> impl IntoResponse {
    let report: Report = match serde_json::from_value(body.0) {
        Ok(r) => r,
        Err(_) => return (axum::http::StatusCode::BAD_REQUEST, "bad report"),
    };
    let pid_for_merge = match &report {
        Report::Register { pid, .. } => Some(*pid),
        _ => None,
    };
    let view_json = {
        let mut store = st.store.lock().await;
        store.handle_report(report, std::time::Instant::now());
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

async fn get_stats(State(st): State<HubState>) -> impl IntoResponse {
    // Вернуть кеш, если свежий.
    {
        let at = st.stats_at.lock().await;
        if at.elapsed().as_secs() < STATS_TTL_SECS {
            if let Some(s) = st.stats.lock().await.as_ref() {
                return Json(json!({ "stats": s, "cached": true }));
            }
        }
    }
    // Пересчёт в блокирующем пуле (парсинг ~сотен JSONL).
    let (show_cost, prices) = {
        let settings = st.settings.lock().await;
        (settings.show_cost, settings.model_prices.clone())
    };
    let stats = tokio::task::spawn_blocking(move || crate::stats::scan(show_cost, &prices))
        .await
        .unwrap_or_default();
    {
        let mut c = st.stats.lock().await;
        *c = Some(stats.clone());
    }
    *st.stats_at.lock().await = Instant::now();
    Json(json!({ "stats": stats, "cached": false }))
}

async fn stream(ws: WebSocketUpgrade, State(st): State<HubState>) -> impl IntoResponse {
    ws.on_upgrade(|socket| client_loop(socket, st))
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
    while let Ok(msg) = rx.recv().await {
        if socket.send(Message::Text(msg)).await.is_err() {
            break;
        }
    }
}

pub async fn spawn_hub(state: HubState) -> Result<(), std::io::Error> {
    let app = build_router(state);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:48217").await?;
    axum::serve(listener, app).await?;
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
            settings: Arc::new(Mutex::new(crate::settings::Settings::default())),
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
        assert_eq!(resp.status(), 200);
        let resp = app
            .oneshot(
                axum::http::Request::builder()
                    .method("GET")
                    .uri("/state")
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
}
