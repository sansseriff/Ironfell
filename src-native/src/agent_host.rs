//! The agent host sidecar (`src-agent/`, plans/specs/native-agents.md): started
//! with the app, handed a fresh token, and stopped with it. Its stdin stays a
//! pipe we hold, so if this process dies the host sees end-of-file and exits.
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Read},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{Arc, Condvar, Mutex},
    time::Duration,
};

const READY: &str = "IRON_AGENT_HOST_READY ";

enum State {
    Starting,
    Ready(u16),
    Failed(String),
}

pub struct AgentHost {
    token: String,
    state: Mutex<State>,
    changed: Condvar,
    child: Mutex<Option<Child>>,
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
            state: Mutex::new(State::Starting),
            changed: Condvar::new(),
            child: Mutex::new(None),
        });
        let spawned = (|| -> Result<Child, String> {
            if host.token.len() < 32 {
                return Err("could not make an agent host token".into());
            }
            command()?
                .env("IRON_AGENT_HOST_TOKEN", &host.token)
                .env("IRON_AGENT_DATA_DIR", data_dir)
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
                *host.child.lock().unwrap() = Some(child);
                let reader = host.clone();
                std::thread::spawn(move || {
                    let Some(stdout) = stdout else { return };
                    for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                        if let Some(ready) = line.strip_prefix(READY) {
                            let port = serde_json::from_str::<Value>(ready)
                                .ok()
                                .and_then(|value| value["port"].as_u64())
                                .and_then(|port| u16::try_from(port).ok());
                            reader.set(port.map_or_else(|| State::Failed(format!("bad ready line: {ready}")), State::Ready));
                        } else {
                            println!("[agent-host] {line}");
                        }
                    }
                    reader.set(State::Failed("the agent host exited".into()));
                });
            }
            Err(error) => {
                eprintln!("{error}");
                host.set(State::Failed(error));
            }
        }
        host
    }

    fn set(&self, next: State) {
        let mut state = self.state.lock().unwrap();
        // Once ready, only an exit changes it.
        if matches!(*state, State::Failed(_)) {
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
        if let Some(mut child) = self.child.lock().unwrap().take() {
            drop(child.stdin.take());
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
