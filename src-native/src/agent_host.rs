//! The agent host sidecar (`src-agent/`, plans/specs/native-agents.md): started
//! with the app, handed a fresh token, and stopped with it. Its stdin stays a
//! pipe we hold, so if this process dies the host sees end-of-file and exits.
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Read},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

const READY: &str = "IRON_AGENT_HOST_READY ";
const GRACEFUL_STOP_TIMEOUT: Duration = Duration::from_secs(3);
const MAX_FAST_RESTARTS: u32 = 5;

enum State {
    Starting,
    Ready(u16),
    Failed(String),
}

pub struct AgentHost {
    token: String,
    data_dir: PathBuf,
    state: Mutex<State>,
    changed: Condvar,
    child: Mutex<Option<Child>>,
    shutting_down: AtomicBool,
}

fn token() -> std::io::Result<String> {
    let mut bytes = [0u8; 24];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// The host to run: `IRON_AGENT_HOST_BIN`, the bundled `iron-agent-host` beside
/// this executable, or in a source checkout `bun src-agent/main.ts`.
fn command() -> Result<Command, String> {
    if let Some(bin) = std::env::var_os("IRON_AGENT_HOST_BIN") {
        return Ok(Command::new(bin));
    }
    if let Some(bundled) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("iron-agent-host")))
        .filter(|path| path.is_file())
    {
        return Ok(Command::new(bundled));
    }
    let script = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../src-agent/main.ts"));
    if script.is_file() {
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
        let bun = [home.join(".bun/bin/bun"), "/opt/homebrew/bin/bun".into()]
            .into_iter()
            .find(|path| path.is_file())
            .unwrap_or_else(|| "bun".into());
        let mut command = Command::new(bun);
        command.arg(script);
        return Ok(command);
    }
    Err("the agent host is missing from this build".into())
}

impl AgentHost {
    pub fn start(data_dir: PathBuf) -> Arc<Self> {
        let host = Arc::new(AgentHost {
            token: token().unwrap_or_default(),
            data_dir,
            state: Mutex::new(State::Starting),
            changed: Condvar::new(),
            child: Mutex::new(None),
            shutting_down: AtomicBool::new(false),
        });
        host.spawn_once(0);
        host
    }

    fn spawn_once(self: &Arc<Self>, fast_failures: u32) {
        if self.shutting_down.load(Ordering::SeqCst) {
            return;
        }
        {
            let mut state = self.state.lock().unwrap();
            *state = State::Starting;
            self.changed.notify_all();
        }
        let spawned = (|| -> Result<Child, String> {
            if self.token.len() < 32 {
                return Err("could not make an agent host token".into());
            }
            command()?
                .env("IRON_AGENT_HOST_TOKEN", &self.token)
                .env("IRON_AGENT_DATA_DIR", &self.data_dir)
                .env("IRON_AGENT_HOST_PARENT", "stdin")
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::inherit())
                .spawn()
                .map_err(|error| format!("could not start the agent host: {error}"))
        })();
        match spawned {
            Ok(mut child) => {
                let stdout = child.stdout.take();
                *self.child.lock().unwrap() = Some(child);
                let reader = self.clone();
                let started_at = Instant::now();
                std::thread::spawn(move || {
                    let mut became_ready = false;
                    if let Some(stdout) = stdout {
                        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                            if let Some(ready) = line.strip_prefix(READY) {
                                let port = serde_json::from_str::<Value>(ready)
                                    .ok()
                                    .and_then(|value| value["port"].as_u64())
                                    .and_then(|port| u16::try_from(port).ok());
                                if let Some(port) = port {
                                    became_ready = true;
                                    reader.set(State::Ready(port));
                                } else {
                                    reader.set(State::Failed(format!("bad ready line: {ready}")));
                                }
                            } else {
                                println!("[agent-host] {line}");
                            }
                        }
                    }
                    // Reap the exited child after releasing the mutex so concurrent stop() never blocks.
                    let taken = reader.child.lock().unwrap().take();
                    if let Some(mut c) = taken {
                        let _ = c.wait();
                    }
                    if reader.shutting_down.load(Ordering::SeqCst) {
                        reader.set(State::Failed("the agent host stopped".into()));
                        return;
                    }
                    let healthy = became_ready && started_at.elapsed() >= Duration::from_secs(10);
                    let next_failures = if healthy { 0 } else { fast_failures + 1 };
                    if next_failures <= MAX_FAST_RESTARTS {
                        let delay_ms = (500u64 << next_failures.min(4)).min(8_000);
                        eprintln!("[agent-host] exited unexpectedly; restarting in {delay_ms}ms");
                        reader.set(State::Failed("the agent host exited; restarting…".into()));
                        std::thread::sleep(Duration::from_millis(delay_ms));
                        reader.spawn_once(next_failures);
                    } else {
                        reader.set(State::Failed("the agent host exited repeatedly".into()));
                    }
                });
            }
            Err(error) => {
                eprintln!("{error}");
                self.set(State::Failed(error));
            }
        }
    }

    fn set(&self, next: State) {
        let mut state = self.state.lock().unwrap();
        // Once ready, ignore duplicate ready lines; once failed, stay failed until respawn resets to Starting.
        if matches!(*state, State::Failed(_)) {
            return;
        }
        if matches!(*state, State::Ready(_)) && matches!(next, State::Ready(_)) {
            return;
        }
        *state = next;
        self.changed.notify_all();
    }

    fn connection(&self, wait: Duration) -> Result<Value, String> {
        let state = self.state.lock().unwrap();
        let (state, _) = self
            .changed
            .wait_timeout_while(state, wait, |state| matches!(state, State::Starting))
            .unwrap();
        match &*state {
            State::Ready(port) => Ok(json!({ "endpoint": format!("ws://127.0.0.1:{port}/ws"), "token": self.token })),
            State::Failed(error) => Err(error.clone()),
            State::Starting => Err("the agent host did not start in time".into()),
        }
    }

    pub fn stop(&self) {
        self.shutting_down.store(true, Ordering::SeqCst);
        if let Some(mut child) = self.child.lock().unwrap().take() {
            // Closing stdin signals the sidecar to flush dirty threads and stop its children cleanly.
            drop(child.stdin.take());
            let deadline = Instant::now() + GRACEFUL_STOP_TIMEOUT;
            loop {
                match child.try_wait() {
                    Ok(Some(_)) => return,
                    Ok(None) if Instant::now() < deadline => {
                        std::thread::sleep(Duration::from_millis(25));
                    }
                    _ => break,
                }
            }
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

pub fn trusted_main_window(window: &tauri::WebviewWindow) -> Result<(), String> {
    let url = window.url().map_err(|error| error.to_string())?;
    let trusted = (url.scheme() == "tauri" && url.host_str() == Some("localhost"))
        || (matches!(url.scheme(), "http" | "https") && url.host_str() == Some("tauri.localhost"));
    if window.label() != "main" || !trusted {
        return Err("the agent host is only available to the local main window".into());
    }
    Ok(())
}

/// The panel's connection: `{endpoint, token}`, waiting for the host to start.
#[tauri::command]
pub async fn agent_host(
    window: tauri::WebviewWindow,
    host: tauri::State<'_, Arc<AgentHost>>,
) -> Result<Value, String> {
    trusted_main_window(&window)?;
    let host = host.inner().clone();
    tauri::async_runtime::spawn_blocking(move || host.connection(Duration::from_secs(20)))
        .await
        .map_err(|error| error.to_string())?
}

/// Open an `https://` URL (such as a provider OAuth sign-in page) in the system browser.
#[tauri::command]
pub fn open_external(window: tauri::WebviewWindow, url: String) -> Result<(), String> {
    trusted_main_window(&window)?;
    let trimmed = url.trim();
    if trimmed.is_empty()
        || trimmed.len() > 16_384
        || trimmed.bytes().any(|b| b.is_ascii_control() || b.is_ascii_whitespace())
    {
        return Err("invalid URL".into());
    }
    let parsed = tauri::Url::parse(trimmed).map_err(|_| "invalid URL".to_string())?;
    if parsed.scheme() != "https"
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.host_str().is_none()
    {
        return Err("only https URLs without credentials can be opened".into());
    }
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = Command::new("/usr/bin/open");
        c.arg(parsed.as_str());
        c
    };
    #[cfg(target_os = "linux")]
    let mut cmd = {
        let mut c = Command::new("xdg-open");
        c.arg(parsed.as_str());
        c
    };
    #[cfg(target_os = "windows")]
    let mut cmd = {
        let mut c = Command::new("powershell");
        c.args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-Command",
            "Start-Process -FilePath $env:IRON_OPEN_URL",
        ])
        .env("IRON_OPEN_URL", parsed.as_str());
        c
    };
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("could not open browser: {error}"))?;
    Ok(())
}
