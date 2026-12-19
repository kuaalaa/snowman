use crate::{blocking, Reply};
use anyhow::{ensure, Context, Result};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    fs::{self, File},
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
};

fn home() -> Result<PathBuf> {
    Ok(std::env::var_os("CODEX_HOME").map(PathBuf::from).unwrap_or(
        PathBuf::from(std::env::var_os("HOME").context("Missing home folder")?).join(".codex"),
    ))
}
fn index(root: &Path) -> Result<HashMap<String, Value>> {
    let mut rows = HashMap::new();
    let file = File::open(root.join("session_index.jsonl"))
        .context("Could not open the local Codex chat index")?;
    for line in BufReader::new(file).lines() {
        let Ok(row) = serde_json::from_str::<Value>(&line?) else {
            continue;
        };
        let Some(id) = row["id"].as_str() else {
            continue;
        };
        if id.len() != 36 || !id.bytes().all(|c| c.is_ascii_hexdigit() || c == b'-') {
            continue;
        }
        rows.insert(id.to_owned(),json!({"id":id,"title":row["thread_name"].as_str().unwrap_or("Codex chat"),"updated":row["updated_at"]}));
    }
    Ok(rows)
}
fn locate(dir: &Path, suffix: &str, depth: u8) -> Result<Option<PathBuf>> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_dir() && depth > 0 {
            if let Some(path) = locate(&entry.path(), suffix, depth - 1)? {
                return Ok(Some(path));
            }
        } else if kind.is_file() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.starts_with("rollout-") && name.ends_with(suffix) {
                return Ok(Some(entry.path()));
            }
        }
    }
    Ok(None)
}
fn visible(row: &Value) -> Option<Value> {
    let payload = &row["payload"];
    if row["type"] != "event_msg" || payload["type"] != "item_completed" {
        return None;
    }
    let item = &payload["item"];
    let role = match item["type"].as_str()? {
        "UserMessage" => "user",
        "AgentMessage" if item["phase"].is_null() || item["phase"] == "final_answer" => "assistant",
        _ => return None,
    };
    let content = item["content"]
        .as_array()?
        .iter()
        .filter_map(|part| part["text"].as_str())
        .collect::<Vec<_>>()
        .join("\n");
    if content.trim().is_empty() {
        return None;
    }
    Some(json!({"role":role,"content":content}))
}
fn read(root: &Path, id: &str) -> Result<Vec<Value>> {
    ensure!(index(root)?.contains_key(id), "Unknown Codex chat");
    let path = locate(&root.join("sessions"), &format!("-{id}.jsonl"), 3)?
        .context("Codex chat is no longer available locally")?;
    let mut messages = Vec::new();
    for line in BufReader::new(File::open(path)?).lines() {
        let Ok(row) = serde_json::from_str::<Value>(&line?) else {
            continue;
        };
        if let Some(m) = visible(&row) {
            messages.push(m)
        }
    }
    ensure!(!messages.is_empty(), "No readable messages in this chat");
    Ok(messages)
}
#[tauri::command]
pub async fn codex_chats() -> Reply<Vec<Value>> {
    blocking(|| {
        let mut rows: Vec<_> = index(&home()?)?.into_values().collect();
        rows.sort_by(|a, b| b["updated"].as_str().cmp(&a["updated"].as_str()));
        Ok(rows)
    })
    .await
}
#[tauri::command]
pub async fn codex_messages(id: String) -> Reply<Vec<Value>> {
    blocking(move || read(&home()?, &id)).await
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn filters_events() {
        for (kind, phase, expected) in [
            ("AgentMessage", "final_answer", true),
            ("AgentMessage", "commentary", false),
            ("Reasoning", "", false),
            ("CommandExecution", "", false),
            ("UserMessage", "", true),
        ] {
            let row = json!({"type":"event_msg","payload":{"type":"item_completed","item":{"type":kind,"phase":phase,"content":[{"text":"sample"}]}}});
            assert_eq!(visible(&row).is_some(), expected)
        }
    }
    #[test]
    #[ignore = "requires local Codex sessions"]
    fn local_chats() {
        let root = home().unwrap();
        let rows = index(&root).unwrap();
        assert!(!rows.is_empty());
        let mut count = 0;
        for key in rows.keys() {
            let messages = read(&root, key).unwrap();
            count += messages.len();
        }
        println!("{} chats, {count} visible messages", rows.len());
        assert!(read(&root, "../other").is_err());
    }
}
