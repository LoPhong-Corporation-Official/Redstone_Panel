mod backup;
mod files;
mod server;

use axum::{
    Json, Router,
    extract::{
        Query, State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    http::{StatusCode, Uri, header},
    response::{IntoResponse, Response},
    routing::{delete, get, post},
};
use rust_embed::RustEmbed;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha512};
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use std::{collections::HashMap, net::SocketAddr, path::PathBuf};
use tokio::{io::AsyncWriteExt, sync::broadcast};
use tower_http::{compression::CompressionLayer, trace::TraceLayer};

#[derive(RustEmbed)]
#[folder = "frontend/dist/"]
struct Assets;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ServerQuery {
    server_id: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PathQuery {
    server_id: Option<String>,
    path: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ActionRequest {
    action: String,
    server_id: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ContentRequest {
    server_id: Option<String>,
    path: String,
    content: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RenameRequest {
    server_id: Option<String>,
    from: String,
    to: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CommandRequest {
    server_id: Option<String>,
    command: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BackupRequest {
    server_id: Option<String>,
    name: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ConsoleQuery {
    server_id: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PluginInstallRequest {
    server_id: Option<String>,
    project_id: String,
    game_version: String,
    loader: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PluginQuery {
    server_id: Option<String>,
    name: String,
}

#[derive(Deserialize)]
struct PropertyUpdates(HashMap<String, String>);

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
    process_memory_gib: f64,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let data_dir = PathBuf::from("data");
    std::fs::create_dir_all(&data_dir)?;
    let db_path = data_dir.join("redstone.db");
    let connect = SqliteConnectOptions::new()
        .filename(db_path)
        .create_if_missing(true);
    let db = SqlitePoolOptions::new()
        .max_connections(5)
        .connect_with(connect)
        .await?;
    sqlx::query("PRAGMA journal_mode=WAL").execute(&db).await?;
    sqlx::query("PRAGMA synchronous=NORMAL")
        .execute(&db)
        .await?;
    sqlx::query("PRAGMA foreign_keys=ON").execute(&db).await?;
    sqlx::query("CREATE TABLE IF NOT EXISTS servers(id TEXT PRIMARY KEY, config_json TEXT NOT NULL, created_at TEXT NOT NULL)")
        .execute(&db).await?;
    sqlx::query("CREATE TABLE IF NOT EXISTS audit_log(id INTEGER PRIMARY KEY AUTOINCREMENT, action TEXT NOT NULL, outcome TEXT NOT NULL, created_at TEXT NOT NULL)")
        .execute(&db).await?;
    let (logs, _) = broadcast::channel(2000);
    let state = server::AppState::load(db, logs).await?;
    let startup_state = state.clone();
    let startup_servers: Vec<_> = state.servers.read().await.values().cloned().collect();
    for runtime in startup_servers {
        if runtime.lock().await.config.auto_start_on_app_launch {
            let startup_state = startup_state.clone();
            let runtime = runtime.clone();
            tokio::spawn(async move {
                let id = runtime.lock().await.config.id.clone();
                if let Err(error) = server::start_server(&startup_state, Some(&id)).await {
                    server::record_line(
                        &runtime,
                        &startup_state.logs,
                        format!("[manager] Startup failed: {error}"),
                    )
                    .await;
                }
            });
        }
    }
    let restart_state = state.clone();
    tokio::spawn(async move {
        let mut receiver = restart_state.auto_restart_rx.lock().await;
        while let Some(id) = receiver.recv().await {
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            if let Ok(runtime) = restart_state.resolve(Some(&id)).await {
                if runtime.lock().await.state == "Running" {
                    if let Err(error) = server::stop_server(&restart_state, Some(&id), false).await
                    {
                        server::record_line(
                            &runtime,
                            &restart_state.logs,
                            format!("[manager] Scheduled restart stop failed: {error}"),
                        )
                        .await;
                        continue;
                    }
                }
            }
            if let Err(error) = server::start_server(&restart_state, Some(&id)).await {
                if let Ok(runtime) = restart_state.resolve(Some(&id)).await {
                    server::record_line(
                        &runtime,
                        &restart_state.logs,
                        format!("[manager] Auto-restart failed: {error}"),
                    )
                    .await;
                }
            }
        }
    });

    let app = Router::new()
        .route("/api/servers", get(list_servers).post(create_server))
        .route("/api/servers/{id}", delete(remove_server))
        .route("/api/server", get(get_server).put(update_server))
        .route("/api/metrics", get(metrics))
        .route("/api/action", post(action))
        .route("/api/console", get(console_tail).post(console_command))
        .route("/api/console/ws", get(console_ws))
        .route(
            "/api/files",
            get(list_files).post(create_directory).delete(delete_file),
        )
        .route("/api/files/content", get(read_file).put(write_file))
        .route("/api/files/rename", post(rename_file))
        .route(
            "/api/properties",
            get(get_properties).put(update_properties),
        )
        .route("/api/players", get(players))
        .route("/api/backups", get(list_backups))
        .route("/api/backups/create", post(create_backup))
        .route("/api/backups/restore", post(restore_backup))
        .route("/api/backups/{name}", delete(delete_backup))
        .route("/api/plugins/search", get(search_plugins))
        .route("/api/plugins", get(installed_plugins).delete(remove_plugin))
        .route("/api/plugins/install", post(install_plugin))
        .route("/api/schedules", get(schedules))
        .route("/api/settings", get(settings))
        .route("/api/java", get(detect_java))
        .route("/api/import", get(import_server))
        .fallback(static_handler)
        .layer(CompressionLayer::new())
        .layer(TraceLayer::new_for_http())
        .with_state(state);

    let addr = SocketAddr::from(([127, 0, 0, 1], 8080));
    println!("Redstone listening on http://{addr}");
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}

async fn list_servers(State(state): State<server::AppState>) -> Json<Vec<server::ServerStatus>> {
    let instances: Vec<_> = state.servers.read().await.values().cloned().collect();
    let mut result = Vec::with_capacity(instances.len());
    for instance in instances {
        result.push(instance.lock().await.status());
    }
    Json(result)
}

async fn create_server(
    State(state): State<server::AppState>,
    Json(config): Json<server::ServerConfig>,
) -> Result<Json<server::ServerStatus>, (StatusCode, Json<Value>)> {
    state
        .create_server(config)
        .await
        .map(Json)
        .map_err(api_error)
}

async fn remove_server(
    State(state): State<server::AppState>,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> Result<StatusCode, (StatusCode, Json<Value>)> {
    let runtime = state.resolve(Some(&id)).await.map_err(api_error)?;
    let running = matches!(runtime.lock().await.state.as_str(), "Running" | "Starting");
    if running {
        server::stop_server(&state, Some(&id), false)
            .await
            .map_err(api_error)?;
    }
    state.servers.write().await.remove(&id);
    sqlx::query("DELETE FROM servers WHERE id = ?1")
        .bind(&id)
        .execute(&state.db)
        .await
        .map_err(internal_error)?;
    if *state.selected_server.read().await == Some(id.clone()) {
        *state.selected_server.write().await = state.servers.read().await.keys().next().cloned();
    }
    audit(&state, "server.delete", "ok").await;
    Ok(StatusCode::NO_CONTENT)
}

async fn get_server(
    State(state): State<server::AppState>,
    Query(query): Query<ServerQuery>,
) -> Result<Json<server::ServerStatus>, (StatusCode, Json<Value>)> {
    let runtime = state
        .resolve(query.server_id.as_deref())
        .await
        .map_err(api_error)?;
    Ok(Json(runtime.lock().await.status()))
}

async fn update_server(
    State(state): State<server::AppState>,
    Query(query): Query<ServerQuery>,
    Json(mut config): Json<server::ServerConfig>,
) -> Result<Json<server::ServerStatus>, (StatusCode, Json<Value>)> {
    let runtime = state
        .resolve(query.server_id.as_deref().or_else(|| {
            if config.id.is_empty() {
                None
            } else {
                Some(config.id.as_str())
            }
        }))
        .await
        .map_err(api_error)?;
    let mut current = runtime.lock().await;
    if current.state == "Running" || current.state == "Stopping" {
        return Err(api_error(anyhow::anyhow!(
            "Stop the server before changing its configuration"
        )));
    }
    config.id = current.config.id.clone();
    if config.name.trim().is_empty()
        || config.min_memory_mb == 0
        || config.min_memory_mb > config.max_memory_mb
    {
        return Err(api_error(anyhow::anyhow!("Invalid server configuration")));
    }
    state.persist_config(&config).await.map_err(api_error)?;
    current.config = config;
    Ok(Json(current.status()))
}

async fn action(
    State(state): State<server::AppState>,
    Json(req): Json<ActionRequest>,
) -> Result<StatusCode, (StatusCode, Json<Value>)> {
    let result: anyhow::Result<()> = match req.action.as_str() {
        "start" => server::start_server(&state, req.server_id.as_deref()).await,
        "stop" => server::stop_server(&state, req.server_id.as_deref(), false).await,
        "kill" => server::stop_server(&state, req.server_id.as_deref(), true).await,
        "tunnelStart" => server::start_tunnel(&state, req.server_id.as_deref()).await,
        "tunnelStop" => server::stop_tunnel(&state, req.server_id.as_deref()).await,
        "restart" => restart_server(&state, req.server_id.as_deref()).await,
        _ => Err(anyhow::anyhow!("Unsupported server action")),
    };
    result.map_err(api_error)?;
    audit(&state, &format!("server.{}", req.action), "ok").await;
    Ok(StatusCode::ACCEPTED)
}

async fn restart_server(state: &server::AppState, id: Option<&str>) -> anyhow::Result<()> {
    let runtime = state.resolve(id).await?;
    let running = runtime.lock().await.state == "Running";
    if running {
        server::stop_server(state, id, false).await?;
    }
    server::start_server(state, id).await
}

async fn console_command(
    State(state): State<server::AppState>,
    Json(req): Json<CommandRequest>,
) -> Result<StatusCode, (StatusCode, Json<Value>)> {
    send_command(&state, req.server_id.as_deref(), &req.command)
        .await
        .map_err(api_error)?;
    Ok(StatusCode::ACCEPTED)
}

async fn console_tail(
    State(state): State<server::AppState>,
    Query(query): Query<ConsoleQuery>,
) -> Result<Json<Vec<String>>, (StatusCode, Json<Value>)> {
    let runtime = state
        .resolve(query.server_id.as_deref())
        .await
        .map_err(api_error)?;
    let lines = runtime.lock().await.console.iter().cloned().collect();
    Ok(Json(lines))
}

async fn send_command(
    state: &server::AppState,
    id: Option<&str>,
    command: &str,
) -> anyhow::Result<()> {
    if command.trim().is_empty() || command.len() > 512 || command.chars().any(|c| c.is_control()) {
        anyhow::bail!("Command must be one printable line (maximum 512 bytes)");
    }
    let runtime = state.resolve(id).await?;
    let stdin = {
        let server = runtime.lock().await;
        if server.state != "Running" {
            anyhow::bail!("Server is not running");
        }
        server
            .stdin
            .clone()
            .ok_or_else(|| anyhow::anyhow!("Server console is unavailable"))?
    };
    let mut stdin = stdin.lock().await;
    stdin.write_all(command.trim().as_bytes()).await?;
    stdin.write_all(b"\n").await?;
    stdin.flush().await?;
    server::record_line(&runtime, &state.logs, format!("> {}", command.trim())).await;
    Ok(())
}

async fn console_ws(
    ws: WebSocketUpgrade,
    State(state): State<server::AppState>,
    Query(query): Query<ConsoleQuery>,
    headers: axum::http::HeaderMap,
) -> Result<impl IntoResponse, (StatusCode, Json<Value>)> {
    if let Some(origin) = headers
        .get(header::ORIGIN)
        .and_then(|value| value.to_str().ok())
    {
        let host = headers
            .get(header::HOST)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default();
        let parsed_origin = url::Url::parse(origin).map_err(|_| {
            (
                StatusCode::FORBIDDEN,
                Json(json!({"error":"Invalid request origin"})),
            )
        })?;
        let request_host = url::Url::parse(&format!("http://{}", host)).map_err(|_| {
            (
                StatusCode::FORBIDDEN,
                Json(json!({"error":"Invalid request host"})),
            )
        })?;
        if parsed_origin.scheme() != "http"
            || parsed_origin.path() != "/"
            || parsed_origin.query().is_some()
            || parsed_origin.fragment().is_some()
            || parsed_origin.host_str() != request_host.host_str()
            || parsed_origin.port_or_known_default() != request_host.port_or_known_default()
        {
            return Err((
                StatusCode::FORBIDDEN,
                Json(json!({"error":"Cross-origin console connection denied"})),
            ));
        }
    }
    let runtime = state
        .resolve(query.server_id.as_deref())
        .await
        .map_err(api_error)?;
    let id = runtime.lock().await.config.id.clone();
    Ok(ws.on_upgrade(move |socket| console_socket(socket, state.logs.subscribe(), state, id)))
}

async fn console_socket(
    mut socket: WebSocket,
    mut rx: broadcast::Receiver<server::ConsoleEvent>,
    state: server::AppState,
    id: String,
) {
    loop {
        tokio::select! {
            received = rx.recv() => match received {
                Ok(event) if event.server_id == id => {
                    if let Ok(text) = serde_json::to_string(&event) {
                        if socket.send(Message::Text(text.into())).await.is_err() { break; }
                    }
                }
                Ok(_) | Err(broadcast::error::RecvError::Lagged(_)) => {}
                Err(broadcast::error::RecvError::Closed) => break,
            },
            message = socket.recv() => match message {
                Some(Ok(Message::Text(text))) => {
                    let request: Result<CommandRequest, _> = serde_json::from_str(&text);
                    match request {
                        Ok(request) => {
                            if let Err(error) = send_command(&state, Some(&id), &request.command).await {
                                let _ = socket.send(Message::Text(json!({"error": error.to_string()}).to_string().into())).await;
                            }
                        }
                        Err(error) => {
                            let _ = socket.send(Message::Text(json!({"error": error.to_string()}).to_string().into())).await;
                        }
                    }
                }
                Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                _ => {}
            }
        }
    }
}

async fn metrics(
    State(state): State<server::AppState>,
    Query(query): Query<ServerQuery>,
) -> Result<Json<Metrics>, (StatusCode, Json<Value>)> {
    let runtime = state
        .resolve(query.server_id.as_deref())
        .await
        .map_err(api_error)?;
    let (config, pid, online) = {
        let server = runtime.lock().await;
        (
            server.config.clone(),
            server.pid,
            server.online_players.len(),
        )
    };
    let mut collector = state.metrics.lock().await;
    collector.system.refresh_all();
    collector.disks.refresh(true);
    collector.networks.refresh(true);
    let process = pid.and_then(|pid| collector.system.process(sysinfo::Pid::from_u32(pid)));
    let (process_cpu, process_memory) = process
        .map(|p| (p.cpu_usage(), p.memory()))
        .unwrap_or((0.0, 0));
    let disk = collector
        .disks
        .iter()
        .filter(|disk| config.directory.starts_with(disk.mount_point()))
        .max_by_key(|disk| disk.mount_point().components().count());
    let disk_total = disk.map(|d| d.total_space()).unwrap_or(0);
    let disk_available = disk.map(|d| d.available_space()).unwrap_or(0);
    let received: u64 = collector
        .networks
        .iter()
        .map(|(_, data)| data.received())
        .sum();
    let transmitted: u64 = collector
        .networks
        .iter()
        .map(|(_, data)| data.transmitted())
        .sum();
    let now = std::time::Instant::now();
    let (network_in_mib, network_out_mib) = collector
        .last_network
        .replace((received, transmitted, now))
        .map(|(old_in, old_out, old_time)| {
            let seconds = now.duration_since(old_time).as_secs_f64().max(0.001);
            (
                (received.saturating_sub(old_in) as f64 / seconds / 1024.0_f64.powi(2)),
                (transmitted.saturating_sub(old_out) as f64 / seconds / 1024.0_f64.powi(2)),
            )
        })
        .unwrap_or((0.0, 0.0));
    let properties = read_properties(&config).map_err(api_error)?;
    let players_max = properties
        .get("max-players")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    Ok(Json(Metrics {
        cpu: process_cpu,
        cpu_max: collector.system.cpus().len().max(1) as f32 * 100.0,
        memory_used_gib: collector.system.used_memory() as f64 / 1024_f64.powi(3),
        memory_total_gib: collector.system.total_memory() as f64 / 1024_f64.powi(3),
        disk_used_gib: disk_total.saturating_sub(disk_available) as f64 / 1024_f64.powi(3),
        disk_total_gib: disk_total as f64 / 1024_f64.powi(3),
        players_online: online,
        players_max,
        network_in_mib,
        network_out_mib,
        process_memory_gib: process_memory as f64 / 1024_f64.powi(3),
    }))
}

async fn list_files(
    State(state): State<server::AppState>,
    Query(query): Query<PathQuery>,
) -> Result<Json<Vec<files::FileEntry>>, (StatusCode, Json<Value>)> {
    let config = state
        .resolve(query.server_id.as_deref())
        .await
        .map_err(api_error)?
        .lock()
        .await
        .config
        .clone();
    files::list(&config, query.path.as_deref().unwrap_or(""))
        .map(Json)
        .map_err(api_error)
}

async fn read_file(
    State(state): State<server::AppState>,
    Query(query): Query<PathQuery>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let config = state
        .resolve(query.server_id.as_deref())
        .await
        .map_err(api_error)?
        .lock()
        .await
        .config
        .clone();
    let content = files::read(
        &config,
        query
            .path
            .as_deref()
            .ok_or_else(|| api_error(anyhow::anyhow!("Missing path")))?,
    )
    .map_err(api_error)?;
    Ok(Json(json!({"content": content})))
}

async fn write_file(
    State(state): State<server::AppState>,
    Json(req): Json<ContentRequest>,
) -> Result<StatusCode, (StatusCode, Json<Value>)> {
    let config = state
        .resolve(req.server_id.as_deref())
        .await
        .map_err(api_error)?
        .lock()
        .await
        .config
        .clone();
    files::write(&config, &req.path, req.content.as_bytes()).map_err(api_error)?;
    audit(&state, "file.write", "ok").await;
    Ok(StatusCode::NO_CONTENT)
}

async fn create_directory(
    State(state): State<server::AppState>,
    Json(req): Json<PathQuery>,
) -> Result<StatusCode, (StatusCode, Json<Value>)> {
    let config = state
        .resolve(req.server_id.as_deref())
        .await
        .map_err(api_error)?
        .lock()
        .await
        .config
        .clone();
    files::create_directory(
        &config,
        req.path
            .as_deref()
            .ok_or_else(|| api_error(anyhow::anyhow!("Missing path")))?,
    )
    .map_err(api_error)?;
    Ok(StatusCode::CREATED)
}

async fn delete_file(
    State(state): State<server::AppState>,
    Query(query): Query<PathQuery>,
) -> Result<StatusCode, (StatusCode, Json<Value>)> {
    let config = state
        .resolve(query.server_id.as_deref())
        .await
        .map_err(api_error)?
        .lock()
        .await
        .config
        .clone();
    files::delete(
        &config,
        query
            .path
            .as_deref()
            .ok_or_else(|| api_error(anyhow::anyhow!("Missing path")))?,
    )
    .map_err(api_error)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn rename_file(
    State(state): State<server::AppState>,
    Json(req): Json<RenameRequest>,
) -> Result<StatusCode, (StatusCode, Json<Value>)> {
    let config = state
        .resolve(req.server_id.as_deref())
        .await
        .map_err(api_error)?
        .lock()
        .await
        .config
        .clone();
    files::rename(&config, &req.from, &req.to).map_err(api_error)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn get_properties(
    State(state): State<server::AppState>,
    Query(query): Query<ServerQuery>,
) -> Result<Json<HashMap<String, String>>, (StatusCode, Json<Value>)> {
    let config = state
        .resolve(query.server_id.as_deref())
        .await
        .map_err(api_error)?
        .lock()
        .await
        .config
        .clone();
    read_properties(&config).map(Json).map_err(api_error)
}

async fn update_properties(
    State(state): State<server::AppState>,
    Query(query): Query<ServerQuery>,
    Json(updates): Json<PropertyUpdates>,
) -> Result<StatusCode, (StatusCode, Json<Value>)> {
    let runtime = state
        .resolve(query.server_id.as_deref())
        .await
        .map_err(api_error)?;
    if runtime.lock().await.state == "Running" {
        return Err(api_error(anyhow::anyhow!(
            "Stop the server before editing server.properties"
        )));
    }
    let config = runtime.lock().await.config.clone();
    let mut lines = read_properties_content(&config)
        .map_err(api_error)?
        .lines()
        .map(str::to_string)
        .collect::<Vec<_>>();
    for (key, value) in updates.0 {
        if key.is_empty()
            || key.chars().any(|c| !c.is_ascii_alphanumeric() && c != '-')
            || value.contains(['\n', '\r'])
        {
            return Err(api_error(anyhow::anyhow!("Invalid property key or value")));
        }
        if let Some(line) = lines.iter_mut().find(|line| {
            line.split_once('=')
                .map(|(k, _)| k.trim() == key)
                .unwrap_or(false)
        }) {
            *line = format!("{key}={value}");
        } else {
            lines.push(format!("{key}={value}"));
        }
    }
    files::write(
        &config,
        "server.properties",
        format!("{}\n", lines.join("\n")).as_bytes(),
    )
    .map_err(api_error)?;
    Ok(StatusCode::NO_CONTENT)
}

fn read_properties(config: &server::ServerConfig) -> anyhow::Result<HashMap<String, String>> {
    let content = read_properties_content(config)?;
    Ok(content
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                return None;
            }
            let (key, value) = line.split_once('=')?;
            Some((key.trim().to_string(), value.to_string()))
        })
        .collect())
}

fn read_properties_content(config: &server::ServerConfig) -> anyhow::Result<String> {
    files::read(config, "server.properties").or_else(|e| {
        if e.downcast_ref::<std::io::Error>().map(|io| io.kind())
            == Some(std::io::ErrorKind::NotFound)
        {
            Ok(String::new())
        } else {
            Err(e)
        }
    })
}

async fn players(
    State(state): State<server::AppState>,
    Query(query): Query<ServerQuery>,
) -> Result<Json<Vec<Value>>, (StatusCode, Json<Value>)> {
    let runtime = state
        .resolve(query.server_id.as_deref())
        .await
        .map_err(api_error)?;
    let names = runtime.lock().await.online_players.clone();
    let config = runtime.lock().await.config.clone();
    let cache_path = config.directory.join("usercache.json");
    let cache: Vec<Value> = tokio::fs::read_to_string(cache_path)
        .await
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    let result = names
        .into_iter()
        .map(|name| {
            let uuid = cache
                .iter()
                .find(|entry| {
                    entry["name"]
                        .as_str()
                        .map(|v| v.eq_ignore_ascii_case(&name))
                        .unwrap_or(false)
                })
                .and_then(|entry| entry["uuid"].as_str())
                .map(str::to_string);
            json!({"name": name, "uuid": uuid, "online": true})
        })
        .collect();
    Ok(Json(result))
}

async fn list_backups(
    State(state): State<server::AppState>,
    Query(query): Query<ServerQuery>,
) -> Result<Json<Vec<backup::BackupInfo>>, (StatusCode, Json<Value>)> {
    let config = state
        .resolve(query.server_id.as_deref())
        .await
        .map_err(api_error)?
        .lock()
        .await
        .config
        .clone();
    tokio::task::spawn_blocking(move || backup::list(&config))
        .await
        .map_err(internal_error)?
        .map(Json)
        .map_err(api_error)
}

async fn create_backup(
    State(state): State<server::AppState>,
    Json(req): Json<BackupRequest>,
) -> Result<Json<backup::BackupInfo>, (StatusCode, Json<Value>)> {
    let runtime = state
        .resolve(req.server_id.as_deref())
        .await
        .map_err(api_error)?;
    let (config, stdin, running) = {
        let server = runtime.lock().await;
        (
            server.config.clone(),
            server.stdin.clone(),
            server.state == "Running",
        )
    };
    if running {
        if let Some(stdin) = &stdin {
            let mut input = stdin.lock().await;
            input
                .write_all(b"save-off\nsave-all flush\n")
                .await
                .map_err(internal_error)?;
            input.flush().await.map_err(internal_error)?;
        }
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    }
    let result = tokio::task::spawn_blocking(move || backup::create(&config))
        .await
        .map_err(internal_error)?;
    if running {
        if let Some(stdin) = stdin {
            let mut input = stdin.lock().await;
            input
                .write_all(b"save-on\n")
                .await
                .map_err(internal_error)?;
            input.flush().await.map_err(internal_error)?;
        }
    }
    let result = result.map_err(api_error)?;
    audit(&state, "backup.create", "ok").await;
    Ok(Json(result))
}

async fn restore_backup(
    State(state): State<server::AppState>,
    Json(req): Json<BackupRequest>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let id = req.server_id.as_deref();
    let runtime = state.resolve(id).await.map_err(api_error)?;
    if runtime.lock().await.state == "Running" {
        return Err(api_error(anyhow::anyhow!(
            "Stop the server before restoring a backup"
        )));
    }
    let config = runtime.lock().await.config.clone();
    let name = req
        .name
        .ok_or_else(|| api_error(anyhow::anyhow!("Missing backup name")))?;
    let result = tokio::task::spawn_blocking(move || backup::restore(&config, &name))
        .await
        .map_err(internal_error)?
        .map_err(api_error)?;
    audit(&state, "backup.restore", "ok").await;
    Ok(Json(json!({"success": true, "safetyBackupPath": result})))
}

async fn delete_backup(
    State(state): State<server::AppState>,
    Query(query): Query<ServerQuery>,
    axum::extract::Path(name): axum::extract::Path<String>,
) -> Result<StatusCode, (StatusCode, Json<Value>)> {
    let config = state
        .resolve(query.server_id.as_deref())
        .await
        .map_err(api_error)?
        .lock()
        .await
        .config
        .clone();
    tokio::task::spawn_blocking(move || backup::delete(&config, &name))
        .await
        .map_err(internal_error)?
        .map_err(api_error)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn installed_plugins(
    State(state): State<server::AppState>,
    Query(query): Query<ServerQuery>,
) -> Result<Json<Vec<Value>>, (StatusCode, Json<Value>)> {
    let config = state
        .resolve(query.server_id.as_deref())
        .await
        .map_err(api_error)?
        .lock()
        .await
        .config
        .clone();
    let directory = config.directory.join("plugins");
    if !directory.exists() {
        return Ok(Json(Vec::new()));
    }
    let entries = files::list(&config, "plugins")
        .map_err(api_error)?
        .into_iter()
        .filter(|entry| {
            !entry.is_dir
                && PathBuf::from(&entry.name)
                    .extension()
                    .and_then(|s| s.to_str())
                    .map(|e| matches!(e, "jar" | "zip"))
                    .unwrap_or(false)
        })
        .map(|entry| json!({"name": entry.name, "size": entry.size, "installed": true}))
        .collect();
    Ok(Json(entries))
}

async fn remove_plugin(
    State(state): State<server::AppState>,
    Query(query): Query<PluginQuery>,
) -> Result<StatusCode, (StatusCode, Json<Value>)> {
    if PathBuf::from(&query.name)
        .extension()
        .and_then(|s| s.to_str())
        != Some("jar")
    {
        return Err(api_error(anyhow::anyhow!(
            "Only plugin JAR files can be removed here"
        )));
    }
    let config = state
        .resolve(query.server_id.as_deref())
        .await
        .map_err(api_error)?
        .lock()
        .await
        .config
        .clone();
    files::delete(&config, &format!("plugins/{}", query.name)).map_err(api_error)?;
    audit(&state, "plugin.remove", "ok").await;
    Ok(StatusCode::NO_CONTENT)
}

async fn search_plugins(
    Query(params): Query<HashMap<String, String>>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let query = params.get("query").map(String::as_str).unwrap_or("");
    let game_version = params.get("gameVersion").map(String::as_str).unwrap_or("");
    let loader = params.get("loader").map(String::as_str).unwrap_or("paper");
    let facets = if game_version.is_empty() {
        json!([["project_type:plugin"], [format!("categories:{loader}")]]).to_string()
    } else {
        json!([
            ["project_type:plugin"],
            [format!("versions:{game_version}")],
            [format!("categories:{loader}")]
        ])
        .to_string()
    };
    let url = "https://api.modrinth.com/v2/search";
    let request = reqwest::Client::new().get(url).query(&[
        ("query", query),
        ("limit", "20"),
        ("facets", &facets),
    ]);
    let response = request
        .header("User-Agent", "RedstonePanel/0.1 (server manager)")
        .send()
        .await
        .map_err(internal_error)?;
    let status = response.status();
    if !status.is_success() {
        return Err((
            StatusCode::BAD_GATEWAY,
            Json(json!({"error": format!("Modrinth returned {status}")})),
        ));
    }
    response.json().await.map(Json).map_err(internal_error)
}

async fn install_plugin(
    State(state): State<server::AppState>,
    Json(req): Json<PluginInstallRequest>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    if req.project_id.is_empty()
        || !req
            .project_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(api_error(anyhow::anyhow!("Invalid Modrinth project id")));
    }
    let runtime = state
        .resolve(req.server_id.as_deref())
        .await
        .map_err(api_error)?;
    let config = runtime.lock().await.config.clone();
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= 5 {
                return attempt.stop();
            }
            if trusted_modrinth_url(attempt.url()) {
                attempt.follow()
            } else {
                attempt.stop()
            }
        }))
        .build()
        .map_err(internal_error)?;
    let versions_url = format!(
        "https://api.modrinth.com/v2/project/{}/version",
        req.project_id
    );
    let versions: Vec<Value> = client
        .get(versions_url)
        .query(&[
            ("game_versions", json!([req.game_version]).to_string()),
            ("loaders", json!([req.loader]).to_string()),
        ])
        .header("User-Agent", "RedstonePanel/0.1 (server manager)")
        .send()
        .await
        .map_err(internal_error)?
        .error_for_status()
        .map_err(internal_error)?
        .json()
        .await
        .map_err(internal_error)?;
    let version = versions
        .iter()
        .find(|version| version["version_type"] == "release")
        .or_else(|| versions.first())
        .ok_or_else(|| api_error(anyhow::anyhow!("No compatible plugin version found")))?;
    let files = version["files"].as_array().ok_or_else(|| {
        api_error(anyhow::anyhow!(
            "Modrinth version has no downloadable files"
        ))
    })?;
    let file = files
        .iter()
        .find(|file| file["primary"] == true)
        .or_else(|| files.first())
        .ok_or_else(|| {
            api_error(anyhow::anyhow!(
                "Modrinth version has no downloadable files"
            ))
        })?;
    let download_url = file["url"]
        .as_str()
        .ok_or_else(|| api_error(anyhow::anyhow!("Modrinth file has no URL")))?;
    let download_url = url::Url::parse(download_url).map_err(|error| api_error(error.into()))?;
    if !trusted_modrinth_url(&download_url) {
        return Err(api_error(anyhow::anyhow!("Untrusted plugin download URL")));
    }
    let filename = file["filename"]
        .as_str()
        .ok_or_else(|| api_error(anyhow::anyhow!("Modrinth file has no filename")))?;
    let filename_path = PathBuf::from(filename);
    if filename_path.components().count() != 1
        || filename_path.file_name().and_then(|n| n.to_str()) != Some(filename)
        || filename_path.extension().and_then(|s| s.to_str()) != Some("jar")
    {
        return Err(api_error(anyhow::anyhow!("Unsafe plugin filename")));
    }
    let mut response = client
        .get(download_url)
        .header("User-Agent", "RedstonePanel/0.1 (server manager)")
        .send()
        .await
        .map_err(internal_error)?
        .error_for_status()
        .map_err(internal_error)?;
    if response
        .content_length()
        .map(|length| length > 200 * 1024 * 1024)
        .unwrap_or(false)
    {
        return Err(api_error(anyhow::anyhow!(
            "Plugin archive exceeds the 200 MiB limit"
        )));
    }
    const MAX_PLUGIN_BYTES: usize = 200 * 1024 * 1024;
    let mut data = Vec::with_capacity(
        response
            .content_length()
            .map(|length| length.min(MAX_PLUGIN_BYTES as u64) as usize)
            .unwrap_or(0),
    );
    while let Some(chunk) = response.chunk().await.map_err(internal_error)? {
        if data.len().saturating_add(chunk.len()) > MAX_PLUGIN_BYTES {
            return Err(api_error(anyhow::anyhow!(
                "Plugin archive exceeds the 200 MiB limit"
            )));
        }
        data.extend_from_slice(&chunk);
    }
    let expected_hash = file["hashes"]["sha512"]
        .as_str()
        .ok_or_else(|| api_error(anyhow::anyhow!("Modrinth file has no SHA-512 hash")))?;
    let actual_hash = format!("{:x}", Sha512::digest(&data));
    if !actual_hash.eq_ignore_ascii_case(expected_hash) {
        return Err(api_error(anyhow::anyhow!(
            "Plugin SHA-512 verification failed"
        )));
    }
    files::write(&config, &format!("plugins/{filename}"), &data).map_err(api_error)?;
    audit(&state, "plugin.install", "ok").await;
    Ok(Json(json!({"filename": filename, "restartRequired": true})))
}

fn trusted_modrinth_url(url: &url::Url) -> bool {
    url.scheme() == "https"
        && url
            .host_str()
            .map(|host| host == "modrinth.com" || host.ends_with(".modrinth.com"))
            .unwrap_or(false)
}

async fn schedules(State(state): State<server::AppState>) -> Json<Vec<Value>> {
    let instances: Vec<_> = state.servers.read().await.values().cloned().collect();
    let mut schedules = Vec::new();
    for runtime in instances {
        let server = runtime.lock().await;
        if server.config.scheduled_restart.enabled {
            schedules.push(json!({
                "serverId": server.config.id,
                "serverName": server.config.name,
                "enabled": true,
                "intervalHours": server.config.scheduled_restart.interval_hours
            }));
        }
    }
    Json(schedules)
}

async fn settings(
    State(state): State<server::AppState>,
    Query(query): Query<ServerQuery>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let runtime = state
        .resolve(query.server_id.as_deref())
        .await
        .map_err(api_error)?;
    let server = runtime.lock().await;
    Ok(Json(
        json!({"server": server.config.clone(), "sftp": {"host": null, "username": null}}),
    ))
}

async fn detect_java() -> Json<Vec<Value>> {
    let mut candidates = Vec::new();
    if let Some(home) = std::env::var_os("JAVA_HOME") {
        candidates.push(PathBuf::from(home).join("bin").join(if cfg!(windows) {
            "java.exe"
        } else {
            "java"
        }));
    }
    for path in std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()) {
        candidates.push(path.join(if cfg!(windows) { "java.exe" } else { "java" }));
    }
    candidates.sort();
    candidates.dedup();
    Json(
        candidates
            .into_iter()
            .filter(|path| path.is_file())
            .map(|path| json!({"path": path}))
            .collect(),
    )
}

async fn import_server(
    Query(query): Query<HashMap<String, String>>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let dir = query
        .get("path")
        .ok_or_else(|| api_error(anyhow::anyhow!("Missing server directory")))?;
    let dir = PathBuf::from(dir).canonicalize().map_err(internal_error)?;
    let entries = std::fs::read_dir(&dir).map_err(internal_error)?;
    let jar = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .find(|path| {
            path.extension()
                .and_then(|s| s.to_str())
                .map(|s| s.eq_ignore_ascii_case("jar"))
                .unwrap_or(false)
                && !path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_lowercase()
                    .contains("installer")
        })
        .ok_or_else(|| api_error(anyhow::anyhow!("No server JAR found in this directory")))?;
    let filename = jar
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    let engine = [
        "paper", "purpur", "folia", "spigot", "bukkit", "fabric", "forge",
    ]
    .into_iter()
    .find(|name| filename.contains(name))
    .unwrap_or("vanilla");
    let port = std::fs::read_to_string(dir.join("server.properties"))
        .ok()
        .and_then(|content| {
            content.lines().find_map(|line| {
                line.strip_prefix("server-port=")
                    .and_then(|p| p.parse::<u16>().ok())
            })
        })
        .unwrap_or(25565);
    Ok(Json(
        json!({"directory": dir, "serverJar": jar, "serverType": engine, "port": port}),
    ))
}

async fn audit(state: &server::AppState, action: &str, outcome: &str) {
    if let Err(error) = sqlx::query(
        "INSERT INTO audit_log(action, outcome, created_at) VALUES(?1, ?2, datetime('now'))",
    )
    .bind(action)
    .bind(outcome)
    .execute(&state.db)
    .await
    {
        eprintln!("Failed to write audit log: {error}");
    }
}

fn api_error(error: anyhow::Error) -> (StatusCode, Json<Value>) {
    let message = error.to_string();
    let status = if message.contains("not found") || message.contains("does not exist") {
        StatusCode::NOT_FOUND
    } else {
        StatusCode::BAD_REQUEST
    };
    (status, Json(json!({"error": message})))
}

fn internal_error(error: impl std::fmt::Display) -> (StatusCode, Json<Value>) {
    eprintln!("Redstone request failed: {error}");
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(json!({"error": "Internal server error"})),
    )
}

async fn static_handler(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    let file = if path.is_empty() { "index.html" } else { path };
    match Assets::get(file) {
        Some(content) => (
            [(
                header::CONTENT_TYPE,
                mime_guess::from_path(file)
                    .first_or_octet_stream()
                    .essence_str(),
            )],
            content.data.into_owned(),
        )
            .into_response(),
        None => match Assets::get("index.html") {
            Some(content) => (
                [(header::CONTENT_TYPE, "text/html")],
                content.data.into_owned(),
            )
                .into_response(),
            None => (StatusCode::NOT_FOUND, "Frontend build missing").into_response(),
        },
    }
}
