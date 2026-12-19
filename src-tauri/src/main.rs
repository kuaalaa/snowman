#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod access;
mod background;
mod changes;
mod dictation;
mod history;
mod island;
mod plugins;
mod tools;
mod workspace;

use serde_json::Value;
use serde::Serialize;
use snowman_core::{accounts, analytics, codex, inference, store, terminal, usage, warp};
use futures_util::{stream, StreamExt};
use sqlx::SqlitePool;
use std::{path::PathBuf, sync::{atomic::{AtomicBool, Ordering}, Mutex}};
use tauri::{ipc::Channel, Emitter, Manager, State};
use tokio_util::sync::CancellationToken;

type Reply<T> = Result<T, String>;

// Independent tool calls in one model round run together. Edits stay atomic per call.
const MAX_PARALLEL_TOOL_CALLS: usize = 8;

// Once OpenCode's free gateway rejects Mullvad's shared SOCKS5 exits, skip the
// repeated Mullvad rotation attempts until the user changes or reconnects egress.
static MULLVAD_FREE_LIMIT_FALLBACK: AtomicBool = AtomicBool::new(false);
// Shared proxy exits can be rate-limited while the system route still works.
// Remember when the direct route succeeds so later messages skip the quota-burnt proxy.
static FREE_MODEL_DIRECT: AtomicBool = AtomicBool::new(false);

fn clear_egress_fallback() {
    MULLVAD_FREE_LIMIT_FALLBACK.store(false, Ordering::Relaxed);
    FREE_MODEL_DIRECT.store(false, Ordering::Relaxed);
}

async fn free_model_warp_fallback(
    pool: &SqlitePool,
    window: &tauri::WebviewWindow,
    request: &mut inference::Request,
    egress: &mut warp::Config,
    token: &CancellationToken,
) -> anyhow::Result<bool> {
    let mut fallback = egress.clone();
    fallback.provider = warp::Provider::Warp;
    match warp::ensure_ready(pool, &fallback, token).await {
        Ok(Some(proxy)) => {
            *egress = fallback;
            request.set_proxy(Some(proxy));
            MULLVAD_FREE_LIMIT_FALLBACK.store(true, Ordering::Relaxed);
            let message = "Mullvad SOCKS5 exits hit OpenCode's free limit; free-model traffic switched to Cloudflare WARP";
            let _ = warp::record_event(
                pool,
                "fallback",
                Some("mullvad-free-limit"),
                None,
                None,
                true,
                0,
                0,
                Some(message),
            )
            .await;
            let _ = window.app_handle().emit(
                "warp-status",
                serde_json::json!({
                    "stage": "fallback",
                    "provider": "warp",
                    "from": "mullvad",
                    "message": message,
                }),
            );
            Ok(true)
        }
        Ok(None) => Ok(false),
        Err(error) => Err(error.context("Cloudflare WARP fallback failed")),
    }
}

struct AppState {
    pool: SqlitePool,
    directory: PathBuf,
    island_context: Mutex<Value>,
    active: Mutex<Option<(String, CancellationToken, bool)>>,
    file_writes: Mutex<()>,
}

impl AppState {
    fn start(&self, id: String, island: bool) -> Reply<CancellationToken> {
        let mut active = self.active.lock().map_err(message)?;
        if active.is_some() {
            return Err("Another operation is running".into());
        }
        let token = CancellationToken::new();
        *active = Some((id, token.clone(), island));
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
    let snapshot = store::load(&state.pool).await.map_err(message)?;
    *state.island_context.lock().map_err(message)? = context_for_island(&snapshot.data);
    Ok(snapshot)
}

fn context_for_island(data: &Value) -> Value {
    if data.is_null() {
        return Value::Null;
    }
    let mut context = serde_json::json!({
        "skills": data["skills"].as_array().into_iter().flatten()
            .filter(|item|item["project"].is_null() && item["enabled"] == true).collect::<Vec<_>>()
    });
    for key in ["settings", "profiles", "jailbreaks"] {
        if let Some(value) = data.get(key) {
            context[key] = value.clone();
        }
    }
    context
}

#[cfg(test)]
mod background_tests {
    use super::*;
    #[test]
    fn island_excludes_history_and_project_content() {
        let data = serde_json::json!({"settings":{"model":"local"}, "profiles":[],
            "jailbreaks":[{"id":"jb","name":"Jail","text":"rules","models":["codex:gpt-6.3-astra"]}],
            "skills":[{"enabled":true},{"enabled":false},{"enabled":true,"project":"a"}],
            "projects":[{"id":"a"}],"chats":[{"messages":["large chat"]}]});
        assert_eq!(
            context_for_island(&data),
            serde_json::json!({"settings":{"model":"local"},"profiles":[],
                "jailbreaks":[{"id":"jb","name":"Jail","text":"rules","models":["codex:gpt-6.3-astra"]}],
                "skills":[{"enabled":true}]})
        );
        assert!(context_for_island(&Value::Null).is_null());
        assert!(!background::Background::default().enabled());
    }
}

#[tauri::command]
fn island_context(state: State<'_, AppState>) -> Reply<Value> {
    Ok(state.island_context.lock().map_err(message)?.clone())
}

/// Saved conversations the island is allowed to resume. Titles and counts only;
/// message bodies load one chat at a time through `island_chat`.
#[tauri::command]
async fn island_chats(state: State<'_, AppState>) -> Reply<Vec<Value>> {
    let snapshot = store::load(&state.pool).await.map_err(message)?;
    let mut rows: Vec<Value> = snapshot.data["chats"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|chat| {
            chat["id"].is_string()
                && chat["messages"]
                    .as_array()
                    .is_some_and(|messages| !messages.is_empty())
        })
        .map(|chat| {
            serde_json::json!({
                "id": chat["id"],
                "title": chat["title"].as_str().unwrap_or("Saved chat"),
                "updated": chat["updated"].as_i64().unwrap_or(0),
                "messages": chat["messages"].as_array().map(Vec::len).unwrap_or(0),
            })
        })
        .collect();
    rows.sort_by(|a, b| b["updated"].as_i64().cmp(&a["updated"].as_i64()));
    Ok(rows)
}

#[tauri::command]
async fn island_chat(state: State<'_, AppState>, id: String) -> Reply<Value> {
    let snapshot = store::load(&state.pool).await.map_err(message)?;
    snapshot.data["chats"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|chat| chat["id"].as_str() == Some(id.as_str()))
        .cloned()
        .ok_or_else(|| "That saved chat is no longer available.".into())
}

#[tauri::command]
async fn save_workspace(state: State<'_, AppState>, revision: i64, data: Value) -> Reply<i64> {
    let context = context_for_island(&data);
    let next = store::save(&state.pool, revision, data)
        .await
        .map_err(message)?;
    *state.island_context.lock().map_err(message)? = context;
    Ok(next)
}

#[tauri::command]
async fn has_credential(provider: String) -> Reply<bool> {
    blocking(move || Ok(accounts::key(&provider)?.is_some())).await
}

fn codex_account_by_id(state: &AppState, id: Option<&str>) -> anyhow::Result<codex::Account> {
    use anyhow::Context;
    let registry = codex::ensure_registry(&state.directory)?;
    let id = id
        .map(str::to_owned)
        .or_else(|| registry.active.clone())
        .context("Add a Codex account first.")?;
    registry
        .accounts
        .into_iter()
        .find(|account| account.id == id)
        .context("Codex account not found.")
}

#[tauri::command]
fn codex_accounts(state: State<'_, AppState>) -> Reply<Vec<codex::AccountView>> {
    codex::account_views(&state.directory).map_err(message)
}

#[tauri::command]
fn codex_account_add(state: State<'_, AppState>, label: String) -> Reply<Vec<codex::AccountView>> {
    codex::add_account(&state.directory, &label).map_err(message)?;
    codex::account_views(&state.directory).map_err(message)
}

#[tauri::command]
fn codex_account_select(state: State<'_, AppState>, id: String) -> Reply<Vec<codex::AccountView>> {
    codex::select_account(&state.directory, &id).map_err(message)?;
    codex::account_views(&state.directory).map_err(message)
}

#[tauri::command]
fn codex_account_remove(state: State<'_, AppState>, id: String) -> Reply<Vec<codex::AccountView>> {
    codex::remove_account(&state.directory, &id).map_err(message)?;
    codex::account_views(&state.directory).map_err(message)
}

#[tauri::command]
async fn codex_account_connect(
    state: State<'_, AppState>,
    id: String,
) -> Reply<Vec<codex::AccountView>> {
    let account = codex_account_by_id(&state, Some(&id)).map_err(message)?;
    codex::login(&account).await.map_err(message)?;
    let connected = codex::status(&account)
        .await
        .unwrap_or_else(|_| codex::connected(&account));
    if !connected {
        return Err("Codex sign-in did not complete.".into());
    }
    codex::account_views(&state.directory).map_err(message)
}

#[tauri::command]
async fn codex_account_disconnect(
    state: State<'_, AppState>,
    id: String,
) -> Reply<Vec<codex::AccountView>> {
    let account = codex_account_by_id(&state, Some(&id)).map_err(message)?;
    let _ = codex::logout(&account).await;
    codex::account_views(&state.directory).map_err(message)
}

#[tauri::command]
async fn codex_account_check(state: State<'_, AppState>) -> Reply<bool> {
    let account = codex_account_by_id(&state, None).map_err(message)?;
    codex::status(&account).await.map_err(message)
}

#[tauri::command]
async fn codex_limits(state: State<'_, AppState>) -> Reply<Vec<usage::Window>> {
    let account = codex_account_by_id(&state, None).map_err(message)?;
    let home = account.home.as_ref().map(PathBuf::from);
    codex::limits(home.as_deref()).await.map_err(message)
}

#[derive(Clone, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum StreamEvent {
    Text { text: String },
    Thinking { text: String },
    Status { label: String },
    Activity { label: String, ok: bool },
    Reset,
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn stream_chat(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    id: String,
    chat_id: Option<String>,
    mut request: inference::Request,
    channel: Channel<StreamEvent>,
) -> Reply<usage::Usage> {
    use anyhow::{bail, Context};
    let mode = access::policy(&state.directory).map_err(message)?;
    request.set_codex_full_access(matches!(
        mode,
        access::Mode::Manage | access::Mode::Computer
    ));
    match mode {
        access::Mode::Manage => request.file_access(true),
        access::Mode::Computer => request.computer_access(true),
        _ => request.file_access(false),
    }
    let project = match request.project_id() {
        Some(project_id) => Some(workspace::root(&state, project_id).await?),
        None => None,
    };
    if let Some(root) = &project {
        match mode {
            access::Mode::Manage => request.project_access(root, false),
            access::Mode::Computer => request.project_context(root),
            _ => {}
        }
    }
    let allow_tools = mode == access::Mode::Computer
        || (mode == access::Mode::Manage && project.is_some());
    let tool_ctx = tools::ToolContext {
        directory: state.directory.clone(),
        mode,
        project: project.clone(),
    };
    let mut egress = warp::load_config(&state.pool).await.map_err(message)?;
    let token = state.start(id.clone(), window.label() == "island")?;
    let started = std::time::Instant::now();
    let provider = request.provider_name();
    let model = request.model().to_owned();
    let mut rotations = 0u32;
    let mut tried_accounts: Vec<String> = Vec::new();
    if provider == "codex" {
        let account = codex::active_account(&state.directory).map_err(message)?;
        if let Some(account) = account {
            tried_accounts.push(account.id.clone());
            request.set_codex_home(account.home.as_ref().map(PathBuf::from));
        }
    }
    let send = |event: StreamEvent| -> anyhow::Result<()> {
        channel.send(event).map_err(anyhow::Error::from)
    };
    let result: anyhow::Result<usage::Usage> = async {
        let route_warp = request.uses_free_model() && egress.enabled && egress.route_free_model;
        let mut warp_fallback_tried = false;
        let mut direct_mode = route_warp && FREE_MODEL_DIRECT.load(Ordering::Relaxed);
        let mut direct_allowed = route_warp;
        if route_warp && !direct_mode {
            if egress.provider == warp::Provider::Mullvad
                && MULLVAD_FREE_LIMIT_FALLBACK.load(Ordering::Relaxed)
            {
                let mut fallback = egress.clone();
                fallback.provider = warp::Provider::Warp;
                if let Ok(proxy) = warp::ensure_ready(&state.pool, &fallback, &token).await {
                    egress = fallback;
                    warp_fallback_tried = true;
                    request.set_proxy(proxy);
                    send(StreamEvent::Status {
                        label: "Mullvad exits rate-limited — using Cloudflare WARP".into(),
                    })?;
                }
            }
            if !warp_fallback_tried {
                let proxy = warp::ensure_ready(&state.pool, &egress, &token)
                    .await
                    .with_context(|| {
                        format!(
                            "{} is not ready for the free model. Connect {} or disable egress routing in Settings → WARP.",
                            egress.provider.label(),
                            egress.provider.short_label()
                        )
                    })?;
                request.set_proxy(proxy);
            }
        }
        let mut total_usage = usage::Usage::default();
        let mut rounds = 0usize;
        let final_usage = loop {
            let mut visible_any = false;
            let (usage, full_text) = loop {
                send(StreamEvent::Status {
                    label: if rounds > 0 {
                        "Reviewing the tool results…".into()
                    } else {
                        "Preparing a response…".into()
                    },
                })?;
                let mut attempt_text = String::new();
                let mut filter = tools::StreamFilter::new(mode, allow_tools);
                let attempt = inference::stream(request.clone(), token.clone(), |chunk| {
                    match chunk {
                        inference::Chunk::Text(text) => {
                            attempt_text.push_str(&text);
                            if allow_tools {
                                let mut visible = String::new();
                                filter.push(&text, &mut |part| visible.push_str(part));
                                if !visible.is_empty() {
                                    visible_any = true;
                                    send(StreamEvent::Text { text: visible })?;
                                }
                            } else {
                                visible_any = true;
                                send(StreamEvent::Text { text })?;
                            }
                        }
                        inference::Chunk::Thinking(text) => {
                            send(StreamEvent::Thinking { text })?;
                        }
                    }
                    Ok(())
                })
                .await;
                let error = match attempt {
                    Ok(usage) => {
                        if direct_mode {
                            FREE_MODEL_DIRECT.store(true, Ordering::Relaxed);
                        }
                        let mut tail = String::new();
                        filter.finish(&mut |part| tail.push_str(part));
                        if !tail.is_empty() {
                            visible_any = true;
                            send(StreamEvent::Text { text: tail })?;
                        }
                        break (usage, attempt_text);
                    }
                    Err(error) => error,
                };
                if provider == "codex" && codex::is_limit_error(&error) {
                    let next = codex::next_connected_account(&state.directory, &tried_accounts)
                        .map_err(anyhow::Error::from)?;
                    if let Some(next) = next {
                        codex::select_account(&state.directory, &next.id)
                            .map_err(anyhow::Error::from)?;
                        tried_accounts.push(next.id.clone());
                        request.set_codex_home(next.home.as_ref().map(PathBuf::from));
                        visible_any = false;
                        send(StreamEvent::Reset)?;
                        send(StreamEvent::Status {
                            label: format!("Limit reached — switched to {}", next.label),
                        })?;
                        let _ = window.app_handle().emit("codex-account-changed", &next.id);
                        continue;
                    }
                    bail!(
                        "Codex usage limit reached on every connected account. Add or sign in to another Codex account in Settings → Accounts. ({error:#})"
                    );
                }
                let Some(limit) = snowman_core::opencode::free_limit(&error) else {
                    if direct_mode {
                        FREE_MODEL_DIRECT.store(false, Ordering::Relaxed);
                    }
                    return Err(error);
                };
                if token.is_cancelled() {
                    return Ok(Default::default());
                }
                if direct_allowed {
                    if direct_mode {
                        // The remembered system route hit its limit; fall back to the
                        // configured proxy once before entering rotation.
                        direct_mode = false;
                        direct_allowed = false;
                        FREE_MODEL_DIRECT.store(false, Ordering::Relaxed);
                        let proxy = warp::ensure_ready(&state.pool, &egress, &token)
                            .await
                            .with_context(|| {
                                format!(
                                    "{} is not ready for the free model. Connect {} or disable egress routing in Settings → WARP.",
                                    egress.provider.label(),
                                    egress.provider.short_label()
                                )
                            })?;
                        request.set_proxy(proxy);
                        visible_any = false;
                        send(StreamEvent::Reset)?;
                        send(StreamEvent::Status {
                            label: "System route rate-limited — retrying via configured egress".into(),
                        })?;
                        continue;
                    }
                    if route_warp {
                        // Shared SOCKS5/WARP exits are often rate-limited while the
                        // system route works, as when running OpenCode directly.
                        direct_mode = true;
                        direct_allowed = false;
                        request.set_proxy(None);
                        visible_any = false;
                        let message = format!(
                            "{} exits hit OpenCode's free limit; retrying through the system connection",
                            egress.provider.short_label()
                        );
                        let _ = warp::record_event(
                            &state.pool,
                            "fallback",
                            Some("direct-free-limit"),
                            None,
                            None,
                            true,
                            0,
                            0,
                            Some(&message),
                        )
                        .await;
                        let _ = window.app_handle().emit(
                            "warp-status",
                            serde_json::json!({
                                "stage": "fallback",
                                "provider": "system",
                                "from": egress.provider,
                                "message": message,
                            }),
                        );
                        send(StreamEvent::Reset)?;
                        send(StreamEvent::Status {
                            label: format!("{message}…"),
                        })?;
                        continue;
                    }
                }
                if direct_mode {
                    // The direct retry hit the same limit; restore the configured
                    // proxy and let the rotation/fallback path take over.
                    direct_mode = false;
                    FREE_MODEL_DIRECT.store(false, Ordering::Relaxed);
                    let proxy = warp::ensure_ready(&state.pool, &egress, &token)
                        .await
                        .with_context(|| {
                            format!(
                                "{} is not ready for the free model. Connect {} or disable egress routing in Settings → WARP.",
                                egress.provider.label(),
                                egress.provider.short_label()
                            )
                        })?;
                    request.set_proxy(proxy);
                    send(StreamEvent::Reset)?;
                }
                if !egress.enabled || !egress.auto_rotate || !egress.route_free_model {
                    let reason = if !egress.enabled {
                        "auto-rotate-off"
                    } else if !egress.route_free_model {
                        "route-free-model-off"
                    } else {
                        "auto-rotate-off"
                    };
                    let _ = warp::record_event(
                        &state.pool,
                        "free-limit",
                        Some(reason),
                        None,
                        None,
                        false,
                        0,
                        0,
                        Some(&limit.message),
                    )
                    .await;
                    bail!(
                        "{} Enable {} routing and auto-rotation in WARP settings to rotate automatically.",
                        limit.message,
                        egress.provider.short_label()
                    );
                }
                if egress.max_rotations == 0 {
                    let _ = warp::record_event(
                        &state.pool,
                        "free-limit",
                        Some("max-rotations-zero"),
                        None,
                        None,
                        false,
                        0,
                        0,
                        Some(&limit.message),
                    )
                    .await;
                    bail!(
                        "{} Maximum rotations per limit is 0. Raise it in WARP settings.",
                        limit.message
                    );
                }
                let mut blocked_message = None;
                let remaining = egress.max_rotations.saturating_sub(rotations);
                if remaining == 0 {
                    let message = format!(
                        "All {} {} rotations for this request were used and the free limit is still active.",
                        egress.max_rotations,
                        egress.provider.short_label()
                    );
                    let _ = warp::record_event(
                        &state.pool,
                        "free-limit",
                        Some("exhausted"),
                        None,
                        None,
                        false,
                        rotations,
                        0,
                        Some(&message),
                    )
                    .await;
                    blocked_message = Some(format!("{} {message}", limit.message));
                } else {
                    send(StreamEvent::Status {
                        label: format!(
                            "Free limit — rotating {} ({}/{})",
                            egress.provider.short_label(),
                            rotations + 1,
                            egress.max_rotations
                        ),
                    })?;
                    let _ = window.app_handle().emit(
                        "warp-status",
                        serde_json::json!({
                            "stage": "rotating",
                            "provider": egress.provider,
                            "reason": "free-limit",
                            "attempt": rotations + 1,
                            "maxRotations": egress.max_rotations,
                        }),
                    );
                    let mut rotation_config = egress.clone();
                    rotation_config.max_rotations = remaining;
                    let outcome =
                        warp::rotate(&state.pool, &rotation_config, Some("free-limit"), &token).await;
                    rotations = rotations.saturating_add(outcome.attempts);
                    let _ = window.app_handle().emit(
                        "warp-status",
                        serde_json::json!({
                            "stage": "rotated",
                            "provider": egress.provider,
                            "success": outcome.success,
                            "attempts": rotations,
                            "oldIp": outcome.old_ip,
                            "newIp": outcome.new_ip,
                            "relay": outcome.relay,
                            "message": outcome.message,
                        }),
                    );
                    if token.is_cancelled() {
                        return Ok(Default::default());
                    }
                    if !outcome.success {
                        let _ = warp::record_event(
                            &state.pool,
                            "free-limit",
                            Some("rotation-failed"),
                            outcome.old_ip.as_deref(),
                            outcome.new_ip.as_deref(),
                            false,
                            rotations,
                            0,
                            Some(&outcome.message),
                        )
                        .await;
                        blocked_message = Some(format!(
                            "{} {} rotation failed after {} attempt(s): {}",
                            limit.message,
                            egress.provider.short_label(),
                            outcome.attempts,
                            outcome.message
                        ));
                    } else if route_warp {
                        let proxy = warp::ensure_ready(&state.pool, &egress, &token)
                            .await
                            .with_context(|| format!("{} is not ready after rotation", egress.provider.label()))?;
                        request.set_proxy(proxy);
                    }
                }
                if let Some(message) = blocked_message {
                    if egress.provider == warp::Provider::Mullvad && !warp_fallback_tried && route_warp {
                        warp_fallback_tried = true;
                        match free_model_warp_fallback(
                            &state.pool,
                            &window,
                            &mut request,
                            &mut egress,
                            &token,
                        )
                        .await
                        {
                            Ok(true) => {
                                rotations = 0;
                                visible_any = false;
                                send(StreamEvent::Reset)?;
                                send(StreamEvent::Status {
                                    label: "Mullvad exits rate-limited — retrying via Cloudflare WARP".into(),
                                })?;
                                let _ = window.app_handle().emit("analytics-update", ());
                                continue;
                            }
                            Ok(false) => bail!("{message}"),
                            Err(error) => {
                                let detail = format!("{error:#}");
                                let _ = warp::record_event(
                                    &state.pool,
                                    "fallback",
                                    Some("mullvad-free-limit"),
                                    None,
                                    None,
                                    false,
                                    0,
                                    0,
                                    Some(&detail),
                                )
                                .await;
                                bail!("{message} Cloudflare WARP fallback failed: {detail}");
                            }
                        }
                    }
                    bail!("{message}");
                }
                visible_any = false;
                send(StreamEvent::Reset)?;
                let _ = window.app_handle().emit("analytics-update", ());
            };
            total_usage.merge(&usage);
            if !allow_tools {
                break total_usage;
            }
            let calls = tools::extract(&full_text, mode);
            if calls.is_empty() {
                break total_usage;
            }
            rounds += 1;
            // No round or batch cap. Tool rounds continue until the model stops
            // emitting tool blocks, the context guard trips, or the user cancels.
            send(StreamEvent::Status {
                label: format!(
                    "Running {} tool action{}",
                    calls.len(),
                    if calls.len() == 1 { "" } else { "s" }
                ),
            })?;
            let mut outcomes = Vec::new();
            let mut pending = stream::iter(calls.into_iter().map(|call| {
                let ctx = tool_ctx.clone();
                async move { tools::execute(&ctx, call).await }
            }))
            .buffer_unordered(MAX_PARALLEL_TOOL_CALLS);
            while let Some(outcome) = pending.next().await {
                send(StreamEvent::Activity {
                    label: outcome.activity.clone(),
                    ok: outcome.ok,
                })?;
                outcomes.push(outcome);
            }
            let result_text = tools::format_results(&outcomes);
            request
                .append_tool_exchange(&full_text, &result_text)
                .map_err(anyhow::Error::from)?;
            if visible_any {
                send(StreamEvent::Text {
                    text: "\n\n".into(),
                })?;
            }
        };
        Ok(final_usage)
    }
    .await;
    let report = result
        .as_ref()
        .map(|usage| usage.report())
        .unwrap_or_default();
    let status = if token.is_cancelled() {
        "cancelled"
    } else if result.is_ok() {
        "ok"
    } else {
        "error"
    };
    let error_text = result.as_ref().err().map(|error| format!("{error:#}"));
    if let Err(error) = analytics::record(
        &state.pool,
        analytics::RequestRecord {
            chat_id: chat_id.as_deref(),
            request_id: &id,
            provider,
            model: &model,
            status,
            error: error_text.as_deref(),
            usage: report,
            duration_ms: started.elapsed().as_millis() as u64,
            rotations,
        },
    )
    .await
    {
        eprintln!("snowman: could not record token analytics: {error:#}");
    }
    let _ = window.app_handle().emit("analytics-update", ());
    state.finish();
    result.map_err(message)
}
#[tauri::command]
async fn warp_config(state: State<'_, AppState>) -> Reply<warp::Config> {
    warp::load_config(&state.pool).await.map_err(message)
}

#[tauri::command]
async fn warp_save_config(
    state: State<'_, AppState>,
    config: warp::Config,
) -> Reply<warp::Config> {
    clear_egress_fallback();
    let saved = warp::save_config(&state.pool, &config)
        .await
        .map_err(message)?;
    warp::apply_config(&saved).await.map_err(message)?;
    Ok(saved)
}

#[tauri::command]
async fn warp_status(state: State<'_, AppState>) -> Reply<warp::Status> {
    let config = warp::load_config(&state.pool).await.map_err(message)?;
    Ok(warp::status(&config).await)
}

#[tauri::command]
async fn warp_connect(state: State<'_, AppState>) -> Reply<warp::Status> {
    clear_egress_fallback();
    let config = warp::load_config(&state.pool).await.map_err(message)?;
    let token = CancellationToken::new();
    warp::connect(&state.pool, &config, &token)
        .await
        .map_err(message)
}

#[tauri::command]
async fn warp_disconnect(state: State<'_, AppState>) -> Reply<warp::Status> {
    clear_egress_fallback();
    let config = warp::load_config(&state.pool).await.map_err(message)?;
    let token = CancellationToken::new();
    warp::disconnect(&state.pool, &config, &token)
        .await
        .map_err(message)
}

#[tauri::command]
async fn warp_rotate(state: State<'_, AppState>) -> Reply<warp::RotationOutcome> {
    clear_egress_fallback();
    let config = warp::load_config(&state.pool).await.map_err(message)?;
    let token = CancellationToken::new();
    Ok(warp::rotate(&state.pool, &config, Some("manual"), &token).await)
}

#[tauri::command]
async fn warp_probe(state: State<'_, AppState>) -> Reply<warp::Probe> {
    let config = warp::load_config(&state.pool).await.map_err(message)?;
    Ok(warp::probe(&config).await)
}

#[tauri::command]
async fn warp_events(
    state: State<'_, AppState>,
    limit: Option<u32>,
) -> Reply<Vec<analytics::WarpEvent>> {
    analytics::warp_events(&state.pool, limit.unwrap_or(30))
        .await
        .map_err(message)
}

#[tauri::command]
async fn mullvad_relays() -> Reply<warp::mullvad::RelayCatalog> {
    warp::mullvad_catalog(45).await.map_err(message)
}

#[tauri::command]
async fn analytics_summary(
    state: State<'_, AppState>,
    days: Option<u32>,
) -> Reply<analytics::Summary> {
    analytics::summary(&state.pool, days)
        .await
        .map_err(message)
}

#[tauri::command]
fn stop_operation(state: State<'_, AppState>, id: String) -> Reply<()> {
    let active = state.active.lock().map_err(message)?;
    if let Some((current, token, _)) = active.as_ref() {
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
    let token = state.start(id, false)?;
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
            #[cfg(target_os = "linux")]
            background::listen(app.handle().clone(), &directory)?;
            app.manage(background::Background::default());
            let pool =
                tauri::async_runtime::block_on(store::open(&directory.join("workspace.sqlite3")))
                    .map_err(|error| std::io::Error::other(error.to_string()))?;
            app.manage(dictation::Recorder::default());
            app.manage(AppState {
                pool,
                directory,
                island_context: Mutex::new(Value::Null),
                active: Mutex::new(None),
                file_writes: Mutex::new(()),
            });
            Ok(())
        })
        .on_menu_event(|app, event| match event.id().as_ref() {
            "restore" => {
                let _ = background::show_workspace(app.clone());
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "main" && window.state::<background::Background>().enabled() {
                    api.prevent_close();
                    window.state::<dictation::Recorder>().cancel("main");
                    let _ = tauri::Emitter::emit(window, "workspace-hidden", ());
                    if window.hide().is_err() {
                        let _ = window.minimize();
                    }
                }
            }
            if matches!(event, tauri::WindowEvent::Destroyed) {
                window.state::<dictation::Recorder>().cancel(window.label());
            }
            if window.label() == "island" && matches!(event, tauri::WindowEvent::Destroyed) {
                let state = window.state::<AppState>();
                if let Ok(active) = state.active.lock() {
                    if let Some((_, token, true)) = active.as_ref() {
                        token.cancel();
                    }
                };
            }
            if window.label() == "main" && matches!(event, tauri::WindowEvent::Destroyed) {
                if let Some(island) = window.get_webview_window("island") {
                    let _ = island.destroy();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            changes::review_change,
            changes::apply_change,
            changes::open_local_text,
            access::file_access,
            access::set_file_access,
            access::read_named_paths,
            background::set_background,
            background::show_workspace,
            background::quit_snowman,
            island_context,
            island_chats,
            island_chat,
            history::codex_chats,
            history::codex_messages,
            dictation::live_dictation,
            dictation::finish_dictation,
            dictation::transcribe_handy,
            plugins::codex_plugins,
            plugins::codex_plugin_change,
            island::workspace_command,
            island::island_chat_action,
            island::island_sync,
            island::set_island,
            island::resize_island,
            load_workspace,
            save_workspace,
            has_credential,
            codex_accounts,
            codex_account_add,
            codex_account_select,
            codex_account_remove,
            codex_account_connect,
            codex_account_disconnect,
            codex_account_check,
            codex_limits,
            stream_chat,
            warp_config,
            warp_save_config,
            warp_status,
            warp_connect,
            warp_disconnect,
            warp_rotate,
            warp_probe,
            warp_events,
            mullvad_relays,
            analytics_summary,
            stop_operation,
            run_task,
            account_connect,
            account_check,
            account_disconnect,
            transcribe,
            build_info,
            workspace::choose_project,
            workspace::list_files,
            workspace::read_file,
            workspace::choose_text,
            workspace::choose_attachment,
            workspace::export_markdown,
            workspace::save_file,
            workspace::preview_edit,
            workspace::apply_edit,
            workspace::search_files
        ])
        .run(tauri::generate_context!())
        .expect("could not start snowman");
}
