//! Database copies: automatic ones before migrations, manual ones on demand.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use chrono::Local;

use super::Store;
use crate::error::conflict;

/// Automatic pre-migration copies kept; older ones are deleted.
/// Manual backups are never deleted.
pub const KEEP_AUTOMATIC: usize = 10;

const AUTOMATIC_PREFIX: &str = "pre-migration-";

/// What happened to the schema when the database was opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Upgrade {
    pub from: usize,
    pub to: usize,
    /// Copy of the database as it was before migrating.
    pub backup: PathBuf,
}

/// `<data dir>/backups`, next to the database file.
pub fn backup_dir(database: &Path) -> PathBuf {
    database
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("backups")
}

fn timestamp() -> String {
    Local::now().format("%Y-%m-%d_%H%M%S").to_string()
}

/// Default name for a manual backup.
pub fn manual_backup_path(database: &Path) -> PathBuf {
    backup_dir(database).join(format!("data-{}.db", timestamp()))
}

pub(super) fn automatic_backup_path(database: &Path, from: usize, to: usize) -> PathBuf {
    backup_dir(database).join(format!(
        "{AUTOMATIC_PREFIX}v{from}-to-v{to}-{}.db",
        timestamp()
    ))
}

impl Store {
    /// Writes a consistent copy of the database to `dest` (a new file).
    ///
    /// Uses `VACUUM INTO`, which is safe while the server or another CLI
    /// process is using the database.
    pub fn backup_to(&self, dest: &Path) -> Result<()> {
        if dest.exists() {
            return Err(conflict(format!("{} already exists", dest.display())));
        }
        if let Some(parent) = dest.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)
                .with_context(|| format!("cannot create {}", parent.display()))?;
        }
        let target = dest
            .to_str()
            .with_context(|| format!("unsupported path {}", dest.display()))?;
        self.conn
            .execute("VACUUM INTO ?1", [target])
            .with_context(|| format!("cannot back up the database to {}", dest.display()))?;
        Ok(())
    }
}

/// Deletes the oldest automatic backups beyond [`KEEP_AUTOMATIC`].
pub(super) fn prune_automatic(dir: &Path) -> Result<()> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Ok(());
    };
    let mut automatic: Vec<PathBuf> = entries
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| {
            path.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(AUTOMATIC_PREFIX) && n.ends_with(".db"))
        })
        .collect();
    // Names embed a sortable timestamp; sort by modification time to be safe.
    automatic.sort_by_key(|path| fs::metadata(path).and_then(|m| m.modified()).ok());
    let excess = automatic.len().saturating_sub(KEEP_AUTOMATIC);
    for old in &automatic[..excess] {
        fs::remove_file(old).with_context(|| format!("cannot delete {}", old.display()))?;
    }
    Ok(())
}
