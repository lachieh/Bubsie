//! One lock inode for the lifetime of a store. Never lock the replaced file.
use std::{
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
};

pub struct Store {
    directory: PathBuf,
    _lock: File,
}

impl Store {
    pub fn lock(directory: &Path) -> io::Result<Self> {
        fs::create_dir_all(directory)?;
        let lock = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(directory.join("queue.lock"))?;
        lock.lock()?;
        Ok(Self {
            directory: directory.to_owned(),
            _lock: lock,
        })
    }

    pub fn read(&self) -> io::Result<Option<Vec<u8>>> {
        match fs::read(self.directory.join("queue.json")) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    pub fn commit(&self, bytes: &[u8]) -> io::Result<()> {
        self.replace(bytes, || Ok(()))
    }

    fn replace(
        &self,
        bytes: &[u8],
        before_rename: impl FnOnce() -> io::Result<()>,
    ) -> io::Result<()> {
        let temp = self.directory.join("queue.tmp");
        let mut options = File::options();
        options.create(true).write(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        before_rename()?;
        fs::rename(temp, self.directory.join("queue.json"))?;
        File::open(&self.directory)?.sync_all()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn crash_writer() {
        let Some(path) = std::env::var_os("OFFLINE_CRASH_DIR") else {
            return;
        };
        let store = Store::lock(Path::new(&path)).unwrap();
        store
            .replace(b"uncommitted", || std::process::exit(77))
            .unwrap();
    }

    #[test]
    fn restart_after_fsync_before_rename_recovers_previous_commit() {
        let dir = tempfile::tempdir().unwrap();
        Store::lock(dir.path()).unwrap().commit(b"durable").unwrap();
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "store::tests::crash_writer"])
            .env("OFFLINE_CRASH_DIR", dir.path())
            .status()
            .unwrap();
        assert_eq!(status.code(), Some(77));
        let store = Store::lock(dir.path()).unwrap();
        assert_eq!(store.read().unwrap().unwrap(), b"durable");
        store.commit(b"retry").unwrap();
        assert_eq!(store.read().unwrap().unwrap(), b"retry");
    }
}
