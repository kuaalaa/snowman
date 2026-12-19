use crate::access::{expand, Mode};
use anyhow::{bail, ensure, Context, Result};
use serde_json::Value;
use snowman_core::files;
use std::{
    fs,
    path::{Component, Path, PathBuf},
    process::Stdio,
    time::Duration,
};

const TAGS: [&str; 5] = [
    "snowman-edit",
    "snowman-read",
    "snowman-shell",
    "snowman-file",
    "snowman-list",
];

/// Tool blocks that are consumed directly by Snowman for a given access mode.
/// In Full file access (Manage) only project read/edit blocks are consumed;
/// snowman-file proposals stay visible for the user's review.
fn executable_tags(mode: Mode) -> &'static [&'static str] {
    match mode {
        Mode::Manage => &["snowman-edit", "snowman-read", "snowman-list"],
        Mode::Computer => &TAGS,
        _ => &[],
    }
}

fn hidden_tags(mode: Mode) -> &'static [&'static str] {
    executable_tags(mode)
}

#[derive(Clone)]
pub struct ToolContext {
    pub directory: PathBuf,
    pub mode: Mode,
    pub project: Option<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct ToolCall {
    tag: String,
    value: Value,
}

impl ToolCall {
    pub fn activity(&self) -> String {
        match self.tag.as_str() {
            "snowman-read" => format!(
                "Read {}",
                self.value["path"].as_str().unwrap_or("file")
            ),
            "snowman-edit" => format!(
                "Edit {}",
                self.value["path"].as_str().unwrap_or("file")
            ),
            "snowman-shell" => format!(
                "Run {}",
                truncate(self.value["command"].as_str().unwrap_or("command"), 72)
            ),
            "snowman-file" => format!(
                "{} {}",
                self.value["action"].as_str().unwrap_or("Change"),
                self.value["path"].as_str().unwrap_or("file")
            ),
            "snowman-list" => match self.value["query"].as_str().filter(|query| !query.is_empty()) {
                Some(query) => format!("List files matching {query}"),
                None => "List files".into(),
            },
            _ => "Tool action".into(),
        }
    }
}

pub struct ToolOutcome {
    pub activity: String,
    pub result: String,
    pub ok: bool,
}

/// Removes consumed tool blocks from live text while keeping prose streaming.
pub struct StreamFilter {
    tags: &'static [&'static str],
    state: u8,
    pending: String,
}

impl StreamFilter {
    pub fn new(mode: Mode, enabled: bool) -> Self {
        Self {
            tags: if enabled { hidden_tags(mode) } else { &[] },
            state: 0,
            pending: String::new(),
        }
    }

    pub fn push(&mut self, text: &str, emit: &mut impl FnMut(&str)) {
        if self.tags.is_empty() {
            emit(text);
            return;
        }
        self.pending.push_str(text);
        loop {
            match self.state {
                0 => {
                    let Some(index) = find_open(&self.pending, self.tags) else {
                        let hold = partial_open(&self.pending, self.tags);
                        let split = self.pending.len() - hold;
                        if split > 0 {
                            emit(&self.pending[..split]);
                            self.pending.drain(..split);
                        }
                        return;
                    };
                    if index > 0 {
                        emit(&self.pending[..index]);
                        self.pending.drain(..index);
                    }
                    let Some(newline) = self.pending.find('\n') else {
                        // Hidden tag line is complete but its newline has not arrived yet.
                        self.state = 1;
                        return;
                    };
                    self.pending.drain(..=newline);
                    self.state = 2;
                }
                1 => {
                    let Some(newline) = self.pending.find('\n') else {
                        return;
                    };
                    self.pending.drain(..=newline);
                    self.state = 2;
                }
                _ => loop {
                    let Some(newline) = self.pending.find('\n') else {
                        return;
                    };
                    let closing = self.pending[..newline].trim_start().starts_with("```");
                    self.pending.drain(..=newline);
                    if closing {
                        self.state = 0;
                        break;
                    }
                },
            }
        }
    }

    pub fn finish(&mut self, emit: &mut impl FnMut(&str)) {
        if self.state == 0 && !self.pending.is_empty() {
            emit(&self.pending);
        }
        self.pending.clear();
        self.state = 0;
    }
}

fn find_open(text: &str, tags: &[&str]) -> Option<usize> {
    let mut offset = 0usize;
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim_start_matches([' ', '\t']);
        if let Some(rest) = trimmed.strip_prefix("```") {
            let token = rest
                .split(|c: char| c.is_whitespace())
                .next()
                .unwrap_or("");
            if tags.contains(&token) {
                return Some(offset + (line.len() - trimmed.len()));
            }
        }
        offset += line.len();
    }
    None
}

fn partial_open(text: &str, tags: &[&str]) -> usize {
    let line = text.rsplit('\n').next().unwrap_or(text);
    let trimmed = line.trim_start_matches([' ', '\t']);
    if trimmed.is_empty() {
        return 0;
    }
    for tag in tags {
        let marker = format!("```{tag}");
        if marker.starts_with(trimmed) {
            return line.len();
        }
    }
    0
}

pub fn extract(text: &str, mode: Mode) -> Vec<ToolCall> {
    let tags = executable_tags(mode);
    if tags.is_empty() {
        return Vec::new();
    }
    let lines: Vec<&str> = text.lines().collect();
    let mut calls = Vec::new();
    let mut index = 0;
    while index < lines.len() {
        let trimmed = lines[index].trim_start();
        let tag = trimmed.strip_prefix("```").and_then(|rest| {
            let name = rest.split_whitespace().next().unwrap_or("");
            tags.contains(&name).then_some(name)
        });
        if let Some(tag) = tag {
            let start = index + 1;
            let mut end = start;
            while end < lines.len() && !lines[end].trim_start().starts_with("```") {
                end += 1;
            }
            if end >= lines.len() {
                break;
            }
            let body = lines[start..end].join("\n");
            if let Ok(value) = serde_json::from_str::<Value>(&body) {
                if value.is_object() {
                    calls.push(ToolCall {
                        tag: tag.to_owned(),
                        value,
                    });
                }
            }
            index = end + 1;
            continue;
        }
        index += 1;
    }
    calls
}

pub fn format_results(outcomes: &[ToolOutcome]) -> String {
    outcomes
        .iter()
        .enumerate()
        .map(|(index, outcome)| {
            format!(
                "Tool result {} ({}):\n{}",
                index + 1,
                outcome.activity,
                outcome.result
            )
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

pub async fn execute(ctx: &ToolContext, call: ToolCall) -> ToolOutcome {
    let activity = call.activity();
    let outcome = match call.tag.as_str() {
        "snowman-read" => read(ctx, &call.value),
        "snowman-edit" => edit(ctx, &call.value),
        "snowman-file" => file_change(ctx, &call.value),
        "snowman-shell" => shell(ctx, &call.value).await,
        "snowman-list" => list(ctx, &call.value),
        _ => Err(anyhow::anyhow!("Unknown tool action")),
    };
    match outcome {
        Ok(result) => ToolOutcome {
            activity,
            result,
            ok: true,
        },
        Err(error) => ToolOutcome {
            activity,
            result: format!("Error: {error:#}"),
            ok: false,
        },
    }
}

fn truncate(text: &str, limit: usize) -> String {
    if text.len() <= limit {
        return text.to_owned();
    }
    let mut end = limit;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}\n[Output truncated]", &text[..end])
}

fn project_target(root: &Path, relative: &str) -> Result<PathBuf> {
    ensure!(
        !relative.is_empty() && !relative.chars().any(char::is_control),
        "Invalid file path"
    );
    let path = Path::new(relative);
    ensure!(
        !path.is_absolute() && !relative.starts_with("~/"),
        "Use a project-relative path"
    );
    let root = root.canonicalize().context("Project folder unavailable")?;
    let mut current = root.clone();
    let mut names = Vec::new();
    for component in path.components() {
        match component {
            Component::Normal(name) => names.push(
                name.to_str()
                    .context("Path must use Unicode")?
                    .to_owned(),
            ),
            _ => bail!("Use a project-relative path"),
        }
    }
    ensure!(!names.is_empty(), "Missing file path");
    let (file, folders) = names.split_last().unwrap();
    ensure!(!files::is_private_name(file), "This path is restricted");
    for folder in folders {
        ensure!(!files::is_private_name(folder), "This path is restricted");
        current.push(folder);
        match fs::symlink_metadata(&current) {
            Ok(meta) => {
                ensure!(!meta.file_type().is_symlink(), "Symbolic links are restricted");
                ensure!(meta.is_dir(), "Expected a folder");
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                fs::create_dir(&current)?;
            }
            Err(error) => return Err(error.into()),
        }
        ensure!(
            current.canonicalize()?.starts_with(&root),
            "Path leaves the project"
        );
    }
    let target = current.join(file);
    ensure!(
        target
            .parent()
            .context("Missing parent folder")?
            .canonicalize()?
            .starts_with(&root),
        "Path leaves the project"
    );
    Ok(target)
}

fn validate_absolute(state_dir: &Path, path: &Path) -> Result<()> {
    ensure!(path.is_absolute(), "Use an absolute path or ~/");
    let text = path.to_string_lossy();
    ensure!(
        !text.contains('\0') && !text.chars().any(char::is_control),
        "Unsupported control character in path"
    );
    for component in path.components() {
        ensure!(
            !matches!(component, Component::ParentDir),
            "Relative parent segments are not allowed"
        );
    }
    for root in ["/dev", "/proc", "/sys"] {
        ensure!(
            !path.starts_with(root),
            "Choose a regular file, not a device or system path"
        );
    }
    ensure!(
        !path.starts_with(state_dir) && !state_dir.starts_with(path),
        "Snowman's live data folder cannot be accessed directly"
    );
    Ok(())
}

fn machine_target(state_dir: &Path, name: &str) -> Result<PathBuf> {
    ensure!(
        !name.chars().any(char::is_control),
        "Unsupported control character in path"
    );
    let expanded = expand(name)?;
    validate_absolute(state_dir, &expanded)?;
    let parent = expanded
        .parent()
        .context("Choose a file below the filesystem root")?
        .canonicalize()
        .context("The parent folder must exist")?;
    ensure!(
        !parent.starts_with(state_dir),
        "Snowman's live data folder cannot be accessed directly"
    );
    for root in ["/dev", "/proc", "/sys"] {
        ensure!(!parent.starts_with(root), "Choose a regular file");
    }
    let target = parent.join(expanded.file_name().context("Missing file name")?);
    ensure!(
        !target.starts_with(state_dir),
        "Snowman's live data folder cannot be accessed directly"
    );
    Ok(target)
}

fn read_text(state_dir: &Path, name: &str) -> Result<String> {
    ensure!(
        !name.chars().any(char::is_control),
        "Unsupported control character in path"
    );
    let expanded = expand(name)?;
    validate_absolute(state_dir, &expanded)?;
    let meta = fs::symlink_metadata(&expanded).with_context(|| format!("Cannot open {name}"))?;
    ensure!(
        meta.is_file() && !meta.file_type().is_symlink(),
        "Select a regular text file"
    );
    let parent = expanded
        .parent()
        .context("Choose a file below the filesystem root")?
        .canonicalize()?;
    ensure!(
        !parent.starts_with(state_dir),
        "Snowman's live data folder cannot be accessed directly"
    );
    for root in ["/dev", "/proc", "/sys"] {
        ensure!(!parent.starts_with(root), "Select a regular text file");
    }
    let document = files::read_tool(&expanded)?;
    Ok(format!(
        "Contents of {}:\n{}",
        expanded.display(),
        document.text
    ))
}

fn read(ctx: &ToolContext, value: &Value) -> Result<String> {
    let name = value["path"].as_str().context("Missing file path")?;
    match ctx.mode {
        Mode::Manage => {
            let root = ctx
                .project
                .as_deref()
                .context("Select a project folder before reading project files")?;
            let path = files::resolve(root, name)?;
            let document = files::read_tool(&path)?;
            Ok(format!("Contents of {name}:\n{}", document.text))
        }
        Mode::Computer => {
            if name.starts_with('/') || name.starts_with("~/") {
                read_text(&ctx.directory, name)
            } else {
                let root = ctx
                    .project
                    .as_deref()
                    .context("Select a project folder or use an absolute path")?;
                let path = files::resolve(root, name)?;
                let document = files::read_tool(&path)?;
                Ok(format!("Contents of {name}:\n{}", document.text))
            }
        }
        _ => bail!("Enable Full file access or Full computer access in /permissions to read files."),
    }
}

fn write_text(target: &Path, text: &str) -> Result<()> {
    ensure!(
        text.len() as u64 <= files::TOOL_LIMIT,
        "File contents exceed 16 MiB"
    );
    ensure!(!text.contains('\0'), "File contents must be UTF-8 text");
    match fs::symlink_metadata(target) {
        Ok(meta) => {
            ensure!(!meta.file_type().is_symlink(), "Symbolic links are restricted");
            ensure!(meta.is_file(), "Expected a regular file");
            let before = files::read_tool(target)?;
            files::save_tool(target, text, Some(&before.version))?;
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            files::save_tool(target, text, None)?;
        }
        Err(error) => return Err(error.into()),
    }
    Ok(())
}

fn edit(ctx: &ToolContext, value: &Value) -> Result<String> {
    let name = value["path"].as_str().context("Missing file path")?;
    let text = value["text"]
        .as_str()
        .context("Missing complete file contents (text)")?;
    let target = match ctx.mode {
        Mode::Manage => {
            let root = ctx
                .project
                .as_deref()
                .context("Select a project folder before editing project files. For files outside projects enable Full computer access in /permissions.")?;
            project_target(root, name)?
        }
        Mode::Computer => {
            if name.starts_with('/') || name.starts_with("~/") {
                machine_target(&ctx.directory, name)?
            } else {
                let root = ctx
                    .project
                    .as_deref()
                    .context("Select a project folder or use an absolute path")?;
                project_target(root, name)?
            }
        }
        _ => bail!("Enable Full file access or Full computer access in /permissions to edit files."),
    };
    let existed = target.exists();
    write_text(&target, text)?;
    Ok(format!(
        "{} {} ({} bytes)",
        if existed { "Updated" } else { "Created" },
        target.display(),
        text.len()
    ))
}

fn list(ctx: &ToolContext, value: &Value) -> Result<String> {
    let query = value["query"].as_str().unwrap_or("");
    ensure!(
        query.len() <= 1024 && !query.chars().any(char::is_control),
        "Invalid search query"
    );
    let root = match &ctx.project {
        Some(root) => root.clone(),
        None => match ctx.mode {
            Mode::Computer => PathBuf::from(
                std::env::var_os("HOME").context("Home folder unavailable")?,
            ),
            Mode::Manage => {
                bail!("Select a project folder before listing project files.")
            }
            _ => bail!(
                "Enable Full file access or Full computer access in /permissions to list files."
            ),
        },
    };
    let files = files::list_tool(&root, query);
    if files.is_empty() {
        return Ok(format!(
            "No files under {} match {}.",
            root.display(),
            if query.is_empty() { "the listing" } else { query }
        ));
    }
    Ok(format!(
        "{} file(s) under {}:\n{}",
        files.len(),
        root.display(),
        files.join("\n")
    ))
}

fn file_change(ctx: &ToolContext, value: &Value) -> Result<String> {
    ensure!(
        ctx.mode == Mode::Computer,
        "Enable Full computer access in /permissions to apply file actions directly. Use snowman-edit for files inside the active project."
    );
    crate::changes::apply_direct_path(&ctx.directory, value.clone())
}

async fn shell(ctx: &ToolContext, value: &Value) -> Result<String> {
    ensure!(
        ctx.mode == Mode::Computer,
        "Enable Full computer access in /permissions to run shell commands."
    );
    let command = value["command"].as_str().context("Missing shell command")?;
    ensure!(!command.trim().is_empty(), "Shell command is empty");
    ensure!(command.len() <= 32 * 1024, "Shell command is too long");
    let cwd = ctx
        .project
        .clone()
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("."));
    let mut process = if cfg!(target_os = "windows") {
        let mut cmd = tokio::process::Command::new("cmd");
        cmd.arg("/C").arg(command);
        cmd
    } else {
        let mut cmd = tokio::process::Command::new("sh");
        cmd.arg("-c").arg(command);
        cmd
    };
    process
        .current_dir(&cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let timeout = std::env::var("SNOWMAN_SHELL_TIMEOUT_SECS")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .filter(|secs| *secs > 0)
        .map(Duration::from_secs)
        .unwrap_or(Duration::from_secs(900));
    let output = tokio::time::timeout(timeout, process.output())
        .await
        .with_context(|| format!("Command timed out after {} seconds", timeout.as_secs()))??;
    let code = output
        .status
        .code()
        .map(|code| code.to_string())
        .unwrap_or_else(|| "terminated".into());
    Ok(format!(
        "Exit status: {code}\nStdout:\n{}\nStderr:\n{}",
        truncate(&String::from_utf8_lossy(&output.stdout), 1024 * 1024),
        truncate(&String::from_utf8_lossy(&output.stderr), 1024 * 1024)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn extracts_mode_appropriate_tools() {
        let text = "I will inspect.\n```snowman-read\n{\"path\":\"src/main.ts\"}\n```\n\n```snowman-shell\n{\"command\":\"ls -la\"}\n```\n```snowman-edit\n{\"path\":\"x\",\"text\":\"incomplete\"";
        let direct = extract(text, Mode::Manage);
        assert_eq!(direct.len(), 1);
        assert_eq!(direct[0].activity(), "Read src/main.ts");
        let full = extract(text, Mode::Computer);
        assert_eq!(full.len(), 2);
        assert_eq!(full[0].activity(), "Read src/main.ts");
        assert_eq!(full[1].activity(), "Run ls -la");
        assert!(extract(text, Mode::Full).is_empty());
    }

    #[test]
    fn filter_streams_prose_and_hides_consumed_tools() {
        let mut filter = StreamFilter::new(Mode::Manage, true);
        let mut visible = String::new();
        for chunk in [
            "Let me check.",
            "\n```snowman-re",
            "ad\n{\"path\":\"a.txt\"}\n``",
            "`\n\nDone.\n```snowman-file\n{\"action\":\"delete\",\"path\":\"~/x\"}\n```",
        ] {
            filter.push(chunk, &mut |part| visible.push_str(part));
        }
        filter.finish(&mut |part| visible.push_str(part));
        assert_eq!(
            visible,
            "Let me check.\n\nDone.\n```snowman-file\n{\"action\":\"delete\",\"path\":\"~/x\"}\n```"
        );

        let mut filter = StreamFilter::new(Mode::Computer, true);
        let mut visible = String::new();
        for chunk in [
            "Applied.\n```snowman-file\n{\"action\":\"mkdir\",\"path\":\"~/x\"}\n```\nDone.",
        ] {
            filter.push(chunk, &mut |part| visible.push_str(part));
        }
        filter.finish(&mut |part| visible.push_str(part));
        assert_eq!(visible, "Applied.\nDone.");
    }

    #[tokio::test]
    async fn project_edit_writes_into_directory() -> Result<()> {
        let project = tempfile::tempdir()?;
        let state = tempfile::tempdir()?;
        let ctx = ToolContext {
            directory: state.path().to_path_buf(),
            mode: Mode::Manage,
            project: Some(project.path().to_path_buf()),
        };
        let outcome = execute(
            &ctx,
            ToolCall {
                tag: "snowman-edit".into(),
                value: json!({"path":"src/new.ts","text":"export const x = 1;\n"}),
            },
        )
        .await;
        assert!(outcome.ok, "{}", outcome.result);
        assert_eq!(
            fs::read_to_string(project.path().join("src/new.ts"))?,
            "export const x = 1;\n"
        );
        let outcome = execute(
            &ctx,
            ToolCall {
                tag: "snowman-edit".into(),
                value: json!({"path":"../escape.txt","text":"no"}),
            },
        )
        .await;
        assert!(!outcome.ok);
        assert!(!project.path().parent().unwrap().join("escape.txt").exists());
        Ok(())
    }

    #[tokio::test]
    async fn lists_and_filters_project_files() -> Result<()> {
        let project = tempfile::tempdir()?;
        let state = tempfile::tempdir()?;
        fs::create_dir_all(project.path().join("src"))?;
        fs::write(project.path().join("src/main.rs"), "fn main() {}")?;
        fs::write(project.path().join("README.md"), "notes")?;
        let ctx = ToolContext {
            directory: state.path().to_path_buf(),
            mode: Mode::Manage,
            project: Some(project.path().to_path_buf()),
        };
        let calls = extract(
            "```snowman-list\n{\"query\":\"src\"}\n```",
            Mode::Manage,
        );
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].activity(), "List files matching src");
        let outcome = execute(&ctx, calls.into_iter().next().unwrap()).await;
        assert!(outcome.ok, "{}", outcome.result);
        assert!(outcome.result.contains("src/main.rs"));
        assert!(!outcome.result.contains("README.md"));
        Ok(())
    }

    #[tokio::test]
    async fn computer_access_reads_and_runs_shell() -> Result<()> {
        let state = tempfile::tempdir()?;
        let other = tempfile::tempdir()?;
        let target = other.path().join("note.txt");
        fs::write(&target, "hello")?;
        let ctx = ToolContext {
            directory: state.path().to_path_buf(),
            mode: Mode::Computer,
            project: None,
        };
        let read = execute(
            &ctx,
            ToolCall {
                tag: "snowman-read".into(),
                value: json!({"path": target.display().to_string()}),
            },
        )
        .await;
        assert!(read.ok, "{}", read.result);
        assert!(read.result.contains("hello"));
        let shell = execute(
            &ctx,
            ToolCall {
                tag: "snowman-shell".into(),
                value: json!({"command":"printf ok"}),
            },
        )
        .await;
        assert!(shell.ok, "{}", shell.result);
        assert!(shell.result.contains("ok"));
        assert!(shell.result.contains("Exit status: 0"));
        Ok(())
    }
}
