//! A folder in the system's temporary folder, removed when it is dropped.

#![allow(dead_code, reason = "each test file uses some of these")]

use std::fs;
use std::path::{Path, PathBuf};

/// A path in the temporary folder, whose folder is removed when it is dropped.
pub struct TemporaryFolder(pub PathBuf);

impl TemporaryFolder {
    /// A path named after `test`, with nothing there yet.
    pub fn new(test: &str) -> Self {
        let name = format!("chronoloom-parquet-{test}-{}", std::process::id());
        let path = std::env::temp_dir().join(name);
        let _ = fs::remove_dir_all(&path);
        Self(path)
    }

    pub fn join(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    /// The names in the folder, sorted.
    pub fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(&self.0)
            .expect("the folder is listed")
            .map(|entry| entry.expect("the entry is read").file_name())
            .map(|name| name.into_string().expect("the name is text"))
            .collect();
        names.sort();
        names
    }
}

impl AsRef<Path> for TemporaryFolder {
    fn as_ref(&self) -> &Path {
        &self.0
    }
}

impl Drop for TemporaryFolder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
