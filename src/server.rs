use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;
use std::{
    collections::{HashMap, VecDeque},
    path::PathBuf,
    sync::Arc,
    time::Instant,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncRead, AsyncWriteExt, BufReader},
    process::{ChildStdin, Command},
    sync::{Mutex, RwLock, broadcast, mpsc, oneshot},
};
use uuid::Uuid;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerConfig {
    #[serde(default)]
    pub id: String,
    #[serde(default = "default_name")]
    pub name: String,
    #[serde(default)]
    pub directory: PathBuf,
    #[serde(default)]
    pub server_jar: PathBuf,
    #[serde(default = "default_java")]
    pub java_executable: PathBuf,
    #[serde(default = "default_engine")]
    pub server_type: String,
    #[serde(default)]
    pub minecraft_version: String,
    #[serde(default = "default_min_memory")]
    pub min_memory_mb: u64,
    #[serde(default = "default_max_memory")]
    pub max_memory_mb: u64,
    #[serde(default = "default_port")]
    pub port: u16,
    #[serde(default)]
    pub auto_restart: bool,
    #[serde(default)]
    pub auto_backup: bool,
    #[serde(default)]
    pub auto_start_on_app_launch: bool,
    #[serde(default)]
    pub extra_jvm_args: String,
    #[serde(default)]
    pub extra_server_args: String,
    #[serde(default = "default_backup_interval")]
    pub auto_backup_interval_minutes: u64,
    #[serde(default = "default_retention")]
    pub backup_retention: usize,
    #[serde(default = "default_stop_timeout")]
    pub stop_timeout_seconds: u64,
    #[serde(default)]
    pub scheduled_restart: ScheduledRestartConfig,
    #[serde(default)]
    pub tunnel: TunnelConfig,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScheduledRestartConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_restart_interval")]
    pub interval_hours: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TunnelConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub executable_path: PathBuf,
    #[serde(default)]
    pub arguments: String,
    #[serde(default)]
    pub auto_start_with_server: bool,
}

fn default_name() -> String {
    "Untitled Server".to_string()
}
fn default_java() -> PathBuf {
    PathBuf::from("java")
}
fn default_engine() -> String {
    "Vanilla".to_string()
}
fn default_min_memory() -> u64 {
    1024
}
fn default_max_memory() -> u64 {
    2048
}
fn default_port() -> u16 {
    25565
}
fn default_backup_interval() -> u64 {
    60
}
fn default_retention() -> usize {
    10
}
fn default_stop_timeout() -> u64 {
    30
}
fn default_restart_interval() -> u64 {
    24
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerStatus {
    pub id: String,
    pub name: String,
    pub motd: Option<String>,
    pub engine: String,
    pub version: String,
    pub node: String,
    pub address: String,
    pub state: String,
    pub running: bool,
    pub pid: Option<u32>,
    pub uptime_seconds: u64,
    pub online_players: Vec<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConsoleEvent {
    pub server_id: String,
    pub line: String,
    pub state: String,
}

pub struct RuntimeServer {
    pub config: ServerConfig,
    pub state: String,
    pub pid: Option<u32>,
    pub started_at: Option<Instant>,
    pub console: VecDeque<String>,
    pub online_players: Vec<String>,
    pub stdin: Option<Arc<Mutex<ChildStdin>>>,
    pub kill: Option<oneshot::Sender<()>>,
    pub tunnel_pid: Option<u32>,
    pub tunnel_kill: Option<oneshot::Sender<()>>,
    pub stop_requested: bool,
    pub restarts: VecDeque<Instant>,
}

impl RuntimeServer {
    pub fn status(&self) -> ServerStatus {
        ServerStatus {
            id: self.config.id.clone(),
            name: self.config.name.clone(),
            motd: None,
            engine: self.config.server_type.clone(),
            version: self.config.minecraft_version.clone(),
            node: "local-node".to_string(),
            address: format!("0.0.0.0:{}", self.config.port),
            state: self.state.clone(),
            running: self.state == "Running",
            pid: self.pid,
            uptime_seconds: self.started_at.map(|t| t.elapsed().as_secs()).unwrap_or(0),
            online_players: self.online_players.clone(),
        }
    }
}

#[derive(Clone)]
pub struct AppState {
    pub db: SqlitePool,
    pub servers: Arc<RwLock<HashMap<String, Arc<Mutex<RuntimeServer>>>>>,
    pub selected_server: Arc<RwLock<Option<String>>>,
    pub logs: broadcast::Sender<ConsoleEvent>,
    pub auto_restart_tx: mpsc::Sender<String>,
    pub auto_restart_rx: Arc<Mutex<mpsc::Receiver<String>>>,
    pub metrics: Arc<Mutex<MetricsCollector>>,
}

pub struct MetricsCollector {
    pub system: sysinfo::System,
    pub disks: sysinfo::Disks,
    pub networks: sysinfo::Networks,
    pub last_network: Option<(u64, u64, Instant)>,
}

impl AppState {
    pub async fn load(
        db: SqlitePool,
        logs: broadcast::Sender<ConsoleEvent>,
    ) -> anyhow::Result<Self> {
        let (auto_restart_tx, auto_restart_rx) = mpsc::channel(32);
        let state = Self {
            db,
            servers: Arc::new(RwLock::new(HashMap::new())),
            selected_server: Arc::new(RwLock::new(None)),
            logs,
            auto_restart_tx,
            auto_restart_rx: Arc::new(Mutex::new(auto_restart_rx)),
            metrics: Arc::new(Mutex::new(MetricsCollector {
                system: sysinfo::System::new_all(),
                disks: sysinfo::Disks::new_with_refreshed_list(),
                networks: sysinfo::Networks::new_with_refreshed_list(),
                last_network: None,
            })),
        };
        let rows = sqlx::query("SELECT config_json FROM servers ORDER BY created_at")
            .fetch_all(&state.db)
            .await?;
        let mut loaded = state.servers.write().await;
        for row in rows {
            let text: String = sqlx::Row::get(&row, "config_json");
            let config: ServerConfig = serde_json::from_str(&text)?;
            let id = config.id.clone();
            loaded.insert(
                id,
                Arc::new(Mutex::new(RuntimeServer {
                    config,
                    state: "Offline".to_string(),
                    pid: None,
                    started_at: None,
                    console: VecDeque::new(),
                    online_players: Vec::new(),
                    stdin: None,
                    kill: None,
                    tunnel_pid: None,
                    tunnel_kill: None,
                    stop_requested: false,
                    restarts: VecDeque::new(),
                })),
            );
        }
        if let Some(id) = loaded.keys().next().cloned() {
            *state.selected_server.write().await = Some(id);
        }
        drop(loaded);
        Ok(state)
    }

    pub async fn resolve(&self, id: Option<&str>) -> anyhow::Result<Arc<Mutex<RuntimeServer>>> {
        let id = if let Some(id) = id {
            id.to_string()
        } else {
            self.selected_server
                .read()
                .await
                .clone()
                .ok_or_else(|| anyhow::anyhow!("No server selected"))?
        };
        self.servers
            .read()
            .await
            .get(&id)
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("Server not found"))
    }

    pub async fn persist_config(&self, config: &ServerConfig) -> anyhow::Result<()> {
        let json = serde_json::to_string(config)?;
        sqlx::query("INSERT INTO servers(id, config_json, created_at) VALUES(?1, ?2, datetime('now')) ON CONFLICT(id) DO UPDATE SET config_json=excluded.config_json")
            .bind(&config.id).bind(json).execute(&self.db).await?;
        Ok(())
    }

    pub async fn create_server(&self, mut config: ServerConfig) -> anyhow::Result<ServerStatus> {
        if config.name.trim().is_empty() {
            anyhow::bail!("Server name cannot be empty");
        }
        if config.min_memory_mb == 0 || config.min_memory_mb > config.max_memory_mb {
            anyhow::bail!("Invalid memory limits");
        }
        config.id = Uuid::new_v4().to_string();
        let instance = Arc::new(Mutex::new(RuntimeServer {
            config: config.clone(),
            state: "Offline".to_string(),
            pid: None,
            started_at: None,
            console: VecDeque::new(),
            online_players: Vec::new(),
            stdin: None,
            kill: None,
            tunnel_pid: None,
            tunnel_kill: None,
            stop_requested: false,
            restarts: VecDeque::new(),
        }));
        self.persist_config(&config).await?;
        self.servers
            .write()
            .await
            .insert(config.id.clone(), instance.clone());
        *self.selected_server.write().await = Some(config.id.clone());
        Ok(instance.lock().await.status())
    }
}

pub async fn start_server(state: &AppState, id: Option<&str>) -> anyhow::Result<()> {
    let runtime = state.resolve(id).await?;
    let mut server = runtime.lock().await;
    if matches!(server.state.as_str(), "Running" | "Starting" | "Stopping") {
        anyhow::bail!("Server is already {}", server.state);
    }
    let config = server.config.clone();
    if !config.directory.is_dir() {
        anyhow::bail!("Server directory does not exist");
    }
    let server_root = config.directory.canonicalize()?;
    let configured_jar = if config.server_jar.is_absolute() {
        config.server_jar.clone()
    } else {
        config.directory.join(&config.server_jar)
    };
    let server_jar = configured_jar
        .canonicalize()
        .map_err(|_| anyhow::anyhow!("Server JAR does not exist"))?;
    if !server_jar.is_file() || !server_jar.starts_with(server_root) {
        anyhow::bail!("Server JAR must be a file inside the server directory");
    }
    let jvm_args = shlex::split(&config.extra_jvm_args)
        .ok_or_else(|| anyhow::anyhow!("Invalid JVM arguments"))?;
    let server_args = shlex::split(&config.extra_server_args)
        .ok_or_else(|| anyhow::anyhow!("Invalid server arguments"))?;
    server.state = "Starting".into();
    server.online_players.clear();
    server.stop_requested = false;

    let mut command = Command::new(&config.java_executable);
    command
        .current_dir(&config.directory)
        .arg(format!("-Xms{}M", config.min_memory_mb))
        .arg(format!("-Xmx{}M", config.max_memory_mb));
    for arg in jvm_args {
        command.arg(arg);
    }
    command.arg("-jar").arg(&server_jar).arg("--nogui");
    for arg in server_args {
        command.arg(arg);
    }
    command
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => {
            server.state = "Crashed".into();
            anyhow::bail!("Failed to launch Java: {error}");
        }
    };
    let pid = child.id();
    let stdin =
        Arc::new(Mutex::new(child.stdin.take().ok_or_else(|| {
            anyhow::anyhow!("Failed to capture server stdin")
        })?));
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| anyhow::anyhow!("Failed to capture server stdout"))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| anyhow::anyhow!("Failed to capture server stderr"))?;
    let (kill_tx, mut kill_rx) = oneshot::channel();
    server.pid = pid;
    server.started_at = Some(Instant::now());
    server.stdin = Some(stdin.clone());
    server.kill = Some(kill_tx);
    server.state = "Running".into();
    let id = server.config.id.clone();
    drop(server);

    tokio::spawn(read_output(stdout, runtime.clone(), state.logs.clone(), ""));
    tokio::spawn(read_output(stderr, runtime.clone(), state.logs.clone(), ""));
    if config.tunnel.enabled && config.tunnel.auto_start_with_server {
        if let Err(error) = start_tunnel(state, Some(&id)).await {
            record_line(
                &runtime,
                &state.logs,
                format!("[manager] Tunnel start failed: {error}"),
            )
            .await;
        }
    }
    if config.auto_backup && config.auto_backup_interval_minutes > 0 {
        let backup_runtime = runtime.clone();
        let backup_logs = state.logs.clone();
        let interval = config.auto_backup_interval_minutes.saturating_mul(60);
        tokio::spawn(async move {
            run_auto_backup(backup_runtime, backup_logs, interval).await;
        });
    }
    if config.scheduled_restart.enabled && config.scheduled_restart.interval_hours > 0 {
        let restart_runtime = runtime.clone();
        let restart_logs = state.logs.clone();
        let restart_tx = state.auto_restart_tx.clone();
        let interval = config.scheduled_restart.interval_hours.saturating_mul(3600);
        let restart_id = id.clone();
        tokio::spawn(async move {
            run_scheduled_restart(
                restart_runtime,
                restart_logs,
                restart_tx,
                restart_id,
                interval,
            )
            .await;
        });
    }
    let runtime_for_watch = runtime.clone();
    let manager = state.clone();
    let watcher_id = id.clone();
    tokio::spawn(async move {
        let result = tokio::select! {
            result = child.wait() => result,
            _ = &mut kill_rx => {
                let _ = child.kill().await;
                child.wait().await
            }
        };
        let mut server = runtime_for_watch.lock().await;
        let stopped = server.stop_requested;
        let auto_restart = server.config.auto_restart && !stopped;
        server.state = if stopped {
            "Offline".into()
        } else {
            "Crashed".into()
        };
        server.stdin = None;
        server.kill = None;
        server.pid = None;
        server.started_at = None;
        server.online_players.clear();
        if let Some(tunnel_kill) = server.tunnel_kill.take() {
            let _ = tunnel_kill.send(());
        }
        let should_restart = if auto_restart {
            let now = Instant::now();
            while server
                .restarts
                .front()
                .map(|t| now.duration_since(*t).as_secs() > 600)
                .unwrap_or(false)
            {
                server.restarts.pop_front();
            }
            if server.restarts.len() < 5 {
                server.restarts.push_back(now);
                true
            } else {
                false
            }
        } else {
            false
        };
        let name = server.config.name.clone();
        let _ = manager.logs.send(ConsoleEvent {
            server_id: watcher_id.clone(),
            line: format!(
                "[manager] {name} process exited: {}",
                result
                    .map(|s| s.to_string())
                    .unwrap_or_else(|e| e.to_string())
            ),
            state: server.state.clone(),
        });
        drop(server);
        if should_restart {
            let _ = manager.auto_restart_tx.send(watcher_id).await;
        }
    });
    let _ = state.logs.send(ConsoleEvent {
        server_id: id,
        line: "[manager] Server process started".into(),
        state: "Running".into(),
    });
    Ok(())
}

async fn run_auto_backup(
    runtime: Arc<Mutex<RuntimeServer>>,
    logs: broadcast::Sender<ConsoleEvent>,
    interval: u64,
) {
    let mut elapsed = 0u64;
    while runtime.lock().await.state == "Running" {
        tokio::time::sleep(std::time::Duration::from_secs(5.min(interval))).await;
        if runtime.lock().await.state != "Running" {
            return;
        }
        elapsed = elapsed.saturating_add(5.min(interval));
        if elapsed < interval {
            continue;
        }
        elapsed = 0;
        if let Err(error) = create_runtime_backup(&runtime).await {
            record_line(
                &runtime,
                &logs,
                format!("[manager] Automatic backup failed: {error}"),
            )
            .await;
        }
    }
}

async fn create_runtime_backup(runtime: &Arc<Mutex<RuntimeServer>>) -> anyhow::Result<()> {
    let (config, stdin, running) = {
        let server = runtime.lock().await;
        (
            server.config.clone(),
            server.stdin.clone(),
            server.state == "Running",
        )
    };
    let mut save_guard = None;
    if running {
        if let Some(stdin) = stdin {
            save_guard = Some(SaveOnGuard::new(stdin.clone()));
            let mut input = stdin.lock().await;
            input.write_all(b"save-off\nsave-all flush\n").await?;
            input.flush().await?;
        }
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(30);
        loop {
            let confirmed = runtime
                .lock()
                .await
                .console
                .iter()
                .rev()
                .take(30)
                .any(|line| line.contains("Saved the game") || line.contains("Saved the world"));
            if confirmed || tokio::time::Instant::now() >= deadline {
                break;
            }
            if runtime.lock().await.state != "Running" {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        }
    }
    let _result = tokio::task::spawn_blocking(move || crate::backup::create(&config)).await??;
    if let Some(guard) = save_guard {
        guard.finish().await?;
    }
    Ok(())
}

struct SaveOnGuard {
    stdin: Option<Arc<Mutex<ChildStdin>>>,
}

impl SaveOnGuard {
    fn new(stdin: Arc<Mutex<ChildStdin>>) -> Self {
        Self { stdin: Some(stdin) }
    }

    async fn finish(mut self) -> anyhow::Result<()> {
        if let Some(stdin) = self.stdin.take() {
            let mut input = stdin.lock().await;
            input.write_all(b"save-on\n").await?;
            input.flush().await?;
        }
        Ok(())
    }
}

impl Drop for SaveOnGuard {
    fn drop(&mut self) {
        let Some(stdin) = self.stdin.take() else {
            return;
        };
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            handle.spawn(async move {
                let mut input = stdin.lock().await;
                let _ = input.write_all(b"save-on\n").await;
                let _ = input.flush().await;
            });
        }
    }
}

async fn run_scheduled_restart(
    runtime: Arc<Mutex<RuntimeServer>>,
    logs: broadcast::Sender<ConsoleEvent>,
    restart_tx: mpsc::Sender<String>,
    id: String,
    interval: u64,
) {
    loop {
        let mut elapsed = 0u64;
        while elapsed < interval.saturating_sub(60) {
            let step = 5.min(interval.saturating_sub(60).saturating_sub(elapsed));
            if step == 0 {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_secs(step)).await;
            elapsed += step;
            if runtime.lock().await.state != "Running" {
                return;
            }
        }
        let stdin = {
            let server = runtime.lock().await;
            if server.state != "Running" {
                return;
            }
            server.stdin.clone()
        };
        if let Some(stdin) = stdin {
            let mut input = stdin.lock().await;
            if input
                .write_all(b"say [Manager] Server will restart in 60 seconds.\n")
                .await
                .is_err()
            {
                return;
            }
            let _ = input.flush().await;
        }
        record_line(
            &runtime,
            &logs,
            "[manager] Scheduled restart in 60 seconds".into(),
        )
        .await;
        for _ in 0..12 {
            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
            if runtime.lock().await.state != "Running" {
                return;
            }
        }
        let _ = restart_tx.send(id.clone()).await;
        return;
    }
}

async fn read_output<R>(
    stream: R,
    runtime: Arc<Mutex<RuntimeServer>>,
    tx: broadcast::Sender<ConsoleEvent>,
    prefix: &'static str,
) where
    R: AsyncRead + Unpin + Send + 'static,
{
    let mut reader = BufReader::new(stream).lines();
    loop {
        match reader.next_line().await {
            Ok(Some(line)) => record_line(&runtime, &tx, format!("{prefix}{line}")).await,
            Ok(None) => break,
            Err(error) => {
                record_line(
                    &runtime,
                    &tx,
                    format!("[manager] Console read error: {error}"),
                )
                .await;
                break;
            }
        }
    }
}

pub async fn start_tunnel(state: &AppState, id: Option<&str>) -> anyhow::Result<()> {
    let runtime = state.resolve(id).await?;
    let config = runtime.lock().await.config.clone();
    if !config.tunnel.enabled {
        anyhow::bail!("Tunnel is not enabled in server settings");
    }
    if config.tunnel.executable_path.as_os_str().is_empty() {
        anyhow::bail!("Tunnel executable path is not configured");
    }
    if runtime.lock().await.tunnel_pid.is_some() {
        anyhow::bail!("Tunnel is already running");
    }
    let mut command = Command::new(&config.tunnel.executable_path);
    for arg in shlex::split(&config.tunnel.arguments)
        .ok_or_else(|| anyhow::anyhow!("Invalid tunnel arguments"))?
    {
        command.arg(arg);
    }
    command
        .current_dir(
            config
                .tunnel
                .executable_path
                .parent()
                .unwrap_or(&config.directory),
        )
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    let mut child = command.spawn()?;
    let pid = child.id();
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let (kill_tx, mut kill_rx) = oneshot::channel();
    {
        let mut server = runtime.lock().await;
        server.tunnel_pid = pid;
        server.tunnel_kill = Some(kill_tx);
    }
    if let Some(stdout) = stdout {
        tokio::spawn(read_output(
            stdout,
            runtime.clone(),
            state.logs.clone(),
            "[tunnel] ",
        ));
    }
    if let Some(stderr) = stderr {
        tokio::spawn(read_output(
            stderr,
            runtime.clone(),
            state.logs.clone(),
            "[tunnel] ",
        ));
    }
    let watched_runtime = runtime.clone();
    tokio::spawn(async move {
        tokio::select! {
            _ = child.wait() => {},
            _ = &mut kill_rx => { let _ = child.kill().await; let _ = child.wait().await; },
        }
        let mut server = watched_runtime.lock().await;
        server.tunnel_pid = None;
        server.tunnel_kill = None;
    });
    record_line(
        &runtime,
        &state.logs,
        "[manager] Tunnel process started".into(),
    )
    .await;
    Ok(())
}

pub async fn stop_tunnel(state: &AppState, id: Option<&str>) -> anyhow::Result<()> {
    let runtime = state.resolve(id).await?;
    let kill = runtime.lock().await.tunnel_kill.take();
    if let Some(kill) = kill {
        let _ = kill.send(());
    }
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        while runtime.lock().await.tunnel_pid.is_some() {
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
    })
    .await
    .map_err(|_| anyhow::anyhow!("Tunnel process did not stop"))?;
    Ok(())
}

pub async fn stop_server(state: &AppState, id: Option<&str>, force: bool) -> anyhow::Result<()> {
    let runtime = state.resolve(id).await?;
    let (stdin, kill, timeout) = {
        let mut server = runtime.lock().await;
        if !matches!(server.state.as_str(), "Running" | "Starting" | "Stopping") {
            anyhow::bail!("Server is not running");
        }
        server.state = "Stopping".into();
        server.stop_requested = true;
        (
            server.stdin.clone(),
            server.kill.take(),
            server.config.stop_timeout_seconds,
        )
    };
    if let Some(stdin) = stdin {
        let command = if force { "stop\n" } else { "stop\n" };
        let _ = stdin.lock().await.write_all(command.as_bytes()).await;
        let _ = stdin.lock().await.flush().await;
    }
    let deadline = tokio::time::Instant::now()
        + std::time::Duration::from_secs(if force { 0 } else { timeout });
    loop {
        if runtime.lock().await.state != "Stopping" {
            return Ok(());
        }
        if tokio::time::Instant::now() >= deadline {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    if let Some(kill) = kill {
        let _ = kill.send(());
    }
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            if runtime.lock().await.state != "Stopping" {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
    })
    .await
    .map_err(|_| anyhow::anyhow!("Server process did not exit after being killed"))?;
    Ok(())
}

pub async fn record_line(
    runtime: &Arc<Mutex<RuntimeServer>>,
    tx: &broadcast::Sender<ConsoleEvent>,
    line: String,
) {
    let (server_id, state) = {
        let mut server = runtime.lock().await;
        if let Some(marker) = line.find(" joined the game") {
            if let Some(prefix) = line[..marker].rfind("]: ") {
                let player = line[prefix + 3..marker].trim();
                if !player.is_empty()
                    && player.len() <= 16
                    && !player.contains([' ', '<', '>', '[', ']'])
                    && !server.online_players.iter().any(|name| name == player)
                {
                    server.online_players.push(player.to_string());
                }
            }
        } else if let Some(marker) = line.find(" left the game") {
            if let Some(prefix) = line[..marker].rfind("]: ") {
                let player = line[prefix + 3..marker].trim();
                server.online_players.retain(|name| name != player);
            }
        }
        if server.console.len() >= 5000 {
            server.console.pop_front();
        }
        server.console.push_back(line.clone());
        (server.config.id.clone(), server.state.clone())
    };
    let _ = tx.send(ConsoleEvent {
        server_id,
        line,
        state,
    });
}
