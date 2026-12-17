use anyhow::{bail, ensure, Result};
use reqwest::{Client, Response};
use std::time::Duration;

pub const CONSOLE_MODELS: &str = "https://opencode.ai/inference/v1/models";
pub const CONSOLE_CHAT: &str = "https://opencode.ai/inference/openai/v1/chat/completions";

fn entry(provider: &str) -> Result<keyring::Entry> {
    ensure!(
        ["opencode", "anthropic", "openai"].contains(&provider),
        "Unknown account"
    );
    Ok(keyring::Entry::new("snowman.desktop", provider)?)
}

pub fn client() -> Result<Client> {
    Ok(Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(300))
        .redirect(reqwest::redirect::Policy::none())
        .build()?)
}

pub fn key(provider: &str) -> Result<Option<String>> {
    match entry(provider)?.get_password() {
        Ok(value) => Ok(Some(value)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(_) => bail!("The operating system credential store is unavailable"),
    }
}

pub fn disconnect(provider: &str) -> Result<()> {
    match entry(provider)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(_) => bail!("Could not remove the credential from the operating system store"),
    }
}

pub async fn connect(provider: &str, secret: String) -> Result<()> {
    let secret = secret.trim().to_owned();
    ensure!(
        !secret.is_empty() && secret.len() <= 512 && secret.bytes().all(|b| b.is_ascii_graphic()),
        "Enter a valid API key"
    );
    validate(provider, &secret).await?;
    let provider = provider.to_owned();
    tokio::task::spawn_blocking(move || {
        entry(&provider)?.set_password(&secret).map_err(|_| {
            anyhow::anyhow!("Could not save the credential to the operating system store")
        })
    })
    .await?
}

pub async fn check(provider: &str) -> Result<bool> {
    let provider_for_store = provider.to_owned();
    let Some(secret) = tokio::task::spawn_blocking(move || key(&provider_for_store)).await?? else {
        return Ok(false);
    };
    validate(provider, &secret).await?;
    Ok(true)
}

async fn validate(provider: &str, secret: &str) -> Result<()> {
    let client = client()?;
    let request = match provider {
        "opencode" => client.get(CONSOLE_MODELS).bearer_auth(secret),
        "openai" => client
            .get("https://api.openai.com/v1/models")
            .bearer_auth(secret),
        "anthropic" => client
            .get("https://api.anthropic.com/v1/models")
            .header("x-api-key", secret)
            .header("anthropic-version", "2023-06-01"),
        _ => bail!("Unknown account"),
    };
    checked(request.send().await).map(|_| ())
}

pub fn checked(response: reqwest::Result<Response>) -> Result<Response> {
    let response = response.map_err(|_| {
        anyhow::anyhow!("Could not reach the provider. Check your connection and try again.")
    })?;
    match response.status().as_u16() {
        200..=299 => Ok(response),
        401 | 403 => bail!("Provider rejected access. Check the API key and model permissions."),
        404 => bail!("The configured provider route or model is unavailable."),
        429 => bail!("Provider limit reached. Check your quota or try again shortly."),
        status => bail!("Provider request failed (HTTP {status})."),
    }
}
