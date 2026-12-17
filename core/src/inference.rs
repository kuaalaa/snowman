use crate::accounts::{checked, client, key, CONSOLE_CHAT};
use crate::catalog::{valid_id, Protocol};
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
    #[serde(default)]
    protocol: Protocol,
    instructions: String,
    turns: Vec<Turn>,
}

pub async fn stream(
    request: Request,
    cancel: CancellationToken,
    mut emit: impl FnMut(&str) -> Result<()>,
) -> Result<()> {
    ensure!(
        valid_id(&request.model),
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
    let (url, payload) = request.payload();
    let request = client()?.post(url).bearer_auth(secret).json(&payload);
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
            finished |= process_event(&event, &mut emit)?;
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

impl Request {
    fn payload(&self) -> (String, Value) {
        let model = &self.model;
        let system = &self.instructions;
        let turns = &self.turns;
        match self.protocol {
            Protocol::ChatCompletions => {
                let mut messages = vec![json!({"role":"system","content":system})];
                messages.extend(turns.iter().map(|turn| json!(turn)));
                (
                    CONSOLE_CHAT.into(),
                    json!({"model":model, "messages":messages, "stream":true}),
                )
            }
            Protocol::Responses => (
                "https://opencode.ai/inference/openai/v1/responses".into(),
                json!({"model":model,"instructions":system,"input":turns,"stream":true,"store":false}),
            ),
            Protocol::Messages => (
                "https://opencode.ai/inference/anthropic/v1/messages".into(),
                json!({"model":model,"system":system,"messages":turns,"max_tokens":8192,"stream":true}),
            ),
            Protocol::GenerateContent => {
                let contents: Vec<_> = turns
                    .iter()
                    .map(|turn| {
                        json!({
                            "role": if turn.role == "assistant" { "model" } else { "user" },
                            "parts":[{"text":turn.content}]
                        })
                    })
                    .collect();
                (format!("https://opencode.ai/inference/google/v1beta/models/{model}:streamGenerateContent?alt=sse"),
                    json!({"systemInstruction":{"parts":[{"text":system}]},"contents":contents}))
            }
        }
    }
}

fn process_event(event: &Value, emit: &mut impl FnMut(&str) -> Result<()>) -> Result<bool> {
    let kind = event["type"].as_str().unwrap_or("");
    ensure!(
        event["error"].is_null()
            && !matches!(kind, "error" | "response.failed" | "response.incomplete"),
        "The provider could not complete this response"
    );
    if matches!(kind, "response.completed" | "message_stop") {
        return Ok(true);
    }
    let delta = match kind {
        "response.output_text.delta" => event["delta"].as_str(),
        "content_block_delta" if event["delta"]["type"] == "text_delta" => {
            event["delta"]["text"].as_str()
        }
        _ => event
            .pointer("/choices/0/delta/content")
            .and_then(Value::as_str),
    };
    if let Some(text) = delta {
        emit(text)?
    }
    if let Some(parts) = event
        .pointer("/candidates/0/content/parts")
        .and_then(Value::as_array)
    {
        for part in parts {
            if part["thought"] != true {
                if let Some(text) = part["text"].as_str() {
                    emit(text)?
                }
            }
        }
    }
    for path in [
        "/choices/0/finish_reason",
        "/candidates/0/finishReason",
        "/delta/stop_reason",
    ] {
        if let Some(reason) = event.pointer(path).and_then(Value::as_str) {
            match reason {
                "stop" | "STOP" | "end_turn" | "stop_sequence" => return Ok(true),
                "length" | "MAX_TOKENS" | "max_tokens" => {
                    bail!("The model reached its output limit. Partial output was saved.")
                }
                _ => bail!("The provider stopped generation ({reason})"),
            }
        }
    }
    Ok(false)
}

#[cfg(test)]
mod protocol_tests {
    use super::*;
    #[test]
    fn text_only_streams() {
        let mut output = String::new();
        let mut emit = |text: &str| {
            output.push_str(text);
            Ok(())
        };
        for event in [
            json!({"choices":[{"delta":{"content":"a"}}]}),
            json!({"type":"response.output_text.delta","delta":"b"}),
            json!({"type":"content_block_delta","delta":{"type":"text_delta","text":"c"}}),
            json!({"candidates":[{"content":{"parts":[{"thought":true,"text":"private"},{"text":"d"}]}}]}),
        ] {
            assert!(!process_event(&event, &mut emit).unwrap());
        }
        for event in [
            json!({"type":"response.completed"}),
            json!({"type":"message_stop"}),
            json!({"choices":[{"finish_reason":"stop"}]}),
            json!({"candidates":[{"finishReason":"STOP"}]}),
        ] {
            assert!(process_event(&event, &mut emit).unwrap());
        }
        assert!(process_event(&json!({"type":"response.failed"}), &mut emit).is_err());
        assert_eq!(output, "abcd");
    }
}
