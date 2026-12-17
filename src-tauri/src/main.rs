#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod workspace;

use serde_json::Value;
use snowman_core::{accounts, inference, store, terminal};
use sqlx::SqlitePool;
use std::{path::PathBuf, sync::Mutex};
use tauri::{ipc::Channel, Manager, State};
use tokio_util::sync::CancellationToken;

type Reply<T> = Result<T, String>;

struct AppState {
    pool: SqlitePool,
    directory: PathBuf,
    active: Mutex<Option<(String, CancellationToken)>>,
    file_writes: Mutex<()>,
}

impl AppState {
    fn start(&self, id: String) -> Reply<CancellationToken> {
        let mut active = self.active.lock().map_err(message)?;
        if active.is_some() {
            return Err("Another operation is running".into());
        }
        let token = CancellationToken::new();
        *active = Some((id, token.clone()));
        Ok(token)
    }

    fn finish(&self) {
        if let Ok(mut active) = self.active.lock() {
            *active = None;
        }
    }
}

fn message(error: impl std::fmt::Display) -> String {
    error.to_string()
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> anyhow::Result<T> + Send + 'static,
) -> Reply<T> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(message)?
        .map_err(message)
}

#[tauri::command]
async fn load_workspace(state: State<'_, AppState>) -> Reply<store::Snapshot> {
    store::load(&state.pool).await.map_err(message)
}

#[tauri::command]
async fn save_workspace(state: State<'_, AppState>, revision: i64, data: Value) -> Reply<i64> {
    store::save(&state.pool, revision, data)
        .await
        .map_err(message)
}

#[tauri::command]
async fn has_credential(provider: String) -> Reply<bool> {
    blocking(move || Ok(accounts::key(&provider)?.is_some())).await
}

#[tauri::command]
async fn codex_limits() -> Reply<Vec<snowman_core::usage::Window>> {
    snowman_core::codex_limits().await.map_err(message)
}

#[tauri::command]
async fn stream_chat(
    state: State<'_, AppState>,
    id: String,
    request: inference::Request,
    channel: Channel<String>,
) -> Reply<snowman_core::usage::Usage> {
    let token = state.start(id)?;
    let result = inference::stream(request, token, |text| {
        channel.send(text.to_owned()).map_err(anyhow::Error::from)
    })
    .await;
    state.finish();
    result.map_err(message)
}

#[tauri::command]
fn stop_operation(state: State<'_, AppState>, id: String) -> Reply<()> {
    let active = state.active.lock().map_err(message)?;
    if let Some((current, token)) = active.as_ref() {
        if current == &id {
            token.cancel();
        }
    }
    Ok(())
}

#[tauri::command]
async fn run_task(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    id: String,
    project: String,
    task: String,
) -> Reply<Option<terminal::Output>> {
    let root = workspace::root(&state, &project).await?;
    let label = match task.as_str() {
        "git-status" => "git status --short",
        "cargo-check" => "cargo check --locked",
        "cargo-test" => "cargo test --locked",
        #[cfg(not(target_os = "windows"))]
        "npm-test" => "npm test",
        _ => return Err("Unknown task".into()),
    };
    let directory = root.display().to_string();
    let approved = blocking(move || {
        Ok(workspace::confirm(
            &app,
            "Run project task",
            &format!(
        "Run {label} in {directory}? Build and test tasks can execute code from the project."
    ),
        ))
    })
    .await?;
    if !approved {
        return Ok(None);
    }
    let token = state.start(id)?;
    let result = terminal::run(&root, &task, token).await;
    state.finish();
    result.map(Some).map_err(message)
}

#[tauri::command]
async fn account_connect(provider: String, secret: String) -> Reply<()> {
    accounts::connect(&provider, secret).await.map_err(message)
}

#[tauri::command]
async fn account_check(provider: String) -> Reply<bool> {
    accounts::check(&provider).await.map_err(message)
}

#[tauri::command]
async fn account_disconnect(provider: String) -> Reply<()> {
    blocking(move || accounts::disconnect(&provider)).await
}

#[tauri::command]
async fn codex_account(app: tauri::AppHandle, action: String) -> Reply<bool> {
    let args: &[&str] = match action.as_str() {
        "connect" => &["login"],
        "check" => &["login", "status"],
        "disconnect" => &["logout"],
        _ => return Err("Unknown Codex account action".into()),
    };
    if action == "disconnect"
        && !blocking(move || {
            Ok(workspace::confirm(
                &app,
                "Sign out of Codex",
                "Sign out of the Codex CLI for this OS account?",
            ))
        })
        .await?
    {
        return Ok(true);
    }
    let mut command = tokio::process::Command::new("codex");
    command
        .args(["-c", "cli_auth_credentials_store=\"keyring\""])
        .args(args)
        .kill_on_drop(true)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    let status = tokio::time::timeout(std::time::Duration::from_secs(150), command.status())
        .await
        .map_err(|_| "Codex login timed out".to_owned())?
        .map_err(|_| "Install the official Codex CLI and make it available on PATH".to_owned())?;
    if action != "check" && !status.success() {
        return Err("Codex could not complete the requested account action".into());
    }
    Ok(action != "disconnect" && status.success())
}

#[tauri::command]
async fn transcribe(audio: Vec<u8>, mime: String) -> Reply<String> {
    inference::transcribe(audio, &mime).await.map_err(message)
}

#[tauri::command]
fn build_info(state: State<'_, AppState>) -> Value {
    serde_json::json!({"version": env!("CARGO_PKG_VERSION"), "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH, "database": state.directory.join("workspace.sqlite3")})
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let directory = app.path().app_local_data_dir()?;
            let mut directory_builder = std::fs::DirBuilder::new();
            directory_builder.recursive(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                directory_builder.mode(0o700);
            }
            directory_builder.create(&directory)?;
            let pool =
                tauri::async_runtime::block_on(store::open(&directory.join("workspace.sqlite3")))
                    .map_err(|error| std::io::Error::other(error.to_string()))?;
            app.manage(AppState {
                pool,
                directory,
                active: Mutex::new(None),
                file_writes: Mutex::new(()),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            load_workspace,
            save_workspace,
            has_credential,
            codex_limits,
            stream_chat,
            stop_operation,
            run_task,
            account_connect,
            account_check,
            account_disconnect,
            codex_account,
            transcribe,
            build_info,
            workspace::choose_project,
            workspace::list_files,
            workspace::read_file,
            workspace::choose_text,
            workspace::export_markdown,
            workspace::save_file,
            workspace::preview_edit,
            workspace::apply_edit,
            workspace::search_files
        ])
        .run(tauri::generate_context!())
        .expect("could not start snowman");
}
