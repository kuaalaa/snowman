use anyhow::{bail, ensure, Context, Result};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::{Component, Path, PathBuf},
};
use walkdir::WalkDir;

const LIMIT: u64 = 512 * 1024;

#[derive(Serialize)]
pub struct Document {
    pub path: String,
    pub text: String,
    pub version: String,
}

fn version(text: &str) -> String {
    format!("{:x}", Sha256::digest(text.as_bytes()))
}

fn private(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name == ".git"
        || name == ".env"
        || name.starts_with(".env.")
        || [
            "credentials",
            "secrets",
            "auth.json",
            "credentials.json",
            ".ssh",
            ".aws",
            ".codex",
            ".npmrc",
            ".netrc",
        ]
        .contains(&name.as_str())
        || [".pem", ".key", ".pfx", ".p12", ".sqlite", ".db"]
            .iter()
            .any(|suffix| name.ends_with(suffix))
}

pub fn resolve(root: &Path, relative: &str) -> Result<PathBuf> {
    let root = root.canonicalize()?;
    ensure!(root.is_dir(), "Project folder is unavailable");
    let mut path = root.clone();
    let mut components = Path::new(relative).components().peekable();
    ensure!(components.peek().is_some(), "Select a file");
    while let Some(component) = components.next() {
        let Component::Normal(name) = component else {
            bail!("Use a project-relative path")
        };
        let name = name.to_str().context("Path must use Unicode")?;
        ensure!(
            !private(name) && !name.contains([':', '\\']) && !name.ends_with(['.', ' ']),
            "This path is restricted"
        );
        path.push(name);
        match fs::symlink_metadata(&path) {
            Ok(meta) => {
                ensure!(
                    !meta.file_type().is_symlink(),
                    "Symbolic links are restricted"
                );
                ensure!(
                    path.canonicalize()?.starts_with(&root),
                    "Path leaves the project"
                );
                ensure!(
                    if components.peek().is_some() {
                        meta.is_dir()
                    } else {
                        meta.is_file()
                    },
                    "Expected a regular file"
                );
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && components.peek().is_none() => {}
            Err(e) => return Err(e.into()),
        }
    }
    Ok(path)
}

pub fn read(path: &Path) -> Result<Document> {
    let meta = fs::symlink_metadata(path)?;
    ensure!(
        meta.is_file() && !meta.file_type().is_symlink() && meta.len() <= LIMIT,
        "Select a regular text file under 512 KiB"
    );
    let mut text = String::new();
    fs::File::open(path)?
        .take(LIMIT + 1)
        .read_to_string(&mut text)
        .context("File must contain UTF-8 text")?;
    ensure!(
        text.len() as u64 <= LIMIT && !text.contains('\0'),
        "File is too large or binary"
    );
    Ok(Document {
        path: path.to_string_lossy().into_owned(),
        version: version(&text),
        text,
    })
}

pub fn save(path: &Path, text: &str, expected: Option<&str>) -> Result<Document> {
    ensure!(text.len() as u64 <= LIMIT, "File exceeds 512 KiB");
    if let Some(expected) = expected {
        ensure!(
            read(path)?.version == expected,
            "File changed on disk. Reopen it before saving."
        );
    }
    let mut draft =
        tempfile::NamedTempFile::new_in(path.parent().context("File requires a directory")?)?;
    draft.write_all(text.as_bytes())?;
    if let Some(expected) = expected {
        ensure!(
            read(path)?.version == expected,
            "File changed on disk. Reopen it before saving."
        );
        draft
            .as_file()
            .set_permissions(fs::metadata(path)?.permissions())?;
        draft.as_file().sync_all()?;
        draft.persist(path)?;
    } else {
        draft.as_file().sync_all()?;
        draft
            .persist_noclobber(path)
            .context("The file already exists or could not be created")?;
    }
    read(path)
}

pub fn list(root: &Path, query: &str, ignored: &[String]) -> Vec<String> {
    let query = query.to_lowercase();
    WalkDir::new(root)
        .max_depth(12)
        .follow_links(false)
        .into_iter()
        .filter_entry(|entry| {
            let name = entry.file_name().to_string_lossy();
            entry.depth() == 0
                || (!entry.file_type().is_symlink()
                    && !private(&name)
                    && !["node_modules", "target", "dist", ".venv"].contains(&name.as_ref())
                    && !ignored.iter().any(|ignored| ignored == &name))
        })
        .take(30_000)
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.file_type().is_file())
        .filter_map(|entry| {
            entry
                .path()
                .strip_prefix(root)
                .ok()
                .map(|p| p.to_string_lossy().replace('\\', "/"))
        })
        .filter(|path| path.to_lowercase().contains(&query))
        .take(500)
        .collect()
}

pub fn diff(path: &str, current: &str, proposed: &str) -> String {
    similar::TextDiff::from_lines(current, proposed)
        .unified_diff()
        .header(path, path)
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_updates_use_content_versions_and_create_never_overwrites() {
        let dir = tempfile::tempdir().unwrap();
        assert!(resolve(dir.path(), "../elsewhere").is_err());
        assert!(resolve(dir.path(), ".env.local").is_err());
        let path = resolve(dir.path(), "notes.md").unwrap();
        let first = save(&path, "hello", None).unwrap();
        assert!(save(&path, "overwrite", None).is_err());
        let second = save(&path, "world", Some(&first.version)).unwrap();
        assert!(save(&path, "stale", Some(&first.version)).is_err());
        assert_eq!(read(&path).unwrap().version, second.version);
    }

    #[cfg(unix)]
    #[test]
    fn project_paths_reject_symlinked_directories() {
        let root = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(outside.path(), root.path().join("escape")).unwrap();
        assert!(resolve(root.path(), "escape/notes.md").is_err());
    }
}
