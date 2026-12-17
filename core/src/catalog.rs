use crate::accounts::{checked, client, CONSOLE_MODELS};
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::HashSet, time::Duration};

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum Protocol {
    #[default]
    ChatCompletions,
    Responses,
    Messages,
    GenerateContent,
}

#[derive(Serialize, Debug)]
pub struct Model {
    id: String,
    name: String,
    protocol: Protocol,
    context: Option<u64>,
}

pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-._:".contains(&c))
}

fn parse(value: &Value) -> Result<Vec<Model>> {
    let mut seen = HashSet::new();
    let mut models = vec![];
    for item in value["data"]
        .as_array()
        .context("Invalid OpenCode catalog")?
    {
        let Some(id) = item["id"].as_str() else {
            continue;
        };
        if item["type"] != "chat" || !valid_id(id) {
            continue;
        }
        // Only use advertised protocol names. Remote URLs never receive credentials.
        let api = &item["api"];
        let protocol = if api["chat-completions"].is_object() {
            Protocol::ChatCompletions
        } else if api["responses"].is_object() {
            Protocol::Responses
        } else if api["messages"].is_object() {
            Protocol::Messages
        } else if api["generate-content"].is_object() {
            Protocol::GenerateContent
        } else {
            continue;
        };
        if seen.insert(id) {
            models.push(Model {
                id: id.to_owned(),
                name: item["name"]
                    .as_str()
                    .filter(|s| !s.is_empty() && s.len() <= 150)
                    .unwrap_or(id)
                    .to_owned(),
                protocol,
                context: item["limit"]["context"].as_u64(),
            });
        }
    }
    ensure!(
        !models.is_empty(),
        "OpenCode returned no supported chat models"
    );
    Ok(models)
}

pub async fn list() -> Result<Vec<Model>> {
    let response = checked(
        client()?
            .get(CONSOLE_MODELS)
            .timeout(Duration::from_secs(12))
            .send()
            .await,
    )?;
    let value = response
        .json::<Value>()
        .await
        .context("Could not read the OpenCode catalog")?;
    parse(&value)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_valid_supported_chat_models() {
        let data = serde_json::json!({"data":[
            {"type":"chat","id":"a","api":{"messages":{}}},
            {"type":"chat","id":"a","api":{"responses":{}}},
            {"type":"chat","id":"../../x","api":{"responses":{}}},
            {"type":"image","id":"img","api":{"responses":{}}},
            {"type":"chat","id":"unknown","api":{"other":{}}}
        ]});
        let models = parse(&data).unwrap();
        assert_eq!(models.len(), 1);
        assert_eq!(models[0].protocol, Protocol::Messages);
    }

    #[tokio::test]
    #[ignore = "live OpenCode catalog"]
    async fn live_catalog() {
        let models = list().await.unwrap();
        println!("{} chat models", models.len());
        assert!(models
            .iter()
            .any(|m| m.id == crate::inference::DEFAULT_MODEL));
    }
}
