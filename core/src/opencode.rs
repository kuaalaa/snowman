use anyhow::{bail, ensure, Context, Result};
use serde_json::{json, Value};
use std::{fmt, fs, path::Path, process::Stdio, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::Command,
};
use tokio_util::sync::CancellationToken;

const BRIDGE_NOTE: &str =
    "Reply directly in text. Do not call OpenCode's built-in tools; if Snowman's instructions describe snowman-read, snowman-edit, snowman-shell or snowman-file blocks, emit those blocks as plain text and Snowman will execute them.";

/// OpenCode reports the free-model quota as a terminal error event with exit code 0.
#[derive(Debug)]
pub struct FreeLimit {
    pub message: String,
    pub retry_after_ms: Option<u64>,
}

impl fmt::Display for FreeLimit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for FreeLimit {}

pub fn free_limit(error: &anyhow::Error) -> Option<&FreeLimit> {
    error.downcast_ref()
}

fn parse_free_limit(event: &Value) -> Option<FreeLimit> {
    if event["type"] != "error" {
        return None;
    }
    let error = &event["error"];
    let message = error["message"]
        .as_str()
        .unwrap_or("Free usage limit reached.");
    let kind = error["type"].as_str().unwrap_or("").to_ascii_lowercase();
    let lower = message.to_ascii_lowercase();
    let status = error["status"].as_u64().or_else(|| error["statusCode"].as_u64());
    let quota = kind == "provider.free-limit"
        || kind.contains("rate-limit")
        || kind.contains("rate_limit")
        || kind.contains("usage-limit")
        || status == Some(429)
        || lower.contains("free usage limit")
        || lower.contains("rate limit")
        || lower.contains("too many requests");
    quota.then(|| FreeLimit {
        message: message.to_owned(),
        retry_after_ms: error["retryAfterMs"]
            .as_u64()
            .or_else(|| error["retry_after_ms"].as_u64()),
    })
}

fn assistant_text(event: &Value) -> Option<&str> {
    if event["type"] == "text" && event["part"]["type"] == "text" {
        event["part"]["text"].as_str()
    } else {
        None
    }
}

fn reasoning_text(event: &Value) -> Option<&str> {
    if event["type"] == "reasoning" {
        event["part"]["text"]
            .as_str()
            .or_else(|| event["part"]["reasoning"].as_str())
    } else {
        None
    }
}

fn agent_config(workspace: &Path, instructions: &str) -> Result<String> {
    // YAML accepts a JSON string, so paths containing spaces or backslashes stay quoted.
    let scope = serde_json::to_string(&format!("{}/**", workspace.display()))?;
    // Keep one harmless read tool in the request: the free-model gateway only accepts
    // OpenCode-shaped agent requests that include a tool schema. steps=1 stops tool loops.
    Ok(format!(
        "---\ndescription: Snowman chat backend\nmode: primary\nsteps: 1\ntools:\n  \"*\": false\n  read: true\npermission:\n  read:\n    \"*\": deny\n    {scope}: allow\n---\n{instructions}\n\n{BRIDGE_NOTE}\n"
    ))
}

pub(crate) fn history_prompt(turns: &[crate::inference::Turn]) -> String {
    if turns.len() == 1 && turns[0].role == "user" {
        let content = turns[0].prompt_content();
        return content;
    }
    let mut prompt = String::from(
        "Continue the conversation below as the assistant. Reply to the final user message. Do not repeat the transcript or call tools.\n\n",
    );
    for turn in turns {
        prompt.push_str(&format!(
            "<{}>\n{}\n</{}>\n\n",
            turn.role,
            turn.prompt_content(),
            turn.role
        ));
    }
    prompt.push_str("Assistant reply:");
    prompt
}

pub async fn run(
    model: &str,
    instructions: &str,
    prompt: String,
    images: &[crate::inference::ImagePart],
    proxy: Option<&str>,
    cancel: CancellationToken,
    mut emit: impl FnMut(crate::inference::Chunk) -> Result<()>,
) -> Result<crate::usage::Usage> {
    let directory = tempfile::tempdir().context("Could not create an OpenCode workspace")?;
    let root = directory.path();
    let workspace = root.join("work");
    let agent_dir = workspace.join(".opencode/agent");
    fs::create_dir_all(&agent_dir)?;
    for dir in ["config", "data", "state", "cache", "home"] {
        fs::create_dir_all(root.join(dir))?;
    }
    fs::write(
        agent_dir.join("snowman.md"),
        agent_config(&workspace, instructions)?,
    )?;
    let attachment_dir = root.join("attachments");
    fs::create_dir_all(&attachment_dir)?;
    let mut image_files = Vec::new();
    for (index, image) in images.iter().enumerate() {
        let file = attachment_dir.join(format!(
            "image-{index}.{}",
            crate::inference::image_extension(&image.mime)
        ));
        fs::write(&file, crate::inference::decode_image(image)?)
            .with_context(|| format!("Could not prepare image {}", image.path))?;
        image_files.push(file);
    }

    let mut command = Command::new("opencode");
    command
        .current_dir(&workspace)
        .env("HOME", root.join("home"))
        .env("XDG_CONFIG_HOME", root.join("config"))
        .env("XDG_DATA_HOME", root.join("data"))
        .env("XDG_STATE_HOME", root.join("state"))
        .env("XDG_CACHE_HOME", root.join("cache"));
    if let Some(proxy) = proxy {
        // OpenCode's fetch stack honours both cases; clear conflicting overrides.
        command
            .env("HTTPS_PROXY", proxy)
            .env("https_proxy", proxy)
            .env("HTTP_PROXY", proxy)
            .env("http_proxy", proxy)
            .env_remove("ALL_PROXY")
            .env_remove("all_proxy")
            .env_remove("NO_PROXY")
            .env_remove("no_proxy");
    }
    command.args([
        "run",
        "--standalone",
        "--archived",
        "--thinking",
        "--format",
        "json",
        "--title",
        "Snowman",
        "--agent",
        "snowman",
    ]);
    command.arg("-m").arg(format!("opencode/{model}"));
    for file in &image_files {
        command.arg("-f").arg(file);
    }
    command
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    // Do not let a parent OpenCode session or config redirect the isolated worker.
    for (key, _) in std::env::vars_os() {
        if key.to_string_lossy().starts_with("OPENCODE") {
            command.env_remove(key);
        }
    }

    let mut child = command
        .spawn()
        .context("Install the official OpenCode CLI and make it available on PATH")?;
    let mut input = child.stdin.take().context("OpenCode input unavailable")?;
    let mut lines =
        BufReader::new(child.stdout.take().context("OpenCode output unavailable")?).lines();

    let session = async {
        input
            .write_all(prompt.as_bytes())
            .await
            .context("OpenCode did not accept the request")?;
        drop(input);
        let mut emitted = false;
        let mut completed = false;
        let mut usage = crate::usage::Usage::default();
        while let Some(line) = lines.next_line().await? {
            if line.trim().is_empty() {
                continue;
            }
            let event: Value = serde_json::from_str(&line).context("Invalid OpenCode event")?;
            if let Some(limit) = parse_free_limit(&event) {
                return Err(limit.into());
            }
            if event["type"] == "error" {
                let message = event["error"]["message"]
                    .as_str()
                    .unwrap_or("OpenCode rejected the request");
                bail!("{message}");
            }
            if let Some(reasoning) = reasoning_text(&event) {
                emit(crate::inference::Chunk::Thinking(reasoning.to_owned()))?;
            }
            if let Some(text) = assistant_text(&event) {
                if emitted {
                    emit(crate::inference::Chunk::Text("\n\n".into()))?;
                }
                emit(crate::inference::Chunk::Text(text.to_owned()))?;
                emitted = true;
            }
            if event["type"] == "step_finish" {
                let reason = event["part"]["reason"].as_str().unwrap_or("");
                let tokens = &event["part"]["tokens"];
                usage.observe(&json!({"usage": {
                    "input_tokens": tokens["input"].as_u64().unwrap_or(0),
                    "cache_read_input_tokens": tokens["cache"]["read"].as_u64().unwrap_or(0),
                    "cache_creation_input_tokens": tokens["cache"]["write"].as_u64().unwrap_or(0),
                    "output_tokens": tokens["output"].as_u64().unwrap_or(0),
                    "reasoning_tokens": tokens["reasoning"].as_u64().unwrap_or(0),
                }}));
                match reason {
                    "stop" => completed = true,
                    "length" => {
                        bail!("The model reached its output limit. Partial output was saved.")
                    }
                    _ => {}
                }
            }
        }
        let status = child.wait().await?;
        ensure!(
            status.success() && completed && emitted,
            "OpenCode returned no complete answer. Check the OpenCode CLI installation and free model availability."
        );
        Ok(usage)
    };

    tokio::select! {
        _ = cancel.cancelled() => Ok(Default::default()),
        result = tokio::time::timeout(Duration::from_secs(3600), session) => result.context("OpenCode timed out")?,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn forwards_text_events_and_ignores_other_event_types() {
        assert_eq!(
            assistant_text(&json!({
                "type": "text",
                "part": {"type": "text", "text": "hello"}
            })),
            Some("hello")
        );
        assert_eq!(
            assistant_text(&json!({"type": "step_start", "part": {"type": "step-start"}})),
            None
        );
        assert_eq!(
            assistant_text(&json!({"type": "reasoning", "part": {"type": "reasoning"}})),
            None
        );
    }

    #[test]
    fn series_prompt_preserves_prior_turns() {
        let turns: Vec<crate::inference::Turn> = serde_json::from_value(json!([
            {"role": "user", "content": "first"},
            {"role": "assistant", "content": "reply"},
            {"role": "user", "content": "second"}
        ]))
        .unwrap();
        let prompt = history_prompt(&turns);
        assert!(prompt.contains("<user>\nfirst\n</user>"));
        assert!(prompt.contains("<assistant>\nreply\n</assistant>"));
        assert!(prompt.ends_with("<user>\nsecond\n</user>\n\nAssistant reply:"));
        let single: Vec<crate::inference::Turn> =
            serde_json::from_value(json!([{"role": "user", "content": "plain"}])).unwrap();
        assert_eq!(history_prompt(&single), "plain");
    }

    #[test]
    fn classifies_free_usage_limit_events() {
        let limit = parse_free_limit(&json!({
            "type": "error",
            "error": {
                "type": "provider.free-limit",
                "status": 429,
                "message": "Free usage limit reached. Connect a provider to continue.",
                "retryAfterMs": 60000
            }
        }))
        .expect("quota event should classify as a free limit");
        assert!(limit.message.contains("Free usage limit reached"));
        assert_eq!(limit.retry_after_ms, Some(60000));
        assert!(parse_free_limit(&json!({
            "type": "error",
            "error": {"type": "provider.auth", "message": "Invalid credentials"}
        }))
        .is_none());
        let too_many = parse_free_limit(&json!({
            "type": "error",
            "error": {"type": "api_error", "status": 429, "message": "Too many requests"}
        }))
        .expect("HTTP 429 should rotate the free-model egress");
        assert!(too_many.message.contains("Too many"));
        assert!(parse_free_limit(&json!({"type": "text", "part": {"type": "text", "text": "ok"}})).is_none());
    }

    #[test]
    fn agent_config_keeps_backslashes_quoted_in_permission_scope() {
        let config = agent_config(Path::new(r"C:\Temp\snow man\work"), "system").unwrap();
        assert!(config.contains(r#""C:\\Temp\\snow man\\work/**": allow"#));
        assert!(config.contains("steps: 1"));
        assert!(config.ends_with(&format!("{BRIDGE_NOTE}\n")));
    }
}
