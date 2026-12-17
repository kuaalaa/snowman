use anyhow::{ensure, Context, Result};
use serde_json::Value;
use std::{process::Stdio, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::Command,
};
use tokio_util::sync::CancellationToken;

fn assistant_text(event: &Value) -> Option<&str> {
    if event["type"] == "item.completed" && event["item"]["type"] == "agent_message" {
        event["item"]["text"].as_str()
    } else {
        None
    }
}

pub async fn run(
    model: &str,
    prompt: Vec<u8>,
    cancel: CancellationToken,
    mut emit: impl FnMut(&str) -> Result<()>,
) -> Result<crate::usage::Usage> {
    // Never run in an imported repository or pass conversation data on the command line.
    let directory = tempfile::tempdir()?;
    let mut command = Command::new("codex");
    command
        .current_dir(directory.path())
        .env_remove("OPENAI_API_KEY")
        .env_remove("CODEX_API_KEY")
        .env_remove("OPENAI_BASE_URL")
        .args([
            "exec",
            "--ignore-user-config",
            "--ignore-rules",
            "--ephemeral",
            "--skip-git-repo-check",
            "--sandbox",
            "read-only",
            "--json",
            "--disable",
            "hooks",
            "--disable",
            "shell_tool",
            "--disable",
            "multi_agent",
            "--disable",
            "apps",
            "-c",
            "approval_policy=\"never\"",
            "-c",
            "web_search=\"disabled\"",
            "-c",
            "cli_auth_credentials_store=\"keyring\"",
            "--model",
            model,
            "-",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    let mut child = command
        .spawn()
        .context("Install the official Codex CLI and make it available on PATH")?;
    let mut input = child.stdin.take().context("Codex input unavailable")?;
    let mut lines =
        BufReader::new(child.stdout.take().context("Codex output unavailable")?).lines();
    let session =
        async {
            input
                .write_all(&prompt)
                .await
                .context("Codex did not accept the request")?;
            drop(input);
            let mut emitted = false;
            let mut completed = false;
            let mut usage = crate::usage::Usage::default();
            while let Some(line) = lines.next_line().await? {
                let event: Value = serde_json::from_str(&line).context("Invalid Codex event")?;
                ensure!(
                    event["type"] != "turn.failed",
                    "Codex failed. Check your account and access to this model."
                );
                if event["type"] == "turn.completed" {
                    usage.observe(&event);
                    completed = true;
                }
                if let Some(text) = assistant_text(&event) {
                    if emitted {
                        emit("\n\n")?;
                    }
                    emit(text)?;
                    emitted = true;
                }
            }
            ensure!(child.wait().await?.success() && completed && emitted,
            "Codex returned no complete answer. Check your login, CLI version and model access.");
            Ok(usage)
        };
    tokio::select! {
        _ = cancel.cancelled() => Ok(Default::default()),
        result = tokio::time::timeout(Duration::from_secs(300), session) => result.context("Codex timed out")?,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn forwards_only_completed_messages() {
        let mut event =
            json!({"type":"item.completed","item":{"type":"reasoning","text":"hidden"}});
        assert_eq!(assistant_text(&event), None);
        event["item"]["type"] = json!("agent_message");
        assert_eq!(assistant_text(&event), Some("hidden"));
    }
}

pub async fn limits() -> Result<Vec<crate::usage::Window>> {
    use serde_json::json;
    let directory = tempfile::tempdir()?;
    let mut child = Command::new("codex")
        .current_dir(directory.path())
        .args(["app-server", "-c", "cli_auth_credentials_store=\"keyring\""])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .context("Install the Codex CLI to check limits")?;
    let mut input = child.stdin.take().context("Codex input unavailable")?;
    let mut lines =
        BufReader::new(child.stdout.take().context("Codex output unavailable")?).lines();
    let read = async {
        let init = json!({"id":1,"method":"initialize","params":{"clientInfo":{"name":"snowman","version":"0.1.0"}}});
        input.write_all(format!("{init}\n").as_bytes()).await?;
        while let Some(line) = lines.next_line().await? {
            let event: Value = serde_json::from_str(&line)?;
            if event["id"] == 1 {
                input.write_all(b"{\"method\":\"initialized\"}\n{\"method\":\"account/rateLimits/read\",\"id\":2}\n").await?;
            } else if event["id"] == 2 {
                let rates = &event["result"]["rateLimits"];
                let windows: Vec<_> = ["primary", "secondary"]
                    .iter()
                    .filter_map(|k| {
                        serde_json::from_value::<crate::usage::Window>(rates[*k].clone()).ok()
                    })
                    .collect();
                ensure!(
                    !windows.is_empty(),
                    "No Codex limits reported. Check your Codex sign-in."
                );
                return Ok(windows);
            }
        }
        anyhow::bail!("Codex limits unavailable")
    };
    let result = tokio::time::timeout(Duration::from_secs(12), read).await;
    let _ = child.kill().await;
    result.context("Codex limit check timed out")?
}
