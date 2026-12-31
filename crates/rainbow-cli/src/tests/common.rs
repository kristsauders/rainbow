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
