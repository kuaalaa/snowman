use crate::inference::Chunk;
use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Output, Stdio},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::Command,
};
use tokio_util::sync::CancellationToken;

const REGISTRY_FILE: &str = "codex-accounts.json";
const KEYRING_SERVICE: &str = "Codex Auth";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Account {
    pub id: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Registry {
    pub accounts: Vec<Account>,
    #[serde(default)]
    pub active: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountView {
    pub id: String,
    pub label: String,
    pub active: bool,
    pub connected: bool,
    pub legacy: bool,
}

fn registry_path(data_dir: &Path) -> PathBuf {
    data_dir.join(REGISTRY_FILE)
}

fn home_dir() -> Result<PathBuf> {
    Ok(PathBuf::from(
        std::env::var_os("HOME").context("Home folder unavailable")?,
    ))
}

pub fn ensure_registry(data_dir: &Path) -> Result<Registry> {
    let path = registry_path(data_dir);
    if path.exists() {
        return load_registry(data_dir);
    }
    let registry = Registry {
        accounts: vec![Account {
            id: "default".into(),
            label: "Codex CLI".into(),
            home: None,
        }],
        active: Some("default".into()),
    };
    save_registry(data_dir, &registry)?;
    Ok(registry)
}

pub fn load_registry(data_dir: &Path) -> Result<Registry> {
    match fs::read(registry_path(data_dir)) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Registry::default()),
        Err(error) => Err(error.into()),
    }
}

pub fn save_registry(data_dir: &Path, registry: &Registry) -> Result<()> {
    use std::io::Write;
    let mut draft = tempfile::NamedTempFile::new_in(data_dir)?;
    draft.write_all(&serde_json::to_vec_pretty(registry)?)?;
    draft.persist(registry_path(data_dir))?;
    Ok(())
}

pub fn add_account(data_dir: &Path, label: &str) -> Result<Account> {
    let mut registry = ensure_registry(data_dir)?;
    let account = create_account(data_dir, label)?;
    registry.accounts.push(account.clone());
    if registry.active.is_none() {
        registry.active = Some(account.id.clone());
    }
    save_registry(data_dir, &registry)?;
    Ok(account)
}

pub fn select_account(data_dir: &Path, id: &str) -> Result<()> {
    let mut registry = ensure_registry(data_dir)?;
    ensure!(
        registry.accounts.iter().any(|account| account.id == id),
        "Codex account not found"
    );
    registry.active = Some(id.to_owned());
    save_registry(data_dir, &registry)
}

pub fn remove_account(data_dir: &Path, id: &str) -> Result<()> {
    let mut registry = ensure_registry(data_dir)?;
    let Some(position) = registry.accounts.iter().position(|account| account.id == id) else {
        bail!("Codex account not found");
    };
    ensure!(
        registry.accounts.len() > 1,
        "Keep at least one Codex account slot"
    );
    let account = registry.accounts.remove(position);
    if registry.active.as_deref() == Some(id) {
        registry.active = registry.accounts.first().map(|account| account.id.clone());
    }
    remove_account_dir(&account)?;
    save_registry(data_dir, &registry)
}

pub fn next_connected_account(data_dir: &Path, tried: &[String]) -> Result<Option<Account>> {
    let registry = ensure_registry(data_dir)?;
    Ok(registry
        .accounts
        .into_iter()
        .filter(|account| !tried.contains(&account.id))
        .find(|account| connected(account)))
}

pub fn create_account(data_dir: &Path, label: &str) -> Result<Account> {
    let label = label.trim();
    ensure!(
        !label.is_empty() && label.chars().count() <= 60,
        "Enter an account label up to 60 characters."
    );
    let id = format!(
        "acct-{}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    );
    let directory = data_dir.join("codex-accounts").join(&id);
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(&directory)?;
    let home = directory
        .to_str()
        .context("Account folder path must use Unicode")?
        .to_owned();
    Ok(Account {
        id,
        label: label.to_owned(),
        home: Some(home),
    })
}

pub fn remove_account_dir(account: &Account) -> Result<()> {
    if let Some(home) = &account.home {
        let path = PathBuf::from(home);
        if path.exists() {
            fs::remove_dir_all(path)?;
        }
    }
    Ok(())
}

fn has_token_record(text: &str) -> bool {
    let Ok(value) = serde_json::from_str::<Value>(text) else {
        return false;
    };
    let token = |key: &str| {
        value["tokens"][key]
            .as_str()
            .is_some_and(|text| !text.trim().is_empty())
    };
    token("access_token")
        || token("refresh_token")
        || value["OPENAI_API_KEY"]
            .as_str()
            .is_some_and(|text| !text.trim().is_empty())
}

fn keyring_key(home: &Path) -> String {
    let canonical = home.canonicalize().unwrap_or_else(|_| home.to_path_buf());
    let digest = Sha256::digest(canonical.to_string_lossy().as_bytes());
    let hex = format!("{digest:x}");
    format!("cli|{}", &hex[..16])
}

fn keyring_connected(home: &Path) -> bool {
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    {
        let Ok(entry) = keyring::Entry::new(KEYRING_SERVICE, &keyring_key(home)) else {
            return false;
        };
        return entry
            .get_password()
            .ok()
            .is_some_and(|secret| has_token_record(&secret));
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        let _ = home;
        false
    }
}

pub fn connected(account: &Account) -> bool {
    let directory = match &account.home {
        Some(home) => PathBuf::from(home),
        None => match home_dir() {
            Ok(home) => home.join(".codex"),
            Err(_) => return false,
        },
    };
    if fs::read_to_string(directory.join("auth.json"))
        .ok()
        .is_some_and(|text| has_token_record(&text))
    {
        return true;
    }
    // The default profile stores its login in the OS keyring; custom profiles use auth.json.
    account.home.is_none() && keyring_connected(&directory)
}

pub fn account_views(data_dir: &Path) -> Result<Vec<AccountView>> {
    let registry = ensure_registry(data_dir)?;
    Ok(registry
        .accounts
        .iter()
        .map(|account| AccountView {
            id: account.id.clone(),
            label: account.label.clone(),
            active: registry.active.as_deref() == Some(account.id.as_str()),
            connected: connected(account),
            legacy: account.home.is_none(),
        })
        .collect())
}

pub fn active_account(data_dir: &Path) -> Result<Option<Account>> {
    let registry = ensure_registry(data_dir)?;
    Ok(registry
        .active
        .as_deref()
        .and_then(|id| registry.accounts.iter().find(|item| item.id == id))
        .cloned())
}

fn configure_account(command: &mut Command, account: &Account) -> Result<()> {
    command.env_remove("OPENAI_API_KEY");
    command.env_remove("CODEX_API_KEY");
    command.env_remove("OPENAI_BASE_URL");
    if let Some(home) = &account.home {
        command.env("CODEX_HOME", home);
    }
    Ok(())
}

fn store_setting(account: &Account) -> &'static str {
    if account.home.is_some() {
        "cli_auth_credentials_store=\"file\""
    } else {
        "cli_auth_credentials_store=\"keyring\""
    }
}

async fn command_output(command: &mut Command, timeout: Duration) -> Result<Output> {
    let result = tokio::time::timeout(timeout, command.output()).await;
    match result {
        Ok(output) => Ok(output.context("Install the official Codex CLI and make it available on PATH")?),
        Err(_) => bail!("Codex did not finish in time"),
    }
}

async fn account_command(account: &Account, args: &[&str], timeout: Duration) -> Result<Output> {
    let mut command = Command::new("codex");
    configure_account(&mut command, account)?;
    command
        .arg("-c")
        .arg(store_setting(account))
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    command_output(&mut command, timeout).await
}

pub async fn login(account: &Account) -> Result<()> {
    let output = account_command(account, &["login"], Duration::from_secs(180)).await?;
    if !output.status.success() {
        let detail = String::from_utf8_lossy(&output.stderr);
        let detail = detail.trim();
        bail!(
            "Codex sign-in did not complete{}",
            if detail.is_empty() {
                String::new()
            } else {
                format!(": {detail}")
            }
        );
    }
    Ok(())
}

pub async fn logout(account: &Account) -> Result<()> {
    if let Some(home) = &account.home {
        let auth = Path::new(home).join("auth.json");
        if auth.exists() {
            fs::remove_file(auth)?;
        }
        let _ = account_command(account, &["logout"], Duration::from_secs(15)).await;
        return Ok(());
    }
    let output = account_command(account, &["logout"], Duration::from_secs(30)).await?;
    ensure!(output.status.success(), "Codex could not sign out");
    Ok(())
}

pub async fn status(account: &Account) -> Result<bool> {
    let output = account_command(account, &["login", "status"], Duration::from_secs(15)).await?;
    Ok(output.status.success())
}

fn assistant_text(event: &Value) -> Option<&str> {
    if event["type"] == "item.completed" && event["item"]["type"] == "agent_message" {
        event["item"]["text"].as_str()
    } else {
        None
    }
}

fn reasoning_text(event: &Value) -> Option<String> {
    if event["type"] != "item.completed" || event["item"]["type"] != "reasoning" {
        return None;
    }
    let parts: Vec<&str> = event["item"]["summary"].as_array()?.iter()
        .filter_map(|part| part["text"].as_str().or_else(|| part.as_str()))
        .filter(|text| !text.trim().is_empty())
        .collect();
    (!parts.is_empty()).then(|| parts.join("\n"))
}

fn event_error(event: &Value) -> Option<String> {
    if !matches!(
        event["type"].as_str(),
        Some("error" | "turn.failed" | "item.completed")
    ) {
        return None;
    }
    let message = event["error"]["message"]
        .as_str()
        .or_else(|| event["error"].as_str())
        .or_else(|| event["message"].as_str())
        .or_else(|| {
            (event["type"] == "item.completed" && event["item"]["type"] == "error")
                .then(|| event["item"]["message"].as_str())
                .flatten()
        })?;
    Some(message.to_owned())
}

pub fn is_limit_error(error: &anyhow::Error) -> bool {
    let message = format!("{error:#}").to_ascii_lowercase();
    [
        "usage limit",
        "rate limit",
        "rate_limit",
        "too many requests",
        "quota",
        "limit reached",
        "limit exceeded",
        "429",
        "insufficient_quota",
        "out of credits",
    ]
    .iter()
    .any(|needle| message.contains(needle))
}

fn sandbox_arg(full_access: bool) -> &'static str {
    if full_access {
        "danger-full-access"
    } else {
        "read-only"
    }
}

pub async fn run(
    model: &str,
    prompt: Vec<u8>,
    images: &[crate::inference::ImagePart],
    home: Option<&Path>,
    full_access: bool,
    cancel: CancellationToken,
    mut emit: impl FnMut(Chunk) -> Result<()>,
) -> Result<crate::usage::Usage> {
    // Never run in an imported repository or pass conversation data on the command line.
    let directory = tempfile::tempdir()?;
    let mut image_files = Vec::new();
    for (index, image) in images.iter().enumerate() {
        let path = directory.path().join(format!(
            "image-{index}.{}",
            crate::inference::image_extension(&image.mime)
        ));
        fs::write(&path, crate::inference::decode_image(image)?)
            .with_context(|| format!("Could not prepare image {}", image.path))?;
        image_files.push(path);
    }
    let mut command = Command::new("codex");
    command
        .current_dir(directory.path())
        .env_remove("OPENAI_API_KEY")
        .env_remove("CODEX_API_KEY")
        .env_remove("OPENAI_BASE_URL");
    if let Some(home) = home {
        command.env("CODEX_HOME", home);
    }
    let store = if home.is_some() {
        "cli_auth_credentials_store=\"file\""
    } else {
        "cli_auth_credentials_store=\"keyring\""
    };
    command
        .args([
            "exec",
            "--ignore-user-config",
            "--ignore-rules",
            "--ephemeral",
            "--skip-git-repo-check",
            "--sandbox",
            sandbox_arg(full_access),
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
            store,
        ]);
    for file in &image_files {
        command.arg("-i").arg(file);
    }
    command
        .args(["--model", model, "-"])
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
    let session = async {
        input
            .write_all(&prompt)
            .await
            .context("Codex did not accept the request")?;
        drop(input);
        let mut emitted = false;
        let mut thinking = false;
        let mut completed = false;
        let mut usage = crate::usage::Usage::default();
        while let Some(line) = lines.next_line().await? {
            let event: Value = serde_json::from_str(&line).context("Invalid Codex event")?;
            if let Some(message) = event_error(&event) {
                bail!("{message}");
            }
            if event["type"] == "turn.completed" {
                usage.observe(&event);
                completed = true;
            }
            if let Some(text) = reasoning_text(&event) {
                if thinking {
                    emit(Chunk::Thinking("\n".into()))?;
                }
                emit(Chunk::Thinking(text))?;
                thinking = true;
            }
            if let Some(text) = assistant_text(&event) {
                if emitted {
                    emit(Chunk::Text("\n\n".into()))?;
                }
                emit(Chunk::Text(text.to_owned()))?;
                emitted = true;
            }
        }
        ensure!(
            child.wait().await?.success() && completed && emitted,
            "Codex returned no complete answer. Check your account, CLI version and model access."
        );
        Ok(usage)
    };
    tokio::select! {
        _ = cancel.cancelled() => Ok(Default::default()),
        result = tokio::time::timeout(Duration::from_secs(3600), session) => result.context("Codex timed out")?,
    }
}

pub async fn limits(home: Option<&Path>) -> Result<Vec<crate::usage::Window>> {
    use serde_json::json;
    let directory = tempfile::tempdir()?;
    let store = if home.is_some() {
        "cli_auth_credentials_store=\"file\""
    } else {
        "cli_auth_credentials_store=\"keyring\""
    };
    let mut command = Command::new("codex");
    command
        .current_dir(directory.path())
        .env_remove("OPENAI_API_KEY")
        .env_remove("CODEX_API_KEY")
        .env_remove("OPENAI_BASE_URL");
    if let Some(home) = home {
        command.env("CODEX_HOME", home);
    }
    let mut child = command
        .args(["app-server", "-c", store])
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
                input
                    .write_all(
                        b"{\"method\":\"initialized\"}\n{\"method\":\"account/rateLimits/read\",\"id\":2}\n",
                    )
                    .await?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn forwards_only_completed_messages() {
        let mut event =
            json!({"type":"item.completed","item":{"type":"reasoning","text":"hidden"}});
        assert_eq!(assistant_text(&event), None);
        assert_eq!(reasoning_text(&event), None);
        event["item"] = json!({"type":"agent_message","text":"answer"});
        assert_eq!(assistant_text(&event), Some("answer"));
    }

    #[test]
    fn reads_reasoning_summaries() {
        let event = json!({"type":"item.completed","item":{"type":"reasoning","summary":[{"type":"summary_text","text":"plan first"},{"text":"then build"}]}});
        assert_eq!(reasoning_text(&event).as_deref(), Some("plan first\nthen build"));
    }

    #[test]
    fn full_access_removes_read_only_sandbox() {
        assert_eq!(sandbox_arg(false), "read-only");
        assert_eq!(sandbox_arg(true), "danger-full-access");
    }

    #[test]
    fn classifies_usage_limit_errors() {
        let limit = anyhow::anyhow!("You have hit your usage limit. Try again later.");
        assert!(is_limit_error(&limit));
        let other = anyhow::anyhow!("connection reset by peer");
        assert!(!is_limit_error(&other));
    }

    #[test]
    fn recognizes_auth_records_from_file_and_keyring() {
        assert!(has_token_record(
            r#"{"auth_mode":"chatgpt","tokens":{"access_token":"a","refresh_token":"r"}}"#
        ));
        assert!(has_token_record(r#"{"OPENAI_API_KEY":"sk-test"}"#));
        assert!(!has_token_record(r#"{"tokens":{"access_token":"  "}}"#));
        assert!(!has_token_record("not json"));
    }

    #[test]
    fn keyring_key_matches_codex_home_hash() {
        assert_eq!(
            keyring_key(Path::new("/home/verz/.codex")),
            "cli|bbba6471e5ffed94"
        );
    }

    #[test]
    fn registry_manages_multiple_accounts() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let registry = ensure_registry(dir.path())?;
        assert_eq!(registry.accounts.len(), 1);
        assert_eq!(registry.active.as_deref(), Some("default"));
        let account = create_account(dir.path(), "Work")?;
        assert!(account.home.is_some());
        let mut saved = registry;
        saved.accounts.push(account.clone());
        saved.active = Some(account.id.clone());
        save_registry(dir.path(), &saved)?;
        let views = account_views(dir.path())?;
        assert_eq!(views.len(), 2);
        assert!(views[1].active);
        assert!(!views[1].connected);
        assert!(views[0].legacy);
        assert_eq!(active_account(dir.path())?.unwrap().label, "Work");
        fs::write(
            Path::new(account.home.as_deref().unwrap()).join("auth.json"),
            r#"{"tokens":{"access_token":"token","refresh_token":"refresh"}}"#,
        )?;
        assert!(account_views(dir.path())?[1].connected);
        saved.accounts = vec![account.clone()];
        save_registry(dir.path(), &saved)?;
        let next = next_connected_account(dir.path(), &[account.id.clone()])?;
        assert!(next.is_none());
        let next = next_connected_account(dir.path(), &[])?;
        assert_eq!(next.unwrap().id, account.id);
        remove_account_dir(&account)?;
        Ok(())
    }
}
