use crate::accounts::{checked, client, key, CONSOLE_CHAT};
use anyhow::{bail, ensure, Context, Result};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

pub const DEFAULT_MODEL: &str = "deepseek-v4.1-flash";

#[derive(Deserialize, Serialize)]
pub struct Turn {
    role: String,
    content: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Request {
    model: String,
    instructions: String,
    turns: Vec<Turn>,
}

pub async fn stream(
    request: Request,
    cancel: CancellationToken,
    mut emit: impl FnMut(&str) -> Result<()>,
) -> Result<()> {
    ensure!(
        request.model.len() <= 128
            && !request.model.is_empty()
            && request
                .model
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"-._:".contains(&c)),
        "Enter an OpenCode Console model ID"
    );
    ensure!(
        request
            .turns
            .iter()
            .all(|t| ["user", "assistant"].contains(&t.role.as_str())),
        "Invalid chat message role"
    );
    ensure!(
        request.instructions.len() + request.turns.iter().map(|t| t.content.len()).sum::<usize>()
            <= 2 * 1024 * 1024,
        "Request exceeds the context limit"
    );
    let secret = tokio::task::spawn_blocking(|| key("opencode"))
        .await??
        .context("Connect your OpenCode Console API key in Settings → Accounts")?;
    let mut messages = vec![json!({"role": "system", "content": request.instructions})];
    messages.extend(request.turns.into_iter().map(|turn| json!(turn)));
    let request = client()?
        .post(CONSOLE_CHAT)
        .bearer_auth(secret)
        .json(&json!({"model": request.model, "messages": messages, "stream": true}));
    let response = tokio::select! {
        _ = cancel.cancelled() => return Ok(()),
        response = request.send() => checked(response)?,
    };
    let mut source = response.bytes_stream();
    let mut buffer = Vec::new();
    let mut finished = false;
    loop {
        let next = tokio::select! {
            _ = cancel.cancelled() => return Ok(()),
            chunk = source.next() => chunk,
        };
        let Some(chunk) = next else { break };
        buffer.extend_from_slice(&chunk.context("Response stream was interrupted")?);
        ensure!(
            buffer.len() <= 2 * 1024 * 1024,
            "Provider stream event exceeds the size limit"
        );
        let mut consumed = 0;
        while let Some(end) = buffer[consumed..].iter().position(|byte| *byte == b'\n') {
            let line_end = consumed + end;
            let line = std::str::from_utf8(&buffer[consumed..line_end])?.trim_end_matches('\r');
            consumed = line_end + 1;
            let Some(data) = line.strip_prefix("data:").map(str::trim) else {
                continue;
            };
            if data == "[DONE]" {
                ensure!(
                    finished,
                    "Provider ended the stream before returning a completion"
                );
                return Ok(());
            }
            let event: Value = serde_json::from_str(data).context("Invalid response event")?;
            ensure!(
                event.get("error").is_none(),
                "Provider returned a stream error"
            );
            if let Some(text) = event
                .pointer("/choices/0/delta/content")
                .and_then(Value::as_str)
            {
                emit(text)?;
            }
            if let Some(reason) = event
                .pointer("/choices/0/finish_reason")
                .and_then(Value::as_str)
            {
                if reason == "length" {
                    bail!("The model reached its output limit. Partial output was saved.");
                }
                ensure!(
                    reason == "stop",
                    "The provider stopped generation ({reason})"
                );
                finished = true;
            }
        }
        buffer.drain(..consumed);
    }
    ensure!(finished, "Provider closed the stream early");
    Ok(())
}

pub async fn transcribe(audio: Vec<u8>, mime: &str) -> Result<String> {
    ensure!(
        !audio.is_empty() && audio.len() <= 12 * 1024 * 1024,
        "Recording is empty or too large"
    );
    let extension = match mime.split(';').next().unwrap_or_default() {
        "audio/webm" => "webm",
        "audio/ogg" => "ogg",
        "audio/mp4" => "mp4",
        "audio/wav" => "wav",
        _ => bail!("Microphone recording format is unsupported"),
    };
    let secret = tokio::task::spawn_blocking(|| key("openai"))
        .await??
        .context("Connect an OpenAI API key in Settings → Accounts")?;
    let file = reqwest::multipart::Part::bytes(audio).file_name(format!("dictation.{extension}"));
    let form = reqwest::multipart::Form::new()
        .text("model", "gpt-transcribe")
        .part("file", file);
    let response: Value = checked(
        client()?
            .post("https://api.openai.com/v1/audio/transcriptions")
            .bearer_auth(secret)
            .multipart(form)
            .send()
            .await,
    )?
    .json()
    .await?;
    Ok(response
        .get("text")
        .and_then(Value::as_str)
        .context("No transcript returned")?
        .to_owned())
}
