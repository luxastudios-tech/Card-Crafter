//! Single-writer lock for an open project, using an OS file lock on
//! `.cardforge/lock`. The OS releases the lock if CardForge crashes, so a
//! stale lock never blocks a project.

use crate::error::{CoreError, CoreResult, IoContext};
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub struct ProjectLock {
    file: File,
    path: PathBuf,
}

impl ProjectLock {
    pub fn acquire(project_root: &Path) -> CoreResult<Self> {
        let dir = project_root.join(".cardforge");
        std::fs::create_dir_all(&dir).at(&dir)?;
        let path = dir.join("lock");
        let mut file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(&path)
            .at(&path)?;
        match file.try_lock() {
            Ok(()) => {}
            Err(std::fs::TryLockError::WouldBlock) => {
                return Err(CoreError::Locked(project_root.into()))
            }
            Err(std::fs::TryLockError::Error(e)) => return Err(CoreError::io(&path, e)),
        }
        file.set_len(0).at(&path)?;
        let _ = writeln!(
            file,
            "pid={}\nopened={}",
            std::process::id(),
            crate::fsutil::now_iso()
        );
        let _ = file.sync_all();
        Ok(Self { file, path })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for ProjectLock {
    fn drop(&mut self) {
        let _ = self.file.unlock();
    }
}
