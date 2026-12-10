use crate::server::ServerConfig;
use serde::Serialize;
use std::{
    fs,
    io::Write,
    path::{Component, Path, PathBuf},
    time::UNIX_EPOCH,
};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileEntry {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub modified: Option<u64>,
}

fn validate_relative(relative: &str) -> anyhow::Result<PathBuf> {
    let path = Path::new(relative);
    if path
        .components()
        .any(|component| !matches!(component, Component::Normal(_)))
    {
        anyhow::bail!("Path must be relative and cannot contain . or .. components");
    }
    Ok(path.to_path_buf())
}

pub fn resolve_path(
    config: &ServerConfig,
    relative: &str,
    allow_missing: bool,
) -> anyhow::Result<PathBuf> {
    let relative = validate_relative(relative)?;
    let root = config.directory.canonicalize()?;
    let target = root.join(relative);
    if !allow_missing {
        let resolved = target.canonicalize()?;
        if !resolved.starts_with(&root) {
            anyhow::bail!("Path escapes the server directory");
        }
        return Ok(resolved);
    }
    let mut ancestor = target.as_path();
    while !ancestor.exists() {
        ancestor = ancestor
            .parent()
            .ok_or_else(|| anyhow::anyhow!("No existing parent directory"))?;
    }
    let resolved_ancestor = ancestor.canonicalize()?;
    if !resolved_ancestor.starts_with(&root) {
        anyhow::bail!("Path escapes the server directory");
    }
    Ok(target)
}

pub fn list(config: &ServerConfig, relative: &str) -> anyhow::Result<Vec<FileEntry>> {
    let path = if relative.is_empty() {
        config.directory.canonicalize()?
    } else {
        resolve_path(config, relative, false)?
    };
    if !path.is_dir() {
        anyhow::bail!("Not a directory");
    }
    let mut entries = Vec::new();
    for item in fs::read_dir(path)? {
        let item = item?;
        let metadata = item.metadata()?;
        entries.push(FileEntry {
            name: item.file_name().to_string_lossy().to_string(),
            is_dir: metadata.is_dir(),
            size: metadata.len(),
            modified: metadata
                .modified()
                .ok()
                .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs()),
        });
    }
    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    Ok(entries)
}

pub fn read(config: &ServerConfig, relative: &str) -> anyhow::Result<String> {
    let path = resolve_path(config, relative, false)?;
    let metadata = fs::metadata(&path)?;
    if !metadata.is_file() || metadata.len() > 2 * 1024 * 1024 {
        anyhow::bail!("File is not a regular file or exceeds the 2 MiB editor limit");
    }
    Ok(fs::read_to_string(path)?)
}

pub fn write(config: &ServerConfig, relative: &str, contents: &[u8]) -> anyhow::Result<()> {
    if contents.len() > 2 * 1024 * 1024 {
        anyhow::bail!("File exceeds the 2 MiB editor limit");
    }
    let target = resolve_path(config, relative, true)?;
    let parent = target
        .parent()
        .ok_or_else(|| anyhow::anyhow!("Invalid target path"))?;
    fs::create_dir_all(parent)?;
    let parent = parent.canonicalize()?;
    let root = config.directory.canonicalize()?;
    if !parent.starts_with(root) {
        anyhow::bail!("Path escapes the server directory");
    }
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    temp.write_all(contents)?;
    temp.as_file().sync_all()?;
    temp.persist(&target)?;
    Ok(())
}

pub fn create_directory(config: &ServerConfig, relative: &str) -> anyhow::Result<()> {
    let path = resolve_path(config, relative, true)?;
    fs::create_dir(path)?;
    Ok(())
}

pub fn delete(config: &ServerConfig, relative: &str) -> anyhow::Result<()> {
    if relative.is_empty() {
        anyhow::bail!("Cannot delete the server root");
    }
    let path = resolve_path(config, relative, false)?;
    let metadata = fs::symlink_metadata(&path)?;
    if metadata.is_dir() {
        fs::remove_dir_all(path)?;
    } else {
        fs::remove_file(path)?;
    }
    Ok(())
}

pub fn rename(config: &ServerConfig, from: &str, to: &str) -> anyhow::Result<()> {
    let source = resolve_path(config, from, false)?;
    let destination = resolve_path(config, to, true)?;
    if destination.exists() {
        anyhow::bail!("Destination already exists");
    }
    let parent = destination
        .parent()
        .ok_or_else(|| anyhow::anyhow!("Invalid destination path"))?;
    fs::create_dir_all(parent)?;
    let root = config.directory.canonicalize()?;
    if !parent.canonicalize()?.starts_with(root) {
        anyhow::bail!("Destination escapes the server directory");
    }
    fs::rename(source, destination)?;
    Ok(())
}
