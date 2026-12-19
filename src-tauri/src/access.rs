use crate::{blocking, message, workspace, AppState, Reply};
use anyhow::{ensure, Context, Result};
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};
use tauri::{AppHandle, State};

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Manual,
    Ask,
    Full,
    Manage,
    Computer,
}

const POLICY: &str = "file-access.json";
const LIMIT: u64 = 512 * 1024;
const IMAGE_LIMIT: u64 = 5 * 1024 * 1024;

pub(crate) fn policy(directory: &Path) -> Result<Mode> {
    match fs::read(directory.join(POLICY)) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Mode::Ask),
        Err(e) => Err(e.into()),
    }
}

#[tauri::command]
pub fn file_access(state: State<'_, AppState>) -> Reply<Mode> {
    policy(&state.directory).map_err(message)
}

#[tauri::command]
pub fn set_file_access(state: State<'_, AppState>, mode: Mode) -> Reply<()> {
    let mut draft = tempfile::NamedTempFile::new_in(&state.directory).map_err(message)?;
    draft
        .write_all(&serde_json::to_vec(&mode).map_err(message)?)
        .map_err(message)?;
    draft
        .persist(state.directory.join(POLICY))
        .map_err(message)?;
    Ok(())
}

#[derive(Serialize)]
pub struct Attachment {
    path: String,
    text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    mime: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    data: Option<String>,
}

fn image_mime(path: &Path) -> Option<&'static str> {
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    match extension.as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "gif" => Some("image/gif"),
        "webp" => Some("image/webp"),
        _ => None,
    }
}

fn sniff_image(bytes: &[u8], mime: &str) -> bool {
    match mime {
        "image/png" => bytes.starts_with(b"\x89PNG"),
        "image/jpeg" => bytes.starts_with(&[0xFF, 0xD8, 0xFF]),
        "image/gif" => bytes.starts_with(b"GIF8"),
        "image/webp" => bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP",
        _ => false,
    }
}

pub(crate) fn expand(name: &str) -> Result<PathBuf> {
    let path = if let Some(relative) = name.strip_prefix("~/") {
        PathBuf::from(std::env::var_os("HOME").context("Home directory unavailable")?)
            .join(relative)
    } else {
        PathBuf::from(name)
    };
    ensure!(path.is_absolute(), "Use an absolute path or ~/…");
    Ok(path)
}

fn resolve(name: &str) -> Result<PathBuf> {
    let path = expand(name)?
        .canonicalize()
        .with_context(|| format!("Cannot open {name}"))?;
    #[cfg(target_os = "linux")]
    ensure!(
        !["/dev", "/sys", "/proc"]
            .iter()
            .any(|root| path.starts_with(root)),
        "Select a regular file or folder"
    );
    Ok(path)
}

fn sensitive(path: &Path) -> bool {
    path.iter().any(|part| {
        let name = part.to_string_lossy().to_ascii_lowercase();
        matches!(
            name.as_str(),
            ".ssh"
                | ".aws"
                | ".gnupg"
                | ".netrc"
                | ".npmrc"
                | "credentials"
                | "credentials.json"
                | "auth.json"
                | "secrets"
                | "shadow"
                | "keyrings"
                | "cookies"
                | ".env"
        ) || name.starts_with(".env.")
            || name.ends_with(".pem")
            || name.ends_with(".key")
    })
}

pub(crate) fn attachment(path: &Path) -> Result<Attachment> {
    let meta = path.metadata()?;
    if meta.is_file() {
        if let Some(mime) = image_mime(path) {
            ensure!(
                meta.len() <= IMAGE_LIMIT,
                "Image exceeds 5 MiB. Resize or crop it first."
            );
            let bytes = fs::read(path)?;
            ensure!(!bytes.is_empty(), "Image is empty");
            ensure!(
                sniff_image(&bytes, mime),
                "File content is not a valid {mime} image"
            );
            return Ok(Attachment {
                path: path.display().to_string(),
                text: String::new(),
                mime: Some(mime.to_owned()),
                data: Some(base64::engine::general_purpose::STANDARD.encode(bytes)),
            });
        }
    }
    let text = if meta.is_dir() {
        let mut names = Vec::new();
        for entry in fs::read_dir(path)?.take(501) {
            let entry = entry?;
            let mut label = entry.file_name().to_string_lossy().into_owned();
            if entry.file_type()?.is_dir() {
                label.push('/');
            }
            names.push(label);
        }
        let truncated = names.len() > 500;
        names.truncate(500);
        names.sort();
        if truncated {
            names.push("[Listing truncated at 500 entries]".into());
        }
        format!("Directory listing (names only)\n{}", names.join("\n"))
    } else {
        ensure!(meta.is_file(), "Select a regular file");
        let mut file = File::open(path)?;
        let length = file.metadata()?.len();
        let mut bytes = Vec::new();
        if length > LIMIT {
            (&mut file).take(64 * 1024).read_to_end(&mut bytes)?;
            bytes.extend_from_slice(b"\n[Large file: middle omitted, showing start and end]\n");
            file.seek(SeekFrom::End(-((LIMIT - 64 * 1024) as i64)))?;
        }
        file.take(if length > LIMIT {
            LIMIT - 64 * 1024
        } else {
            LIMIT
        })
        .read_to_end(&mut bytes)?;
        ensure!(
            !bytes.contains(&0),
            "This file looks binary. Select a text file."
        );
        String::from_utf8_lossy(&bytes).into_owned()
    };
    Ok(Attachment {
        path: path.display().to_string(),
        text,
        mime: None,
        data: None,
    })
}

#[tauri::command]
pub async fn read_named_paths(
    app: AppHandle,
    state: State<'_, AppState>,
    paths: Vec<String>,
    provider: String,
    confirm: bool,
    writing: bool,
) -> Reply<Vec<Attachment>> {
    let directory = state.directory.clone();
    blocking(move || read_paths(&app, &directory, paths, &provider, confirm, writing)).await
}

fn read_paths(
    app: &AppHandle,
    directory: &Path,
    paths: Vec<String>,
    provider: &str,
    confirm: bool,
    writing: bool,
) -> Result<Vec<Attachment>> {
    let mode = policy(directory)?;
    if mode == Mode::Manual {
        return Ok(Vec::new());
    }
    ensure!(
        paths.len() <= 8,
        "Name at most eight files or folders per message."
    );
    let mut targets = Vec::new();
    for name in paths {
        if writing
            && matches!(mode, Mode::Manage | Mode::Computer)
            && !expand(&name)?.try_exists()?
        {
            continue;
        }
        let path = resolve(&name).map_err(|error| anyhow::anyhow!("{error:#}"))?;
        if !targets.contains(&path) {
            targets.push(path)
        }
    }
    if targets.is_empty() {
        return Ok(Vec::new());
    }
    if mode != Mode::Computer
        && (confirm || mode == Mode::Ask || targets.iter().any(|path| sensitive(path)))
    {
        let list = targets
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
            .join("\n");
        ensure!(workspace::confirm(app,"Share local files?", &format!("Send these text files or folder listings to {provider} with this chat?\n\n{list}\n\nAttachments remain in the conversation.")), "Sharing cancelled. Your draft was kept.");
    }
    ensure!(
        policy(directory)? == mode,
        "File access changed. Send again to use the new setting."
    );
    let mut total = 0;
    let mut total_images = 0;
    let mut files = Vec::new();
    for target in targets {
        let file = attachment(&target)
            .map_err(|error| anyhow::anyhow!("{}: {error:#}", target.display()))?;
        if let Some(data) = &file.data {
            total_images += data.len();
            ensure!(
                total_images <= 64 * 1024 * 1024,
                "Named images exceed 64 MiB together. Send fewer images at once."
            );
        } else {
            total += file.text.len();
            ensure!(
                total <= 1024 * 1024,
                "Named files exceed 1 MiB. Send fewer files together."
            );
        }
        files.push(file);
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn permissions_and_named_files() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(policy(dir.path()).unwrap(), Mode::Ask);
        fs::write(dir.path().join(POLICY), r#""full""#).unwrap();
        assert_eq!(policy(dir.path()).unwrap(), Mode::Full);
        let file = dir.path().join("game log.txt");
        fs::write(&file, "Minecraft sample").unwrap();
        assert_eq!(attachment(&file).unwrap().text, "Minecraft sample");
        assert!(attachment(dir.path())
            .unwrap()
            .text
            .contains("game log.txt"));
        assert!(sensitive(Path::new("/home/example/.ssh/id_ed25519")));
        assert!(resolve("relative.txt").is_err());
        fs::write(&file, [0, 1, 2]).unwrap();
        assert!(attachment(&file).is_err());
        let image = dir.path().join("shot.png");
        fs::write(
            &image,
            [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 0],
        )
        .unwrap();
        let attached = attachment(&image).unwrap();
        assert_eq!(attached.mime.as_deref(), Some("image/png"));
        assert!(attached.text.is_empty());
        assert!(attached.data.is_some());
        fs::write(&image, b"not an image").unwrap();
        assert!(attachment(&image).is_err());
    }
}
