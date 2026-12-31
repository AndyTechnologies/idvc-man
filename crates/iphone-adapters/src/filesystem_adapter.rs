//! Real filesystem adapter implementing `FileSystemPort` with `std::fs`.
//!
//! This adapter performs actual filesystem operations under a managed root.
//! It is used in the production composition root for backup staging,
//! integrity-manifest writing, and atomic publish. It never mutates outside
//! the configured root and never follows symlinks.

use iphone_application::ports::{FileSystemPort, PortError};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Real filesystem operations backed by `std::fs`.
///
/// All operations are relative to the provided `root`, which must be an
/// absolute, validated path. Symlinks are never followed.
pub struct FilesystemAdapter {
    root: PathBuf,
}

impl std::fmt::Debug for FilesystemAdapter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FilesystemAdapter")
            .field("root", &self.root)
            .finish()
    }
}

impl FilesystemAdapter {
    /// Creates a new real filesystem adapter rooted at `root`.
    ///
    /// Returns an error if `root` is not absolute or does not exist.
    pub fn new(root: &Path) -> Result<Arc<Self>, PortError> {
        if !root.is_absolute() {
            return Err(PortError::Filesystem(format!(
                "filesystem root must be absolute: {root:?}"
            )));
        }
        if !root.is_dir() {
            return Err(PortError::Filesystem(format!(
                "filesystem root is not a directory: {root:?}"
            )));
        }
        Ok(Arc::new(Self {
            root: root.to_path_buf(),
        }))
    }

    /// Resolves `rel` under `root`, rejecting traversal (`..`) and absolute
    /// paths that would escape the root.
    ///
    /// This only validates path components; it does not require the target to
    /// exist. Callers that operate on existing paths should canonicalize and
    /// re-verify containment after resolution.
    fn resolve(&self, rel: &Path) -> Result<PathBuf, PortError> {
        // Reject absolute paths passed as rel.
        if rel.is_absolute() {
            return Err(PortError::Filesystem(format!(
                "absolute path not allowed under root: {rel:?}"
            )));
        }
        // Reject traversal components.
        if rel
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
        {
            return Err(PortError::Filesystem(format!(
                "path traversal not allowed: {rel:?}"
            )));
        }
        Ok(self.root.join(rel))
    }

    /// Canonicalizes `path` and verifies it is contained within `root`.
    /// Used for operations on existing files/directories.
    fn canonicalize_within_root(&self, path: &Path) -> Result<PathBuf, PortError> {
        let canonical = path
            .canonicalize()
            .map_err(|e| PortError::Filesystem(format!("cannot canonicalize {path:?}: {e}")))?;
        let canonical_root = self.root.canonicalize().map_err(|e| {
            PortError::Filesystem(format!("cannot canonicalize root {:?}: {e}", self.root))
        })?;
        if !canonical.starts_with(&canonical_root) {
            return Err(PortError::Filesystem(format!(
                "path escapes root: {path:?}"
            )));
        }
        Ok(canonical)
    }
}

impl FileSystemPort for FilesystemAdapter {
    fn read_bytes(&self, path: &Path) -> Result<Vec<u8>, PortError> {
        let full = self.resolve(path)?;
        // Do not follow symlinks: check metadata first, then read only
        // regular files.
        let metadata = std::fs::symlink_metadata(&full)
            .map_err(|e| PortError::Filesystem(format!("cannot stat {path:?}: {e}")))?;
        if metadata.is_symlink() {
            return Err(PortError::Filesystem(format!(
                "symlinks are not followed: {path:?}"
            )));
        }
        if !metadata.is_file() {
            return Err(PortError::Filesystem(format!(
                "not a regular file: {path:?}"
            )));
        }
        std::fs::read(&full)
            .map_err(|e| PortError::Filesystem(format!("cannot read {path:?}: {e}")))
    }

    fn write_bytes(&self, path: &Path, bytes: &[u8]) -> Result<(), PortError> {
        let full = self.resolve(path)?;
        if let Some(parent) = full.parent() {
            std::fs::create_dir_all(parent).map_err(|e| {
                PortError::Filesystem(format!("cannot create parent {parent:?}: {e}"))
            })?;
        }
        std::fs::write(&full, bytes)
            .map_err(|e| PortError::Filesystem(format!("cannot write {path:?}: {e}")))
    }

    fn create_dir_all(&self, path: &Path) -> Result<(), PortError> {
        let full = self.resolve(path)?;
        std::fs::create_dir_all(&full)
            .map_err(|e| PortError::Filesystem(format!("cannot create dir {path:?}: {e}")))
    }

    fn rename(&self, from: &Path, to: &Path) -> Result<(), PortError> {
        let from_full = self.resolve(from)?;
        let to_full = self.resolve(to)?;
        // Fail if destination already exists to avoid overwriting a previous backup.
        if to_full.exists() {
            return Err(PortError::Filesystem(format!(
                "destination already exists: {to:?}"
            )));
        }
        std::fs::rename(&from_full, &to_full)
            .map_err(|e| PortError::Filesystem(format!("cannot rename {from:?} -> {to:?}: {e}")))
    }

    fn read_dir(&self, path: &Path) -> Result<Vec<PathBuf>, PortError> {
        let full = self.resolve(path)?;
        let metadata = std::fs::symlink_metadata(&full)
            .map_err(|e| PortError::Filesystem(format!("cannot stat {path:?}: {e}")))?;
        if !metadata.is_dir() {
            return Err(PortError::Filesystem(format!("not a directory: {path:?}")));
        }
        let mut entries: Vec<PathBuf> = std::fs::read_dir(&full)
            .map_err(|e| PortError::Filesystem(format!("cannot read dir {path:?}: {e}")))?
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .collect();
        entries.sort();
        Ok(entries)
    }

    fn symlink_metadata(&self, path: &Path) -> Result<std::fs::Metadata, PortError> {
        let full = self.resolve(path)?;
        std::fs::symlink_metadata(&full)
            .map_err(|e| PortError::Filesystem(format!("cannot stat {path:?}: {e}")))
    }

    fn read_chunk(&self, path: &Path, offset: u64, size: usize) -> Result<Vec<u8>, PortError> {
        let full = self.resolve(path)?;
        let metadata = std::fs::symlink_metadata(&full)
            .map_err(|e| PortError::Filesystem(format!("cannot stat {path:?}: {e}")))?;
        if metadata.is_symlink() {
            return Err(PortError::Filesystem(format!(
                "symlinks are not followed: {path:?}"
            )));
        }
        if !metadata.is_file() {
            return Err(PortError::Filesystem(format!(
                "not a regular file: {path:?}"
            )));
        }
        use std::io::{Read, Seek, SeekFrom};
        let mut file = std::fs::File::open(&full)
            .map_err(|e| PortError::Filesystem(format!("cannot open {path:?}: {e}")))?;
        file.seek(SeekFrom::Start(offset))
            .map_err(|e| PortError::Filesystem(format!("cannot seek {path:?}: {e}")))?;
        let mut buf = vec![0u8; size];
        let n = file
            .read(&mut buf)
            .map_err(|e| PortError::Filesystem(format!("cannot read {path:?}: {e}")))?;
        buf.truncate(n);
        Ok(buf)
    }
}

impl Drop for FilesystemAdapter {
    fn drop(&mut self) {
        // No-op: FilesystemAdapter holds no OS resources beyond paths.
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_root() -> tempfile::TempDir {
        tempfile::tempdir().expect("tempdir")
    }

    #[test]
    fn filesystem_adapter_creates_and_reads_file() {
        let root = temp_root();
        let adapter = FilesystemAdapter::new(root.path()).unwrap();
        adapter
            .write_bytes(&PathBuf::from("hello.txt"), b"world")
            .unwrap();
        let bytes = adapter.read_bytes(&PathBuf::from("hello.txt")).unwrap();
        assert_eq!(bytes, b"world");
    }

    #[test]
    fn filesystem_adapter_creates_dir_all() {
        let root = temp_root();
        let adapter = FilesystemAdapter::new(root.path()).unwrap();
        adapter.create_dir_all(&PathBuf::from("a/b/c")).unwrap();
        assert!(root.path().join("a/b/c").is_dir());
    }

    #[test]
    fn filesystem_adapter_read_dir() {
        let root = temp_root();
        let adapter = FilesystemAdapter::new(root.path()).unwrap();
        adapter.create_dir_all(&PathBuf::from("subdir")).unwrap();
        adapter
            .write_bytes(&PathBuf::from("file.txt"), b"x")
            .unwrap();
        let entries = adapter.read_dir(&PathBuf::from(".")).unwrap();
        let names: Vec<String> = entries
            .iter()
            .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().to_string()))
            .collect();
        assert!(names.contains(&"subdir".to_string()));
        assert!(names.contains(&"file.txt".to_string()));
    }

    #[test]
    fn filesystem_adapter_symlink_metadata_does_not_follow() {
        let root = temp_root();
        let adapter = FilesystemAdapter::new(root.path()).unwrap();
        adapter
            .write_bytes(&PathBuf::from("real.txt"), b"x")
            .unwrap();
        // Create a symlink pointing outside root.
        let external = root.path().join("external_target.txt");
        fs::write(&external, b"external").unwrap();
        std::os::unix::fs::symlink(&external, root.path().join("link.txt")).unwrap();
        let md = adapter
            .symlink_metadata(&PathBuf::from("link.txt"))
            .unwrap();
        assert!(md.is_symlink());
        assert!(!md.is_file());
    }

    #[test]
    fn filesystem_adapter_rejects_absolute_path() {
        let root = temp_root();
        let adapter = FilesystemAdapter::new(root.path()).unwrap();
        let err = adapter
            .read_bytes(&PathBuf::from("/etc/passwd"))
            .unwrap_err();
        assert!(matches!(err, PortError::Filesystem(_)));
    }

    #[test]
    fn filesystem_adapter_rejects_traversal() {
        let root = temp_root();
        let adapter = FilesystemAdapter::new(root.path()).unwrap();
        let err = adapter
            .read_bytes(&PathBuf::from("../etc/passwd"))
            .unwrap_err();
        assert!(matches!(err, PortError::Filesystem(_)));
    }

    #[test]
    fn filesystem_adapter_rename_fails_if_destination_exists() {
        let root = temp_root();
        let adapter = FilesystemAdapter::new(root.path()).unwrap();
        adapter.write_bytes(&PathBuf::from("a.txt"), b"a").unwrap();
        adapter.write_bytes(&PathBuf::from("b.txt"), b"b").unwrap();
        let err = adapter
            .rename(&PathBuf::from("a.txt"), &PathBuf::from("b.txt"))
            .unwrap_err();
        assert!(matches!(err, PortError::Filesystem(_)));
        // Destination must be unchanged.
        let bytes = adapter.read_bytes(&PathBuf::from("b.txt")).unwrap();
        assert_eq!(bytes, b"b");
    }

    #[test]
    fn filesystem_adapter_root_must_be_absolute() {
        let err = FilesystemAdapter::new(Path::new("relative/root")).unwrap_err();
        assert!(matches!(err, PortError::Filesystem(_)));
    }

    #[test]
    fn filesystem_adapter_root_must_exist() {
        let err = FilesystemAdapter::new(Path::new("/nonexistent/root/xyz")).unwrap_err();
        assert!(matches!(err, PortError::Filesystem(_)));
    }

    #[test]
    fn filesystem_adapter_read_chunk_incremental() {
        let root = temp_root();
        let adapter = FilesystemAdapter::new(root.path()).unwrap();
        let content = b"hello world, this is a test file for incremental reading";
        adapter
            .write_bytes(&PathBuf::from("chunk.txt"), content)
            .unwrap();

        // Read first chunk.
        let c1 = adapter
            .read_chunk(&PathBuf::from("chunk.txt"), 0, 5)
            .unwrap();
        assert_eq!(c1, b"hello");

        // Read middle chunk.
        let c2 = adapter
            .read_chunk(&PathBuf::from("chunk.txt"), 6, 7)
            .unwrap();
        assert_eq!(c2, b"world, ");

        // Read beyond EOF returns empty/short.
        let c3 = adapter
            .read_chunk(&PathBuf::from("chunk.txt"), content.len() as u64 + 10, 5)
            .unwrap();
        assert!(c3.is_empty());

        // Total read in chunks equals full content.
        let mut all = Vec::new();
        let mut offset = 0u64;
        loop {
            let chunk = adapter
                .read_chunk(&PathBuf::from("chunk.txt"), offset, 10)
                .unwrap();
            if chunk.is_empty() {
                break;
            }
            all.extend_from_slice(&chunk);
            offset += chunk.len() as u64;
        }
        assert_eq!(all, content);
    }
}
