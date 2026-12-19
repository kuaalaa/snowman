use crate::{blocking, message, AppState, Reply};
use serde::Serialize;
use snowman_core::{
    files::{self, Document},
    store,
};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

pub fn confirm(app: &AppHandle, title: &str, content: &str) -> bool {
    app.dialog()
        .message(content)
        .title(title)
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCancelCustom(
            "Continue".into(),
            "Cancel".into(),
        ))
        .blocking_show()
}

async fn project(state: &AppState, id: &str) -> Reply<(PathBuf, Vec<String>)> {
    let snapshot = store::load(&state.pool).await.map_err(message)?;
    let entry = snapshot
        .data
        .get("projects")
        .and_then(|value| value.as_array())
        .and_then(|projects| {
            projects
                .iter()
                .find(|p| p.get("id").and_then(|id| id.as_str()) == Some(id))
        })
        .ok_or("Select an imported project")?;
    let path = entry
        .get("path")
        .and_then(|v| v.as_str())
        .ok_or("Project folder is missing")?;
    if !store::project_authorized(&state.pool, path)
        .await
        .map_err(message)?
    {
        return Err("Import the folder again to give snowman access".into());
    }
    let expected = PathBuf::from(path);
    let canonical = blocking(move || Ok(expected.canonicalize()?)).await?;
    if canonical.as_os_str() != std::ffi::OsStr::new(path) {
        return Err("The project folder moved or now resolves to a different location".into());
    }
    let ignored = entry
        .get("ignored")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|x| !x.is_empty())
        .map(str::to_owned)
        .collect();
    Ok((PathBuf::from(path), ignored))
}

pub async fn root(state: &AppState, id: &str) -> Reply<PathBuf> {
    project(state, id).await.map(|(path, _)| path)
}

#[tauri::command]
pub async fn choose_project(
    app: AppHandle,
    state: State<'_, AppState>,
    create: bool,
) -> Reply<Option<String>> {
    let selection = blocking(move || {
        let selection = if create {
            app.dialog()
                .file()
                .set_title("Choose a new project folder name")
                .blocking_save_file()
        } else {
            app.dialog()
                .file()
                .set_title("Import a project folder")
                .blocking_pick_folder()
        };
        let Some(selected) = selection else {
            return Ok(None);
        };
        let path = selected.into_path()?;
        if create {
            std::fs::create_dir(&path)?;
        }
        let canonical = path.canonicalize()?;
        let display = canonical
            .to_str()
            .ok_or_else(|| anyhow::anyhow!("Folder path must use Unicode"))?;
        Ok(Some(display.to_owned()))
    })
    .await?;
    if let Some(path) = selection.as_deref() {
        store::authorize_project(&state.pool, path)
            .await
            .map_err(message)?;
    }
    Ok(selection)
}

#[tauri::command]
pub async fn list_files(
    state: State<'_, AppState>,
    project_id: String,
    query: String,
) -> Reply<Vec<String>> {
    let (path, ignored) = project(&state, &project_id).await?;
    blocking(move || Ok(files::list(&path, &query, &ignored))).await
}

#[derive(Serialize)]
pub struct Match {
    path: String,
    line: usize,
    text: String,
}

#[tauri::command]
pub async fn search_files(
    state: State<'_, AppState>,
    project_id: String,
    query: String,
) -> Reply<Vec<Match>> {
    let (root, ignored) = project(&state, &project_id).await?;
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return Ok(vec![]);
    }
    blocking(move || {
        let mut matches = Vec::new();
        for path in files::list(&root, "", &ignored) {
            let Ok(document) = files::resolve(&root, &path).and_then(|path| files::read(&path))
            else {
                continue;
            };
            for (index, text) in document.text.lines().enumerate() {
                if text.to_lowercase().contains(&needle) {
                    matches.push(Match {
                        path: path.clone(),
                        line: index + 1,
                        text: text.chars().take(400).collect(),
                    });
                    if matches.len() == 100 {
                        return Ok(matches);
                    }
                }
            }
        }
        Ok(matches)
    })
    .await
}

#[tauri::command]
pub async fn read_file(
    state: State<'_, AppState>,
    project: String,
    path: String,
) -> Reply<Document> {
    let root = root(&state, &project).await?;
    blocking(move || {
        let mut document = files::read(&files::resolve(&root, &path)?)?;
        document.path = path;
        Ok(document)
    })
    .await
}

#[tauri::command]
pub async fn choose_text(app: AppHandle, markdown: bool) -> Reply<Vec<Document>> {
    blocking(move || {
        let mut dialog = app.dialog().file().set_title("Choose text files");
        if markdown {
            dialog = dialog.add_filter("Markdown", &["md", "markdown"]);
        }
        dialog
            .blocking_pick_files()
            .unwrap_or_default()
            .into_iter()
            .take(8)
            .map(|path| files::read(&path.into_path()?))
            .collect()
    })
    .await
}

/// Paperclip picker for chat attachments: text and vision images together.
#[tauri::command]
pub async fn choose_attachment(app: AppHandle) -> Reply<Vec<serde_json::Value>> {
    blocking(move || {
        let Some(paths) = app
            .dialog()
            .file()
            .set_title("Choose text or image files")
            .add_filter(
                "Text and images",
                &[
                    "md", "markdown", "txt", "log", "json", "csv", "tsv", "yaml", "yml", "toml",
                    "xml", "html", "css", "js", "ts", "tsx", "jsx", "rs", "py", "sh", "c", "h",
                    "cpp", "hpp", "go", "java", "png", "jpg", "jpeg", "gif", "webp",
                ],
            )
            .add_filter("Images", &["png", "jpg", "jpeg", "gif", "webp"])
            .blocking_pick_files()
        else {
            return Ok(Vec::new());
        };
        let mut attachments = Vec::new();
        for path in paths.into_iter().take(8) {
            attachments.push(serde_json::to_value(crate::access::attachment(
                &path.into_path()?,
            )?)?);
        }
        Ok(attachments)
    })
    .await
}

fn is_markdown(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "md" | "markdown"))
}

#[tauri::command]
pub async fn export_markdown(
    app: AppHandle,
    name: String,
    text: String,
) -> Reply<Option<Document>> {
    blocking(move || {
        let Some(target) = app
            .dialog()
            .file()
            .set_file_name(name)
            .add_filter("Markdown", &["md", "markdown"])
            .blocking_save_file()
        else {
            return Ok(None);
        };
        let path = target.into_path()?;
        anyhow::ensure!(is_markdown(&path), "Use a .md or .markdown extension");
        Ok(Some(files::save(&path, &text, None)?))
    })
    .await
}

#[tauri::command]
pub async fn save_file(
    app: AppHandle,
    state: State<'_, AppState>,
    project: Option<String>,
    path: String,
    text: String,
    expected: Option<String>,
) -> Reply<Document> {
    let is_project = project.is_some();
    let target = match project {
        Some(ref project) => {
            let root = root(&state, project).await?;
            let actual = path.clone();
            blocking(move || files::resolve(&root, &actual)).await?
        }
        None => PathBuf::from(&path),
    };
    blocking(move || {
        anyhow::ensure!(
            is_markdown(&target),
            "The document editor saves Markdown files"
        );
        if !is_project
            && !confirm(
                &app,
                "Save Markdown file",
                &format!("Write to {}?", target.display()),
            )
        {
            anyhow::bail!("Save cancelled");
        }
        let state = app.state::<AppState>();
        let _lock = state
            .file_writes
            .lock()
            .map_err(|_| anyhow::anyhow!("Could not lock file writes"))?;
        let mut document = files::save(&target, &text, expected.as_deref())?;
        document.path = path;
        Ok(document)
    })
    .await
}

#[derive(Serialize)]
pub struct EditPreview {
    diff: String,
    version: Option<String>,
}

#[tauri::command]
pub async fn preview_edit(
    state: State<'_, AppState>,
    project: String,
    path: String,
    text: String,
) -> Reply<EditPreview> {
    let root = root(&state, &project).await?;
    blocking(move || {
        anyhow::ensure!(text.len() <= 512 * 1024, "Proposed file exceeds 512 KiB");
        let target = files::resolve(&root, &path)?;
        let existing = if target.exists() {
            Some(files::read(&target)?)
        } else {
            None
        };
        Ok(EditPreview {
            diff: files::diff(&path, existing.as_ref().map_or("", |d| &d.text), &text),
            version: existing.map(|d| d.version),
        })
    })
    .await
}

#[tauri::command]
pub async fn apply_edit(
    app: AppHandle,
    state: State<'_, AppState>,
    project: String,
    path: String,
    text: String,
    expected: Option<String>,
) -> Reply<bool> {
    let root = root(&state, &project).await?;
    blocking(move || {
        if !confirm(
            &app,
            "Apply file change",
            &format!(
                "Write the reviewed change to {} in {}?",
                path,
                root.display()
            ),
        ) {
            return Ok(false);
        }
        let state = app.state::<AppState>();
        let _lock = state
            .file_writes
            .lock()
            .map_err(|_| anyhow::anyhow!("Could not lock file writes"))?;
        files::save(&files::resolve(&root, &path)?, &text, expected.as_deref())?;
        Ok(true)
    })
    .await
}
