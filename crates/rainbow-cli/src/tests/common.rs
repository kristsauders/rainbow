//! common area tests, moved verbatim from the inline module in
//! main.rs (G19 step 1).
use super::*;

pub fn tmp_db(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!(
        "rainbow-{name}-{}-{}.sqlite3",
        std::process::id(),
        now()
    ))
}

/// A temp SQLite path that removes its database and the sidecar files SQLite
/// and `migrate` leave next to it (`-wal`, `-shm`, `.pre-migration`) on drop,
/// so a test run never accumulates temp DBs in /tmp. Panic-safe: the files go
/// away even when the test panics, which a trailing `remove_file` is not.
/// Declare it before any `Connection::open` so the connection closes first.
pub struct TempDb(std::path::PathBuf);

impl TempDb {
    pub fn new(name: &str) -> Self {
        Self(tmp_db(name))
    }

    pub fn path(&self) -> &std::path::Path {
        &self.0
    }
}

impl Drop for TempDb {
    fn drop(&mut self) {
        for suffix in ["", ".pre-migration", "-wal", "-shm", "-journal"] {
            let mut file = self.0.as_os_str().to_os_string();
            file.push(suffix);
            let _ = std::fs::remove_file(file);
        }
    }
}
