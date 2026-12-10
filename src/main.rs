use axum::{
    extract::{Path, State, Query, ws::{WebSocketUpgrade, WebSocket}},
    http::{header, StatusCode, Uri},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::{Row, SqlitePool};
use std::{collections::HashMap, net::SocketAddr, path::PathBuf, sync::Arc};
use tokio::sync::{broadcast, RwLock};
use tower_http::{compression::CompressionLayer, cors::CorsLayer, trace::TraceLayer};

#[derive(RustEmbed)]
#[folder = "frontend/dist/"]
struct Assets;

#[derive(Clone)]
struct AppState {
    db: SqlitePool,
    logs: broadcast::Sender<String>,
    server_status: Arc<RwLock<ServerStatus>>,
}

#[derive(Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
struct ServerStatus {
    name: Option<String>,
    motd: Option<String>,
    engine: Option<String>,
    version: Option<String>,
    node: Option<String>,
    address: Option<String>,
    running: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Metrics {
    cpu: f32,
    cpu_max: f32,
    memory_used_gib: f64,
    memory_total_gib: f64,
    disk_used_gib: f64,
    disk_total_gib: f64,
    players_online: usize,
    players_max: usize,
    network_in_mib: f64,
    network_out_mib: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FileEntry {
    name: String,
    is_dir: bool,
    size: u64,
    modified: Option<String>,
}

#[derive(Deserialize)]
struct ActionRequest {
    action: String,
}

#[derive(Deserialize)]
struct FileQuery {
    path: Option<String>,
}

#[tokio::main]
async fn main() {
    let connect = SqliteConnectOptions::new()
        .filename("redstone.db")
        .create_if_missing(true);
    let db = SqlitePoolOptions::new()
        .max_connections(5)
        .connect_with(connect)
        .await
        .expect("failed to open SQLite database");
    sqlx::query("PRAGMA journal_mode=WAL;")
        .execute(&db).await.expect("failed to enable WAL");
    sqlx::query("PRAGMA synchronous=NORMAL;")
        .execute(&db).await.expect("failed to configure SQLite");
    sqlx::query("PRAGMA foreign_keys=ON;")
        .execute(&db).await.expect("failed to enable foreign keys");
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS audit_log (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            action TEXT NOT NULL,
            created_at TEXT NOT NULL
        )",
    ).execute(&db).await.expect("failed to create audit table");

    let (logs, _) = broadcast::channel::<String>(2000);
    let state = AppState {
        db,
        logs,
        server_status: Arc::new(RwLock::new(ServerStatus::default())),
    };

    let app = Router::new()
        .route("/api/server", get(server))
        .route("/api/metrics", get(metrics))
        .route("/api/action", post(action))
        .route("/api/files", get(files))
        .route("/api/players", get(players))
        .route("/api/plugins", get(empty_collection))
        .route("/api/schedules", get(empty_collection))
        .route("/api/backups", get(empty_collection))
        .route("/api/settings", get(settings))
        .route("/api/console/ws", get(console_ws))
        .fallback(static_handler)
        .layer(CompressionLayer::new())
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http())
        .with_state(state);

    let addr = SocketAddr::from(([127, 0, 0, 1], 8080));
    println!("Redstone listening on http://{}", addr);
    let listener = tokio::net::TcpListener::bind(addr).await.unwrap();
    axum::serve(listener, app).await.unwrap();
}

async fn server(State(state): State<AppState>) -> Json<ServerStatus> {
    Json(state.server_status.read().await.clone())
}

async fn metrics() -> Json<Metrics> {
    let mut sys = sysinfo::System::new_all();
    sys.refresh_all();
    let cpus = sys.cpus();
    let cpu = cpus.iter().map(|cpu| cpu.cpu_usage()).sum::<f32>() / cpus.len().max(1) as f32;
    let total = sys.total_memory() as f64 / 1024.0 / 1024.0 / 1024.0;
    let used = sys.used_memory() as f64 / 1024.0 / 1024.0 / 1024.0;
    Json(Metrics {
        cpu,
        cpu_max: cpus.len().max(1) as f32 * 100.0,
        memory_used_gib: used,
        memory_total_gib: total,
        disk_used_gib: 0.0,
        disk_total_gib: 0.0,
        players_online: 0,
        players_max: 0,
        network_in_mib: 0.0,
        network_out_mib: 0.0,
    })
}

async fn action(State(state): State<AppState>, Json(req): Json<ActionRequest>) -> StatusCode {
    let mut status = state.server_status.write().await;
    match req.action.as_str() {
        "start" => {
            status.running = true;
            let _ = state.logs.send("Server start requested".to_string());
            StatusCode::ACCEPTED
        }
        "restart" => {
            status.running = true;
            let _ = state.logs.send("Server restart requested".to_string());
            StatusCode::ACCEPTED
        }
        "stop" | "kill" => {
            status.running = false;
            let _ = state.logs.send("Server stop requested".to_string());
            StatusCode::ACCEPTED
        }
        _ => StatusCode::BAD_REQUEST,
    }
}

async fn console_ws(ws: WebSocketUpgrade, State(state): State<AppState>) -> impl IntoResponse {
    ws.on_upgrade(move |socket| socket_loop(socket, state.logs.subscribe()))
}

async fn socket_loop(mut socket: WebSocket, mut rx: broadcast::Receiver<String>) {
    while let Ok(message) = rx.recv().await {
        if socket.send(axum::extract::ws::Message::Text(message.into())).await.is_err() {
            break;
        }
    }
}

async fn files(Query(query): Query<FileQuery>) -> Json<Vec<FileEntry>> {
    let root = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let relative = query.path.unwrap_or_default();
    let target = root.join(relative.trim_start_matches('/'));
    let entries = match std::fs::read_dir(target) {
        Ok(entries) => entries.filter_map(|entry| entry.ok()).filter_map(|entry| {
            let metadata = entry.metadata().ok()?;
            Some(FileEntry {
                name: entry.file_name().to_string_lossy().to_string(),
                is_dir: metadata.is_dir(),
                size: metadata.len(),
                modified: None,
            })
        }).collect(),
        Err(_) => Vec::new(),
    };
    Json(entries)
}

async fn players() -> Json<Vec<serde_json::Value>> {
    Json(Vec::new())
}

async fn empty_collection() -> Json<Vec<serde_json::Value>> {
    Json(Vec::new())
}

async fn settings(State(state): State<AppState>) -> Json<serde_json::Value> {
    let status = state.server_status.read().await;
    Json(serde_json::json!({
        "server": status,
        "sftp": {"host": null, "username": null}
    }))
}

async fn static_handler(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    let file = if path.is_empty() { "index.html" } else { path };
    match Assets::get(file) {
        Some(content) => (
            [(header::CONTENT_TYPE, content.metadata.mimetype().as_str())],
            content.data.into_owned(),
        ).into_response(),
        None => match Assets::get("index.html") {
            Some(content) => (
                [(header::CONTENT_TYPE, "text/html")],
                content.data.into_owned(),
            ).into_response(),
            None => (StatusCode::NOT_FOUND, "Frontend build missing").into_response(),
        },
    }
}
