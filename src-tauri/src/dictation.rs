use crate::{message, Reply};
use serde_json::{json, Value};
use std::{
    path::{Path, PathBuf},
    process::Stdio,
    sync::Mutex,
    time::Duration,
};
use tauri::{ipc::Channel, State, WebviewWindow};
use tokio::{io::AsyncReadExt, process::Command, sync::mpsc, time::timeout};
use tokio_util::sync::CancellationToken;

#[derive(Default)]
pub struct Recorder(Mutex<Option<Session>>);
#[derive(Clone)]
struct Session {
    owner: String,
    id: String,
    stop: CancellationToken,
    cancel: CancellationToken,
}
impl Recorder {
    pub fn cancel(&self, owner: &str) {
        if let Ok(active) = self.0.lock() {
            if let Some(s) = active.as_ref().filter(|s| s.owner == owner) {
                s.cancel.cancel();
            }
        }
    }
}

#[tauri::command]
pub fn finish_dictation(
    window: WebviewWindow,
    state: State<'_, Recorder>,
    id: String,
    discard: bool,
) -> Reply<()> {
    let active = state.0.lock().map_err(message)?;
    if let Some(s) = active
        .as_ref()
        .filter(|s| s.owner == window.label() && s.id == id)
    {
        if discard {
            s.cancel.cancel()
        } else {
            s.stop.cancel()
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn live_dictation(
    window: WebviewWindow,
    state: State<'_, Recorder>,
    id: String,
    channel: Channel<Value>,
) -> Reply<()> {
    let session = Session {
        owner: window.label().into(),
        id,
        stop: CancellationToken::new(),
        cancel: CancellationToken::new(),
    };
    {
        let mut active = state.0.lock().map_err(message)?;
        if active.is_some() {
            return Err("Finish the current dictation first.".into());
        }
        *active = Some(session.clone());
    }
    let (tx, rx) = mpsc::channel(12);
    let result = tokio::select! {
        _ = session.cancel.cancelled() => Ok(()),
        result = async { tokio::try_join!(capture(&channel, session.stop, tx), transcribe(rx, |event|channel.send(event).map_err(message))) } => result.map(|_|()),
    };
    *state.0.lock().map_err(message)? = None;
    result
}

// 50 ms frames of mono signed PCM. Keep a short lead-in and split at pauses.
#[derive(Default)]
struct Phrase {
    audio: Vec<u8>,
    voiced: usize,
    quiet: usize,
}
impl Phrase {
    fn push(&mut self, frame: &[u8], rms: f32) -> Option<Vec<u8>> {
        self.audio.extend_from_slice(frame);
        if rms >= 0.008 {
            self.voiced += 1;
            self.quiet = 0;
        } else {
            self.quiet += 1;
        }
        if self.voiced == 0 && self.audio.len() > 6400 {
            self.audio.drain(..1600);
        }
        if self.quiet >= 11 && self.voiced > 0 || self.audio.len() >= 32000 * 9 {
            self.take()
        } else {
            None
        }
    }
    fn take(&mut self) -> Option<Vec<u8>> {
        let phrase = std::mem::take(self);
        (phrase.voiced >= 3).then_some(phrase.audio)
    }
}
async fn capture(
    channel: &Channel<Value>,
    stop: CancellationToken,
    tx: mpsc::Sender<Vec<u8>>,
) -> Reply<()> {
    let mut child = Command::new("parec")
        .args([
            "--raw",
            "--rate=16000",
            "--channels=1",
            "--format=s16le",
            "--latency-msec=60",
            "--client-name=Snowman Dictation",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|_| "Install parec (libpulse) to use the system microphone.".to_string())?;
    let mut input = child.stdout.take().unwrap();
    let mut phrase = Phrase::default();
    let mut frame = [0u8; 1600];
    let limit = tokio::time::sleep(Duration::from_secs(180));
    tokio::pin!(limit);
    let queue = |audio| {
        tx.try_send(audio)
            .map_err(|_| "Whisper is falling behind. Try shorter phrases.".to_string())
    };
    loop {
        tokio::select! {
            _ = stop.cancelled()=> break,
            _ = &mut limit => break,
            read = timeout(Duration::from_secs(5),input.read_exact(&mut frame)) => {
                read.map_err(|_|"Microphone timed out.")?.map_err(|_|"Cannot open the system microphone. Check your audio input.")?;
                let rms = (frame.chunks_exact(2).map(|b| (i16::from_le_bytes([b[0],b[1]]) as f32/32768.).powi(2)).sum::<f32>()/800.).sqrt();
                channel.send(json!({"level":(rms*14.).min(1.)})).map_err(message)?;
                if let Some(audio)=phrase.push(&frame,rms){queue(audio)?;}
            }
        }
    }
    drop(child);
    channel.send(json!({"finishing":true})).map_err(message)?;
    if let Some(audio) = phrase.take() {
        queue(audio)?;
    }
    Ok(())
}

fn wav_bytes(samples: &[u8]) -> Vec<u8> {
    let pcm = &samples[..samples.len() & !1];
    let mut out = Vec::with_capacity(44 + pcm.len());
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + pcm.len() as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    out.extend_from_slice(&16000u32.to_le_bytes());
    out.extend_from_slice(&32000u32.to_le_bytes());
    out.extend_from_slice(b"\x02\0\x10\0data");
    out.extend_from_slice(&(pcm.len() as u32).to_le_bytes());
    out.extend_from_slice(pcm);
    out
}

struct Handy {
    binary: PathBuf,
    model: String,
}

fn handy_binary() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("SNOWMAN_HANDY_BIN")
        .map(PathBuf::from)
        .filter(|path| path.is_file())
    {
        return Some(path);
    }
    let mut candidates = vec![
        PathBuf::from("/usr/bin/handy"),
        PathBuf::from("/usr/local/bin/handy"),
    ];
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        candidates.insert(0, home.join(".local/bin/handy"));
        candidates.insert(1, home.join(".local/opt/handy/bin/handy"));
    }
    candidates
        .into_iter()
        .find(|path| path.is_file())
        .or_else(|| {
            std::env::var_os("PATH").and_then(|path| {
                std::env::split_paths(&path)
                    .map(|dir| dir.join("handy"))
                    .find(|candidate| candidate.is_file())
            })
        })
}

fn handy_selected_model() -> Option<String> {
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share"))
        })?;
    let path = base.join("com.pais.handy/settings_store.json");
    let value: Value = serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()?;
    value["settings"]["selected_model"]
        .as_str()
        .or_else(|| value["selected_model"].as_str())
        .filter(|model| !model.is_empty())
        .map(str::to_owned)
}

fn handy_error(stderr: &[u8]) -> String {
    let text = String::from_utf8_lossy(stderr);
    text.lines()
        .rev()
        .find_map(|line| line.trim().strip_prefix("error:").map(str::trim))
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| "Handy could not transcribe this audio.".into())
}

async fn output_with_timeout(
    mut command: Command,
    limit: Duration,
    label: &str,
) -> Result<std::process::Output, String> {
    command.stdin(Stdio::null()).kill_on_drop(true);
    timeout(limit, command.output())
        .await
        .map_err(|_| format!("{label} timed out."))?
        .map_err(|error| format!("Could not start {label}: {error}"))
}

async fn handy_config() -> Result<Handy, String> {
    let binary = handy_binary().ok_or_else(|| {
        "Handy is not installed. Install Handy from https://handy.computer/download and download a model."
            .to_owned()
    })?;
    let mut command = Command::new(&binary);
    command.args(["--list-models", "--json"]);
    let output = output_with_timeout(command, Duration::from_secs(20), "Handy").await?;
    if !output.status.success() {
        return Err(format!(
            "Handy could not list models: {}",
            handy_error(&output.stderr)
        ));
    }
    let models: Vec<Value> = serde_json::from_slice(&output.stdout)
        .map_err(|_| "Handy returned an invalid model list.".to_owned())?;
    let downloaded: Vec<&Value> = models
        .iter()
        .filter(|model| {
            model["is_downloaded"].as_bool() == Some(true) && model["id"].as_str().is_some()
        })
        .collect();
    if downloaded.is_empty() {
        return Err(
            "Handy has no voice model installed. Open Handy and download a model under Models."
                .into(),
        );
    }
    let selected = handy_selected_model();
    let chosen = selected
        .as_deref()
        .and_then(|id| downloaded.iter().find(|model| model["id"].as_str() == Some(id)))
        .or_else(|| {
            downloaded
                .iter()
                .find(|model| model["is_recommended"].as_bool() == Some(true))
        })
        .unwrap_or(&downloaded[0]);
    Ok(Handy {
        binary,
        model: chosen["id"].as_str().unwrap().to_owned(),
    })
}

async fn transcribe_handy_file(config: &Handy, path: &Path) -> Result<String, String> {
    let mut command = Command::new(&config.binary);
    command
        .arg("--transcribe-file")
        .arg(path)
        .arg("--json")
        .arg("--model")
        .arg(&config.model);
    let output = output_with_timeout(command, Duration::from_secs(120), "Handy").await?;
    if !output.status.success() {
        return Err(handy_error(&output.stderr));
    }
    let value: Value = serde_json::from_slice(&output.stdout)
        .map_err(|_| "Handy returned an invalid transcription.".to_owned())?;
    Ok(value["text"].as_str().unwrap_or_default().trim().to_owned())
}

#[tauri::command]
pub async fn transcribe_handy(audio: Vec<u8>, mime: String) -> Reply<String> {
    if audio.is_empty() {
        return Err("No audio was recorded.".into());
    }
    let directory = tempfile::tempdir().map_err(message)?;
    let extension = match mime.split(';').next().unwrap_or("").trim() {
        "audio/wav" | "audio/x-wav" | "audio/wave" => "wav",
        "audio/ogg" => "ogg",
        "audio/mp4" | "audio/m4a" | "audio/x-m4a" => "m4a",
        "audio/mpeg" => "mp3",
        _ => "webm",
    };
    let input = directory.path().join(format!("recording.{extension}"));
    let wav = directory.path().join("recording.wav");
    std::fs::write(&input, &audio).map_err(message)?;
    let mut command = Command::new("ffmpeg");
    command
        .args(["-hide_banner", "-loglevel", "error", "-y", "-i"])
        .arg(&input)
        .args(["-ar", "16000", "-ac", "1", "-c:a", "pcm_s16le"])
        .arg(&wav);
    let converted = output_with_timeout(command, Duration::from_secs(90), "ffmpeg")
        .await
        .map_err(|error| {
            if error.starts_with("Could not start") {
                "Install ffmpeg to transcribe recorded audio with Handy.".to_owned()
            } else {
                error
            }
        })?;
    if !converted.status.success() {
        return Err(format!(
            "Could not prepare the recording: {}",
            String::from_utf8_lossy(&converted.stderr).trim()
        ));
    }
    let config = handy_config().await?;
    transcribe_handy_file(&config, &wav).await
}

#[cfg(unix)]
async fn transcribe(
    mut rx: mpsc::Receiver<Vec<u8>>,
    mut emit: impl FnMut(Value) -> Reply<()>,
) -> Reply<()> {
    let config = handy_config().await?;
    while let Some(audio) = rx.recv().await {
        let file = tempfile::Builder::new()
            .prefix("snowman-dictation-")
            .suffix(".wav")
            .tempfile()
            .map_err(message)?;
        std::fs::write(file.path(), wav_bytes(&audio)).map_err(message)?;
        let text = transcribe_handy_file(&config, file.path()).await?;
        if !text.is_empty() {
            emit(json!({"text": text}))?;
        }
    }
    Ok(())
}
#[cfg(not(unix))]
async fn transcribe(_: mpsc::Receiver<Vec<u8>>, _: impl FnMut(Value) -> Reply<()>) -> Reply<()> {
    Err("Local dictation requires Linux.".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn phrase_boundaries() {
        let mut phrase = Phrase::default();
        let frame = [0; 1600];
        for _ in 0..200 {
            assert!(phrase.push(&frame, 0.).is_none());
        }
        assert_eq!(phrase.audio.len(), 6400);
        for _ in 0..4 {
            assert!(phrase.push(&frame, 0.05).is_none());
        }
        for _ in 0..10 {
            assert!(phrase.push(&frame, 0.).is_none());
        }
        let pcm = phrase.push(&frame, 0.).unwrap();
        assert_eq!(pcm.len(), 19 * 1600);
        assert!(phrase.take().is_none());
        let wav = wav_bytes(&pcm);
        assert_eq!(wav.len(), 44 + pcm.len());
        assert_eq!(&wav[..4], b"RIFF");
        assert_eq!(u32::from_le_bytes(wav[24..28].try_into().unwrap()), 16000);
        assert_eq!(u32::from_le_bytes(wav[40..44].try_into().unwrap()), pcm.len() as u32);
    }
    #[tokio::test]
    #[ignore = "requires installed Handy with a downloaded model and a 16k mono signed PCM fixture"]
    async fn local_speech() {
        let config = handy_config().await.unwrap();
        let pcm = std::fs::read(std::env::var("SNOWMAN_PCM").unwrap()).unwrap();
        let file = tempfile::Builder::new().suffix(".wav").tempfile().unwrap();
        std::fs::write(file.path(), wav_bytes(&pcm)).unwrap();
        let text = transcribe_handy_file(&config, file.path()).await.unwrap();
        println!("Transcript: {text}");
        assert!(text.to_lowercase().contains("front"));
    }
}
