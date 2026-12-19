use crate::{codex_account_by_id, message, AppState, Reply};
use anyhow::{ensure, Context, Result};
use serde_json::{json, Value};
use snowman_core::codex::Account;
use std::{process::Stdio, time::Duration};
use tauri::State;
use tokio::{io::{AsyncBufReadExt, AsyncWriteExt, BufReader}, process::Command};

async fn rpc(account: &Account, method: &str, params: Value) -> Result<Value> {
    let directory = tempfile::tempdir()?;
    let mut command = Command::new("codex");
    command.current_dir(directory.path())
        .env_remove("OPENAI_API_KEY")
        .env_remove("CODEX_API_KEY")
        .env_remove("OPENAI_BASE_URL");
    if let Some(home) = &account.home {
        command.env("CODEX_HOME", home);
    }
    let store = if account.home.is_some() { "cli_auth_credentials_store=\"file\"" } else { "cli_auth_credentials_store=\"keyring\"" };
    let mut child = command.args(["app-server", "-c", store])
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null())
        .kill_on_drop(true).spawn().context("Install or update the official Codex CLI to manage plugins.")?;
    let mut input = child.stdin.take().context("Codex input unavailable")?;
    let mut lines = BufReader::new(child.stdout.take().context("Codex output unavailable")?).lines();
    let exchange = async {
        let init = json!({"id":1,"method":"initialize","params":{"clientInfo":{"name":"snowman","version":env!("CARGO_PKG_VERSION")},"capabilities":{"experimentalApi":true}}});
        input.write_all(format!("{init}\n").as_bytes()).await?;
        let mut initialized = false;
        while let Some(line) = lines.next_line().await? {
            let event: Value = serde_json::from_str(&line)?;
            if event.get("method").is_some() { continue; }
            if event["id"] != 1 && event["id"] != 2 { continue; }
            if let Some(error) = event.get("error") {
                let detail = error["message"].as_str().unwrap_or("Plugin request failed");
                anyhow::bail!("Codex {method} failed. {detail}");
            }
            if event["id"] == 1 && !initialized {
                initialized = true;
                let request = json!({"id":2,"method":method,"params":params});
                input.write_all(format!("{{\"method\":\"initialized\"}}\n{request}\n").as_bytes()).await?;
            } else if event["id"] == 2 && initialized {
                return event.get("result").cloned().context("Missing Codex plugin response");
            }
        }
        anyhow::bail!("Codex closed the plugin service unexpectedly.")
    };
    let result = tokio::time::timeout(Duration::from_secs(90), exchange).await;
    let _ = child.kill().await;
    result.context("Codex plugin request timed out.")?
}

fn entries(data: &Value) -> Result<Vec<Value>> {
    let markets = data["marketplaces"].as_array().context("This Codex CLI returned an unsupported plugin catalog. Update Codex and try again.")?;
    let mut plugins = Vec::new();
    for market in markets {
        let Some(source) = market["name"].as_str() else { continue };
        for plugin in market["plugins"].as_array().into_iter().flatten() {
            let Some(name) = plugin["name"].as_str() else { continue };
            let interface = &plugin["interface"];
            let id = plugin["id"].as_str().map(str::to_owned).unwrap_or_else(|| format!("{name}@{source}"));
            plugins.push(json!({
                "id":id,
                "name":interface["displayName"].as_str().unwrap_or(name),
                "description":interface["shortDescription"].as_str().or_else(|| plugin["description"].as_str()).unwrap_or(""),
                "marketplace":source,
                "installed":plugin["installed"].as_bool().unwrap_or(false),
                "enabled":plugin["enabled"].as_bool().unwrap_or(false),
                "category":interface["category"].as_str().unwrap_or("Other"),
                "pluginName":name,
                "marketplacePath":market["path"]
            }));
        }
    }
    plugins.sort_by_key(|p| p["name"].as_str().unwrap_or_default().to_lowercase());
    Ok(plugins)
}

async fn catalog(account: &Account) -> Result<Value> {
    let data = rpc(account, "plugin/list", json!({})).await?;
    let plugins = entries(&data)?;
    Ok(json!({"account":account.label,"accountId":account.id,"plugins":plugins}))
}

#[tauri::command]
pub async fn codex_plugins(state: State<'_, AppState>) -> Reply<Value> {
    let account = codex_account_by_id(&state, None).map_err(message)?;
    catalog(&account).await.map_err(message)
}

#[tauri::command]
pub async fn codex_plugin_change(state: State<'_, AppState>, account_id: String, plugin_id: String, marketplace: String, action: String) -> Reply<Value> {
    let account = codex_account_by_id(&state, None).map_err(message)?;
    if account.id != account_id { return Err("The active account changed. Refresh your plugins.".into()); }
    let result: Result<Value> = async {
        let data = rpc(&account, "plugin/list", json!({})).await?;
        let plugins = entries(&data)?;
        let plugin = plugins.iter().find(|p| p["id"] == plugin_id && p["marketplace"] == marketplace).context("Plugin is no longer available. Refresh the catalog.")?;
        let installed = plugin["installed"] == true;
        match action.as_str() {
            "install" => {
                ensure!(!installed, "Plugin is already installed.");
                let mut params = json!({"pluginName":plugin["pluginName"]});
                if let Some(path) = plugin["marketplacePath"].as_str() {
                    params["marketplacePath"] = json!(path);
                } else {
                    params["marketplaceName"] = json!(marketplace);
                }
                rpc(&account, "plugin/install", params).await?;
            }
            "uninstall" => {
                ensure!(installed, "Plugin is not installed.");
                rpc(&account, "plugin/uninstall", json!({"pluginId":plugin_id})).await?;
            }
            "enable" | "disable" => {
                ensure!(installed, "Install this plugin first.");
                ensure!(plugin_id.chars().all(|c| c.is_ascii_alphanumeric() || "-_.@".contains(c)), "Unsupported plugin identifier.");
                let key = format!("plugins.\"{}\".enabled", plugin_id);
                rpc(&account, "config/value/write", json!({"keyPath":key,"value":action == "enable","mergeStrategy":"replace"})).await?;
            }
            _ => anyhow::bail!("Unknown plugin action."),
        }
        let updated = catalog(&account).await?;
        let item = updated["plugins"].as_array().and_then(|items| items.iter().find(|p| p["id"] == plugin_id && p["marketplace"] == marketplace));
        let confirmed = match action.as_str() {
            "install" => item.is_some_and(|p| p["installed"] == true),
            "uninstall" => !item.is_some_and(|p| p["installed"] == true),
            "enable" => item.is_some_and(|p| p["enabled"] == true),
            "disable" => item.is_some_and(|p| p["enabled"] == false),
            _ => false,
        };
        ensure!(confirmed, "Codex did not confirm the plugin change. Refresh and try again.");
        Ok(updated)
    }.await;
    result.map_err(message)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_marketplace_entries() {
        let data = json!({"marketplaces":[{"name":"example","path":"/example","plugins":[{"id":"demo@example","name":"demo","installed":true,"enabled":false,"interface":{"displayName":"Demo","category":"Development"}}]}]});
        let items = entries(&data).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0]["name"], "Demo");
        assert_eq!(items[0]["installed"], true);
        assert_eq!(items[0]["enabled"], false);
        assert!(entries(&json!({})).is_err());
    }
}
