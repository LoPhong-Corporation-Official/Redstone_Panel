use crate::{files, server::ServerConfig};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};
use walkdir::WalkDir;
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupInfo {
    pub name: String,
    pub size_bytes: u64,
    pub sha256: String,
    pub modified: Option<u64>,
}

fn backup_dir(config: &ServerConfig) -> PathBuf {
    config.directory.join("backups")
}

fn safe_name(name: &str) -> anyhow::Result<&str> {
    let path = Path::new(name);
    if path.components().count() != 1
        || path.file_name().and_then(|n| n.to_str()) != Some(name)
        || !name.ends_with(".zip")
    {
        anyhow::bail!("Invalid backup filename");
    }
    Ok(name)
}

fn digest_file(path: &Path) -> anyhow::Result<String> {
    let mut file = File::open(path)?;
    let mut hash = Sha256::new();
    let mut buffer = [0u8; 65536];
    loop {
        let count = file.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        hash.update(&buffer[..count]);
    }
    Ok(format!("{:x}", hash.finalize()))
}

pub fn list(config: &ServerConfig) -> anyhow::Result<Vec<BackupInfo>> {
    let dir = backup_dir(config);
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut result = Vec::new();
    for item in fs::read_dir(dir)? {
        let item = item?;
        let path = item.path();
        if path.extension().and_then(|s| s.to_str()) != Some("zip") || !path.is_file() {
            continue;
        }
        let meta = item.metadata()?;
        result.push(BackupInfo {
            name: item.file_name().to_string_lossy().to_string(),
            size_bytes: meta.len(),
            sha256: digest_file(&path)?,
            modified: meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs()),
        });
    }
    result.sort_by(|a, b| b.name.cmp(&a.name));
    Ok(result)
}

pub fn create(config: &ServerConfig) -> anyhow::Result<BackupInfo> {
    let root = config.directory.canonicalize()?;
    let world_names = ["world", "world_nether", "world_the_end"];
    let worlds: Vec<_> = world_names
        .iter()
        .map(|name| root.join(name))
        .filter(|path| path.is_dir())
        .collect();
    if worlds.is_empty() {
        anyhow::bail!("No world directory exists yet");
    }
    let dir = backup_dir(config);
    fs::create_dir_all(&dir)?;
    let stamp = chrono::Local::now().format("%Y-%m-%d_%H-%M-%S");
    let name = format!("backup-{stamp}.zip");
    let final_path = dir.join(&name);
    let temp_path = dir.join(format!("{name}.part"));
    let file = File::create(&temp_path)?;
    let mut archive = ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for world in worlds {
        for item in WalkDir::new(&world).follow_links(false) {
            let item = item?;
            if !item.file_type().is_file() {
                continue;
            }
            let relative = item.path().strip_prefix(&root)?;
            let archive_name = relative.to_string_lossy().replace('\\', "/");
            archive.start_file(archive_name, options)?;
            let mut source = File::open(item.path())?;
            std::io::copy(&mut source, &mut archive)?;
        }
    }
    let properties = root.join("server.properties");
    if properties.is_file() {
        archive.start_file("server.properties", options)?;
        std::io::copy(&mut File::open(properties)?, &mut archive)?;
    }
    let file = archive.finish()?;
    file.sync_all()?;
    fs::rename(&temp_path, &final_path)?;
    let mut backups = list(config)?;
    for old in backups.drain(config.backup_retention.max(1)..) {
        let _ = fs::remove_file(dir.join(old.name));
    }
    let metadata = fs::metadata(&final_path)?;
    Ok(BackupInfo {
        name,
        size_bytes: metadata.len(),
        sha256: digest_file(&final_path)?,
        modified: Some(chrono::Utc::now().timestamp() as u64),
    })
}

pub fn delete(config: &ServerConfig, name: &str) -> anyhow::Result<()> {
    let name = safe_name(name)?;
    let path = backup_dir(config).join(name);
    if !path.is_file() {
        anyhow::bail!("Backup does not exist");
    }
    fs::remove_file(path)?;
    Ok(())
}

pub fn restore(config: &ServerConfig, name: &str) -> anyhow::Result<Option<String>> {
    let name = safe_name(name)?;
    let root = config.directory.canonicalize()?;
    let path = backup_dir(config).join(name);
    let file = File::open(path)?;
    let mut archive = ZipArchive::new(file)?;

    for index in 0..archive.len() {
        let entry = archive.by_index(index)?;
        let Some(relative) = entry.enclosed_name() else {
            anyhow::bail!("Backup contains an unsafe path");
        };
        if relative.components().any(|c| {
            matches!(
                c,
                std::path::Component::ParentDir
                    | std::path::Component::RootDir
                    | std::path::Component::Prefix(_)
            )
        }) {
            anyhow::bail!("Backup contains an unsafe path");
        }
        if entry
            .unix_mode()
            .map(|mode| mode & 0o170000 == 0o120000)
            .unwrap_or(false)
        {
            anyhow::bail!("Backup contains a symbolic link");
        }
    }

    let backup_root = backup_dir(config);
    let safety = backup_root.join(format!(
        "pre-restore-{}",
        chrono::Local::now().format("%Y-%m-%d_%H-%M-%S")
    ));
    let mut moved = false;
    for world in ["world", "world_nether", "world_the_end"] {
        let existing = root.join(world);
        if existing.is_dir() {
            fs::create_dir_all(&safety)?;
            fs::rename(existing, safety.join(world))?;
            moved = true;
        }
    }
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index)?;
        if entry.is_dir() {
            continue;
        }
        let relative = entry
            .enclosed_name()
            .ok_or_else(|| anyhow::anyhow!("Backup contains an unsafe path"))?;
        let relative = relative.to_string_lossy();
        let destination = files::resolve_path(config, &relative, true)?;
        let parent = destination
            .parent()
            .ok_or_else(|| anyhow::anyhow!("Invalid archive destination"))?;
        fs::create_dir_all(parent)?;
        if !parent.canonicalize()?.starts_with(&root) {
            anyhow::bail!("Backup destination escapes server root");
        }
        let mut output = tempfile::NamedTempFile::new_in(parent)?;
        std::io::copy(&mut entry, &mut output)?;
        output.as_file().sync_all()?;
        output.persist(&destination)?;
    }
    Ok(if moved {
        Some(safety.to_string_lossy().to_string())
    } else {
        None
    })
}
