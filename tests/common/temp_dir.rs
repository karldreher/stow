//! Scratch directories for tests that touch the filesystem.

use std::fs;
use std::path::PathBuf;

/// A fresh directory path under the system temp directory. `name` must be
/// unique within a test file; the process id keeps files apart.
pub fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("stow-test-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    dir
}
