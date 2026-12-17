use anyhow::{bail, ensure, Context, Result};
use serde::Serialize;
use std::{path::Path, process::Stdio, time::Duration};
use tokio::{
    io::{AsyncRead, AsyncReadExt},
    process::Command,
};
use tokio_util::sync::CancellationToken;

#[derive(Serialize)]
pub struct Output {
    pub stdout: String,
    pub stderr: String,
    pub code: Option<i32>,
}

async fn read_output(mut stream: impl AsyncRead + Unpin) -> Result<String> {
    let mut captured = Vec::new();
    let mut chunk = [0u8; 4096];
    let mut truncated = false;
    loop {
        let count = stream.read(&mut chunk).await?;
        if count == 0 {
            break;
        }
        let keep = count.min((256 * 1024usize).saturating_sub(captured.len()));
        captured.extend_from_slice(&chunk[..keep]);
        truncated |= keep < count;
    }
    let mut text = String::from_utf8_lossy(&captured).into_owned();
    if truncated {
        text.push_str("\n[Output truncated]");
    }
    Ok(text)
}

pub async fn run(root: &Path, task: &str, cancel: CancellationToken) -> Result<Output> {
    let (program, args): (&str, &[&str]) = match task {
        "git-status" => (
            "git",
            &[
                "--no-optional-locks",
                "-c",
                "core.fsmonitor=false",
                "status",
                "--short",
            ],
        ),
        "cargo-test" => ("cargo", &["test", "--locked"]),
        "cargo-check" => ("cargo", &["check", "--locked"]),
        #[cfg(not(target_os = "windows"))]
        "npm-test" => ("npm", &["test"]),
        _ => bail!("Task is outside the supported command list"),
    };
    ensure!(root.is_dir(), "Project folder is unavailable");
    let mut command = Command::new(program);
    // Build and test tasks execute project-owned code after native user approval.
    command
        .current_dir(root)
        .args(args)
        .kill_on_drop(true)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (name, _) in std::env::vars_os() {
        let upper = name.to_string_lossy().to_ascii_uppercase();
        if [
            "TOKEN",
            "SECRET",
            "PASSWORD",
            "API_KEY",
            "CREDENTIAL",
            "COOKIE",
        ]
        .iter()
        .any(|part| upper.contains(part))
        {
            command.env_remove(name);
        }
    }
    let mut child = command
        .spawn()
        .with_context(|| format!("Could not launch {program}. Check your PATH."))?;
    let stdout = child.stdout.take().context("Missing command stdout")?;
    let stderr = child.stderr.take().context("Missing command stderr")?;
    let result = tokio::select! {
        _ = cancel.cancelled() => bail!("Task stopped"),
        result = tokio::time::timeout(Duration::from_secs(180), async {
            tokio::try_join!(async { Ok(child.wait().await?) }, read_output(stdout), read_output(stderr))
        }) => result.context("Task timed out")??,
    };
    Ok(Output {
        code: result.0.code(),
        stdout: result.1,
        stderr: result.2,
    })
}
