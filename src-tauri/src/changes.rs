use crate::{
    access::{expand, policy, Mode},
    blocking, AppState, Reply,
};
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use snowman_core::files;
use std::{
    fs,
    path::{Path, PathBuf},
};
use tauri::{AppHandle, Manager, State};

#[derive(Deserialize, Debug, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Operation {
    Create,
    Edit,
    Mkdir,
    Move,
    Delete,
}

#[derive(Deserialize)]
pub struct Change {
    action: Operation,
    path: String,
    text: Option<String>,
    destination: Option<String>,
    version: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
pub struct Review {
    path: PathBuf,
    destination: Option<PathBuf>,
    diff: String,
    version: String,
    folder: bool,
}

fn authorize(root: &Path) -> Result<()> {
    ensure!(
        policy(root)? == Mode::Manage,
        "Select Full file access in /permissions first."
    );
    Ok(())
}

fn target(root: &Path, name: &str) -> Result<PathBuf> {
    ensure!(
        !name.chars().any(char::is_control),
        "Unsupported control character in path"
    );
    let input = expand(name)?;
    let parent = input
        .parent()
        .context("Choose a file or folder below the filesystem root")?
        .canonicalize()
        .context("The parent folder must exist")?;
    let path = parent.join(input.file_name().context("Missing file name")?);
    ensure!(
        !path.starts_with(root) && !root.starts_with(&path),
        "Snowman's live data folder and its ancestors cannot be changed"
    );
    #[cfg(target_os = "linux")]
    ensure!(
        !["/dev", "/proc", "/sys"]
            .iter()
            .any(|p| path.starts_with(p)),
        "Choose a regular file or folder"
    );
    if let Ok(meta) = path.symlink_metadata() {
        ensure!(
            meta.is_file() || meta.is_dir(),
            "Choose a regular file or folder, not a link or device"
        );
    }
    Ok(path)
}

fn review(root: &Path, change: &Change) -> Result<Review> {
    authorize(root)?;
    let path = target(root, &change.path)?;
    let mut result = Review {
        path: path.clone(),
        destination: None,
        diff: String::new(),
        version: String::new(),
        folder: false,
    };
    let label = path.to_string_lossy();
    match change.action {
        Operation::Create | Operation::Mkdir => {
            ensure!(
                !path.try_exists()?,
                "Already exists. Choose another path or use Edit."
            );
            result.folder = change.action == Operation::Mkdir;
            if !result.folder {
                let text = change.text.as_deref().context("Missing file contents")?;
                validate_text(text)?;
                result.diff = files::diff(&label, "", text);
            }
        }
        Operation::Edit => {
            let text = change.text.as_deref().context("Missing replacement text")?;
            validate_text(text)?;
            let before = files::read(&path)?;
            if let Some(version) = &change.version {
                ensure!(
                    version == &before.version,
                    "File changed since opening. Reload it first."
                );
            }
            ensure!(before.text != text, "No changes to apply.");
            result.diff = files::diff(&label, &before.text, text);
            result.version = before.version;
        }
        Operation::Move | Operation::Delete => {
            let meta = path.symlink_metadata()?;
            result.folder = meta.is_dir();
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                result.version = format!(
                    "{}:{}:{}:{}:{}",
                    meta.dev(),
                    meta.ino(),
                    meta.ctime(),
                    meta.ctime_nsec(),
                    meta.len()
                );
            }
            #[cfg(not(unix))]
            {
                result.version = format!("{:?}:{}", meta.modified()?, meta.len());
            }
            if change.action == Operation::Move {
                let dest = target(
                    root,
                    change
                        .destination
                        .as_deref()
                        .context("Missing destination")?,
                )?;
                ensure!(!dest.try_exists()?, "The destination already exists");
                ensure!(
                    !dest.starts_with(&path),
                    "Cannot move a folder inside itself"
                );
                result.destination = Some(dest);
            }
        }
    }
    Ok(result)
}

fn validate_text(text: &str) -> Result<()> {
    ensure!(
        text.len() as u64 <= files::TOOL_LIMIT && !text.contains('\0'),
        "Use UTF-8 text up to 16 MiB"
    );
    Ok(())
}

fn perform(root: &Path, change: &Change, expected: &Review) -> Result<()> {
    let verified = review(root, change)?;
    ensure!(
        &verified == expected,
        "The target or contents changed. Review again."
    );
    let path = &verified.path;
    match change.action {
        Operation::Create | Operation::Edit => {
            let version = (change.action == Operation::Edit).then_some(verified.version.as_str());
            files::save(
                path,
                change.text.as_deref().context("Missing text")?,
                version,
            )?;
        }
        Operation::Mkdir => fs::create_dir(path)?,
        Operation::Delete | Operation::Move => {
            #[cfg(target_os = "linux")]
            {
                use gtk::gio::{self, prelude::FileExt};
                let source = gio::File::for_path(path);
                if let Some(dest) = verified.destination {
                    source.move_(
                        &gio::File::for_path(dest),
                        gio::FileCopyFlags::NONE,
                        gio::Cancellable::NONE,
                        None,
                    )?;
                } else {
                    source
                        .trash(gio::Cancellable::NONE)
                        .context("Could not move to Trash. Nothing was permanently deleted.")?;
                }
            }
            #[cfg(not(target_os = "linux"))]
            anyhow::bail!("Move and Trash require the Linux desktop build.")
        }
    }
    Ok(())
}

pub fn apply_direct_path(state: &Path, value: Json) -> Result<String> {
    let action = value["action"].as_str().context("Missing action")?;
    let name = value["path"].as_str().context("Missing path")?;
    let path = target(state, name)?;
    match action {
        "create" | "edit" => {
            let text = value["text"].as_str().context("Missing complete file text")?;
            validate_text(text)?;
            if action == "create" {
                ensure!(!path.try_exists()?, "Already exists. Use edit instead.");
                files::save_tool(&path, text, None)?;
                Ok(format!("Created {} ({} bytes)", path.display(), text.len()))
            } else {
                let before = files::read_tool(&path)?;
                files::save_tool(&path, text, Some(&before.version))?;
                Ok(format!("Updated {} ({} bytes)", path.display(), text.len()))
            }
        }
        "mkdir" => {
            ensure!(!path.try_exists()?, "Already exists.");
            fs::create_dir(&path)?;
            Ok(format!("Created folder {}", path.display()))
        }
        "move" => {
            let destination = target(
                state,
                value["destination"].as_str().context("Missing destination")?,
            )?;
            ensure!(!destination.try_exists()?, "The destination already exists");
            ensure!(
                !destination.starts_with(&path),
                "Cannot move a folder inside itself"
            );
            #[cfg(target_os = "linux")]
            {
                use gtk::gio::{self, prelude::FileExt};
                gio::File::for_path(&path).move_(
                    &gio::File::for_path(&destination),
                    gio::FileCopyFlags::NONE,
                    gio::Cancellable::NONE,
                    None,
                )?;
                Ok(format!("Moved {} to {}", path.display(), destination.display()))
            }
            #[cfg(not(target_os = "linux"))]
            anyhow::bail!("Move requires the Linux desktop build.")
        }
        "delete" => {
            #[cfg(target_os = "linux")]
            {
                use gtk::gio::{self, prelude::FileExt};
                gio::File::for_path(&path)
                    .trash(gio::Cancellable::NONE)
                    .context("Could not move to Trash. Nothing was permanently deleted.")?;
                Ok(format!("Moved {} to Trash", path.display()))
            }
            #[cfg(not(target_os = "linux"))]
            anyhow::bail!("Trash requires the Linux desktop build.")
        }
        _ => anyhow::bail!("Unknown file action: {action}"),
    }
}

#[tauri::command]
pub async fn open_local_text(state: State<'_, AppState>, path: String) -> Reply<files::Document> {
    let root = state.directory.clone();
    blocking(move || {
        authorize(&root)?;
        files::read(&target(&root, &path)?)
    })
    .await
}

#[tauri::command]
pub async fn review_change(state: State<'_, AppState>, change: Change) -> Reply<Review> {
    let root = state.directory.clone();
    blocking(move || review(&root, &change)).await
}

#[tauri::command]
pub async fn apply_change(app: AppHandle, change: Change, expected: Review) -> Reply<()> {
    blocking(move || {
        let state = app.state::<AppState>();
        let _guard = state
            .file_writes
            .lock()
            .map_err(|_| anyhow::anyhow!("File operations unavailable"))?;
        perform(&state.directory, &change, &expected)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "run with an isolated XDG_DATA_HOME on the same filesystem"]
    fn trash_roundtrip() -> Result<()> {
        let sandbox = PathBuf::from(std::env::var("SNOWMAN_TEST_ROOT")?);
        let data = sandbox.join("data");
        ensure!(std::env::var_os("XDG_DATA_HOME") == Some(data.clone().into_os_string()));
        let root = sandbox.join("state");
        fs::create_dir(&root)?;
        fs::write(root.join("file-access.json"), r#""manage""#)?;
        let file = sandbox.join("trash-test.txt");
        fs::write(&file, "recover me")?;
        let change = Change {
            action: Operation::Delete,
            path: file.display().to_string(),
            text: None,
            destination: None,
            version: None,
        };
        perform(&root, &change, &review(&root, &change)?)?;
        assert!(!file.exists());
        let trashed = data.join("Trash/files/trash-test.txt");
        assert_eq!(fs::read_to_string(&trashed)?, "recover me");
        fs::rename(trashed, file)?;
        Ok(())
    }

    #[test]
    fn lifecycle() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path().join("state");
        fs::create_dir(&root)?;
        let file = tmp.path().join("note.txt");
        let mut c = Change {
            action: Operation::Create,
            path: file.display().to_string(),
            text: Some("one".into()),
            destination: None,
            version: None,
        };
        assert!(review(&root, &c).is_err());
        fs::write(root.join("file-access.json"), r#""manage""#)?;
        perform(&root, &c, &review(&root, &c)?)?;
        assert!(review(&root, &c).is_err());
        c.action = Operation::Edit;
        c.text = Some("two".into());
        let before = review(&root, &c)?;
        fs::write(&file, "other")?;
        assert!(perform(&root, &c, &before).is_err());
        perform(&root, &c, &review(&root, &c)?)?;
        assert_eq!(fs::read_to_string(&file)?, "two");
        c.action = Operation::Mkdir;
        c.path = tmp.path().join("folder").display().to_string();
        perform(&root, &c, &review(&root, &c)?)?;
        c.action = Operation::Move;
        c.destination = Some(format!("{}/moved.txt", c.path));
        c.path = file.display().to_string();
        perform(&root, &c, &review(&root, &c)?)?;
        assert!(!file.exists());
        c.action = Operation::Delete;
        c.path = c.destination.take().unwrap();
        let deletion = review(&root, &c)?;
        fs::write(root.join("file-access.json"), r#""full""#)?;
        assert!(perform(&root, &c, &deletion).is_err());
        assert!(deletion.path.exists());
        Ok(())
    }
}
