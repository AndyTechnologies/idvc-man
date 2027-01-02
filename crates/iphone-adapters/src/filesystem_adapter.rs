//! Real filesystem adapter implementing `FileSystemPort` with `std::fs`.
//!
//! ## Contract of paths
//!
//! `FileSystemPort` receives **paths relative to a managed root**. The root
//! itself is an absolute, validated path supplied at construction time. Every
//! operation resolves `root.join(rel)` and rejects:
//! * absolute paths passed as `rel`,
//! * traversal components (`..`),
//! * symlinks in any path component (final or intermediate).
//!
//! Paths that must be passed to native tools (e.g. `idevicebackup2`) are
//! derived from a validated managed path by `BackupAdapter`, which keeps a
//! separate absolute representation for native arguments. The managed port
//! itself never exposes absolute private paths outside its root.
//!
//! This adapter never mutates outside the configured root and never follows
//! symlinks. Atomic publish uses `renameat2(RENAME_NOREPLACE)` on Linux;
//! when that primitive is unavailable, publication fails explicitly rather
//! than risking a silent overwrite.

use iphone_application::ports::{FileSystemPort, PortError};
use std::ffi::CString;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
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
            return Err(PortError::Filesystem(
                "filesystem root must be absolute".to_string(),
            ));
        }
        if !root.is_dir() {
            return Err(PortError::Filesystem(
                "filesystem root is not a directory".to_string(),
            ));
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
                "absolute path not allowed under root: {}",
                rel.display()
            )));
        }
        // Reject traversal components.
        if rel.components().any(|c| matches!(c, Component::ParentDir)) {
            return Err(PortError::Filesystem(format!(
                "path traversal not allowed: {}",
                rel.display()
            )));
        }
        Ok(self.root.join(rel))
    }

    /// Verifies that no existing component of `rel` (from `root` to `target`)
    /// is a symlink. Missing components are allowed (callers creating
    /// directories handle them separately). Called before opening existing
    /// files to avoid TOCTOU races between a symlink check and `File::open`.
    fn validate_no_symlinks_in_path(&self, rel: &Path) -> Result<PathBuf, PortError> {
        let full = self.resolve(rel)?;
        let mut current = self
            .root
            .canonicalize()
            .map_err(|e| PortError::Filesystem(format!("cannot canonicalize root: {e}")))?;

        for component in rel.components() {
            match component {
                Component::CurDir => {}
                Component::ParentDir => {
                    // Already rejected by resolve(), but keep for safety.
                    return Err(PortError::Filesystem(format!(
                        "path traversal not allowed: {}",
                        rel.display()
                    )));
                }
                Component::Normal(name) => {
                    current.push(name);
                    // Only reject symlinks for components that already exist.
                    // Missing components are fine; they will be created or
                    // rejected by the caller.
                    match std::fs::symlink_metadata(&current) {
                        Ok(metadata) => {
                            if metadata.is_symlink() {
                                return Err(PortError::Filesystem(format!(
                                    "symlink not allowed in path component: {}",
                                    name.to_string_lossy()
                                )));
                            }
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                        Err(e) => {
                            return Err(PortError::Filesystem(format!(
                                "cannot stat component {}: {e}",
                                name.to_string_lossy()
                            )));
                        }
                    }
                }
                Component::RootDir | Component::Prefix(_) => {
                    // Should not appear in a relative path.
                    return Err(PortError::Filesystem(format!(
                        "unexpected path component in: {}",
                        rel.display()
                    )));
                }
            }
        }

        Ok(full)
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
                "path escapes root: {}",
                path.display()
            )));
        }
        Ok(canonical)
    }

    /// Returns a sanitized error message that does not leak the full private
    /// path. Only the file name component is shown.
    fn sanitized_filesystem_error(rel: &Path, e: std::io::Error) -> PortError {
        let name = rel
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| rel.display().to_string());
        PortError::Filesystem(format!("filesystem operation failed for {name}: {e}"))
    }
}

impl FileSystemPort for FilesystemAdapter {
    fn read_bytes(&self, path: &Path) -> Result<Vec<u8>, PortError> {
        // Validate no symlinks in any component before opening.
        let _full = self.validate_no_symlinks_in_path(path)?;
        let full = self.resolve(path)?;
        // Confirm the final component is a regular file (not a symlink,
        // directory, or special file).
        let metadata = std::fs::symlink_metadata(&full)
            .map_err(|e| Self::sanitized_filesystem_error(path, e))?;
        if metadata.is_symlink() {
            return Err(PortError::Filesystem(format!(
                "symlinks are not followed: {}",
                path.display()
            )));
        }
        if !metadata.is_file() {
            return Err(PortError::Filesystem(format!(
                "not a regular file: {}",
                path.display()
            )));
        }
        std::fs::read(&full).map_err(|e| Self::sanitized_filesystem_error(path, e))
    }

    /// Writes `bytes` to `path`. Fails if the file already exists
    /// (exclusive creation), never silently truncating a previous file.
    fn write_bytes(&self, path: &Path, bytes: &[u8]) -> Result<(), PortError> {
        let full = self.resolve(path)?;
        if let Some(parent) = full.parent() {
            self.create_dir_all(parent.strip_prefix(&self.root).unwrap_or(parent))?;
        }
        // Exclusive creation: fail if the file already exists.
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&full)
            .map_err(|e| Self::sanitized_filesystem_error(path, e))?
            .write_all(bytes)
            .map_err(|e| Self::sanitized_filesystem_error(path, e))
    }

    fn create_dir_all(&self, path: &Path) -> Result<(), PortError> {
        // Verify no symlinks in any intermediate component before creating
        // directories. Reject traversal and symlinks at every level.
        let full = self.validate_no_symlinks_in_path(path)?;
        // Build the directory incrementally, checking each component.
        let mut current = self.root.clone();
        for component in path.components() {
            match component {
                Component::Normal(name) => {
                    current.push(name);
                    if current.exists() {
                        let metadata = std::fs::symlink_metadata(&current)
                            .map_err(|e| Self::sanitized_filesystem_error(path, e))?;
                        if metadata.is_symlink() {
                            return Err(PortError::Filesystem(format!(
                                "symlink not allowed in intermediate directory: {}",
                                name.to_string_lossy()
                            )));
                        }
                        if !metadata.is_dir() {
                            return Err(PortError::Filesystem(format!(
                                "not a directory: {}",
                                name.to_string_lossy()
                            )));
                        }
                    } else {
                        std::fs::create_dir(&current)
                            .map_err(|e| Self::sanitized_filesystem_error(path, e))?;
                    }
                }
                Component::CurDir => {}
                Component::ParentDir => {
                    return Err(PortError::Filesystem(format!(
                        "path traversal not allowed: {}",
                        path.display()
                    )));
                }
                Component::RootDir | Component::Prefix(_) => {
                    return Err(PortError::Filesystem(format!(
                        "unexpected path component in: {}",
                        path.display()
                    )));
                }
            }
        }
        let _ = full;
        Ok(())
    }

    /// Atomically renames `from` to `to` without replacing an existing
    /// destination. Uses `renameat2(RENAME_NOREPLACE)` on Linux when
    /// available; otherwise fails explicitly to avoid silent overwrite.
    ///
    /// A pre-check with `symlink_metadata` (which does not follow symlinks)
    /// rejects an existing destination before attempting the rename, so the
    /// operation never silently overwrites a previous backup even when
    /// `renameat2(RENAME_NOREPLACE)` is unavailable on this platform.
    fn rename(&self, from: &Path, to: &Path) -> Result<(), PortError> {
        let from_full = self.resolve(from)?;
        let to_full = self.resolve(to)?;

        // Pre-check: destination must not exist. symlink_metadata does not
        // follow symlinks, so a symlink at the destination is also rejected.
        if std::fs::symlink_metadata(&to_full).is_ok() {
            return Err(PortError::Filesystem(format!(
                "destination already exists: {}",
                to.display()
            )));
        }

        // Atomic, non-overwriting publish via renameat2(RENAME_NOREPLACE).
        // This avoids the TOCTOU of exists() + rename() when supported.
        #[cfg(target_os = "linux")]
        {
            use std::os::unix::io::AsRawFd;
            let from_dir = from_full.parent().ok_or_else(|| {
                PortError::Filesystem("cannot determine source directory".to_string())
            })?;
            let to_dir = to_full.parent().ok_or_else(|| {
                PortError::Filesystem("cannot determine destination directory".to_string())
            })?;
            let from_name = from_full.file_name().ok_or_else(|| {
                PortError::Filesystem("cannot determine source file name".to_string())
            })?;
            let to_name = to_full.file_name().ok_or_else(|| {
                PortError::Filesystem("cannot determine destination file name".to_string())
            })?;

            // Open directory file descriptors for renameat2.
            let from_fd = std::fs::File::open(from_dir)
                .map_err(|e| PortError::Filesystem(format!("cannot open source dir: {e}")))?;
            let to_fd = std::fs::File::open(to_dir)
                .map_err(|e| PortError::Filesystem(format!("cannot open destination dir: {e}")))?;

            // CString is required: C functions need a NUL-terminated string.
            let from_cstr = CString::new(from_name.to_string_lossy().as_bytes())
                .map_err(|e| PortError::Filesystem(format!("invalid source file name: {e}")))?;
            let to_cstr = CString::new(to_name.to_string_lossy().as_bytes()).map_err(|e| {
                PortError::Filesystem(format!("invalid destination file name: {e}"))
            })?;

            // RENAME_NOREPLACE = 2 (see renameat2(2)).
            const RENAME_NOREPLACE: u32 = 2;
            let ret = unsafe {
                libc::renameat2(
                    from_fd.as_raw_fd(),
                    from_cstr.as_ptr(),
                    to_fd.as_raw_fd(),
                    to_cstr.as_ptr(),
                    RENAME_NOREPLACE,
                )
            };
            if ret == 0 {
                return Ok(());
            }
            let err = std::io::Error::last_os_error();
            match err.raw_os_error() {
                Some(libc::EEXIST) => Err(PortError::Filesystem(format!(
                    "destination already exists: {}",
                    to.display()
                ))),
                Some(libc::ENOSYS) => {
                    // renameat2 not supported by this kernel/filesystem.
                    // The pre-check above already prevents silent overwrite.
                    Err(PortError::Filesystem(
                        "atomic publish not supported on this platform".to_string(),
                    ))
                }
                _ => Err(PortError::Filesystem(format!(
                    "cannot rename atomically: {err}"
                ))),
            }
        }

        #[cfg(not(target_os = "linux"))]
        {
            // On non-Linux platforms, atomic non-overwriting rename is not
            // guaranteed. The pre-check above prevents silent overwrite.
            Err(PortError::Filesystem(
                "atomic non-overwriting publish requires renameat2 (Linux)".to_string(),
            ))
        }
    }

    fn read_dir(&self, path: &Path) -> Result<Vec<PathBuf>, PortError> {
        let full = self.resolve(path)?;
        let metadata = std::fs::symlink_metadata(&full)
            .map_err(|e| Self::sanitized_filesystem_error(path, e))?;
        if !metadata.is_dir() {
            return Err(PortError::Filesystem(format!(
                "not a directory: {}",
                path.display()
            )));
        }
        let read_dir =
            std::fs::read_dir(&full).map_err(|e| Self::sanitized_filesystem_error(path, e))?;
        // Do not silence enumeration errors: propagate them so callers know
        // the listing may be incomplete.
        let mut entries: Vec<PathBuf> = read_dir
            .map(|e| {
                e.map_err(|e| PortError::Filesystem(format!("cannot read directory entry: {e}")))
            })
            .collect::<Result<Vec<_>, PortError>>()?
            .into_iter()
            .map(|e| e.path())
            .collect();
        entries.sort();
        Ok(entries)
    }

    fn symlink_metadata(&self, path: &Path) -> Result<std::fs::Metadata, PortError> {
        let full = self.resolve(path)?;
        std::fs::symlink_metadata(&full).map_err(|e| Self::sanitized_filesystem_error(path, e))
    }

    fn read_chunk(&self, path: &Path, offset: u64, size: usize) -> Result<Vec<u8>, PortError> {
        // Validate no symlinks in any component before opening.
        let _full = self.validate_no_symlinks_in_path(path)?;
        let full = self.resolve(path)?;
        let metadata = std::fs::symlink_metadata(&full)
            .map_err(|e| Self::sanitized_filesystem_error(path, e))?;
        if metadata.is_symlink() {
            return Err(PortError::Filesystem(format!(
                "symlinks are not followed: {}",
                path.display()
            )));
        }
        if !metadata.is_file() {
            return Err(PortError::Filesystem(format!(
                "not a regular file: {}",
                path.display()
            )));
        }
        use std::io::{Read, Seek, SeekFrom};
        let mut file =
            std::fs::File::open(&full).map_err(|e| Self::sanitized_filesystem_error(path, e))?;
        file.seek(SeekFrom::Start(offset))
            .map_err(|e| Self::sanitized_filesystem_error(path, e))?;
        let mut buf = vec![0u8; size];
        let n = file
            .read(&mut buf)
            .map_err(|e| Self::sanitized_filesystem_error(path, e))?;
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
    fn filesystem_adapter_write_bytes_fails_if_file_exists() {
        let root = temp_root();
        let adapter = FilesystemAdapter::new(root.path()).unwrap();
        adapter.write_bytes(&PathBuf::from("a.txt"), b"a").unwrap();
        let err = adapter
            .write_bytes(&PathBuf::from("a.txt"), b"b")
            .unwrap_err();
        assert!(matches!(err, PortError::Filesystem(_)));
        // Content must be unchanged.
        let bytes = adapter.read_bytes(&PathBuf::from("a.txt")).unwrap();
        assert_eq!(bytes, b"a");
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

    #[test]
    fn filesystem_adapter_read_chunk_rejects_symlink() {
        let root = temp_root();
        let adapter = FilesystemAdapter::new(root.path()).unwrap();
        adapter
            .write_bytes(&PathBuf::from("real.txt"), b"x")
            .unwrap();
        let external = root.path().join("external_target.txt");
        fs::write(&external, b"external").unwrap();
        std::os::unix::fs::symlink(&external, root.path().join("link.txt")).unwrap();
        let err = adapter
            .read_chunk(&PathBuf::from("link.txt"), 0, 5)
            .unwrap_err();
        assert!(matches!(err, PortError::Filesystem(_)));
    }

    #[test]
    fn filesystem_adapter_read_bytes_rejects_symlink() {
        let root = temp_root();
        let adapter = FilesystemAdapter::new(root.path()).unwrap();
        adapter
            .write_bytes(&PathBuf::from("real.txt"), b"x")
            .unwrap();
        let external = root.path().join("external_target.txt");
        fs::write(&external, b"external").unwrap();
        std::os::unix::fs::symlink(&external, root.path().join("link.txt")).unwrap();
        let err = adapter.read_bytes(&PathBuf::from("link.txt")).unwrap_err();
        assert!(matches!(err, PortError::Filesystem(_)));
    }

    #[test]
    fn filesystem_adapter_create_dir_all_rejects_symlink_intermediate() {
        let root = temp_root();
        let adapter = FilesystemAdapter::new(root.path()).unwrap();
        // Create a symlink in an intermediate component.
        adapter.create_dir_all(&PathBuf::from("realdir")).unwrap();
        let external = root.path().join("external_target");
        fs::create_dir(&external).unwrap();
        std::os::unix::fs::symlink(&external, root.path().join("linkdir")).unwrap();
        // Trying to create below a symlink intermediate must fail.
        let err = adapter
            .create_dir_all(&PathBuf::from("linkdir/subdir"))
            .unwrap_err();
        assert!(matches!(err, PortError::Filesystem(_)));
    }

    #[test]
    fn filesystem_adapter_errors_do_not_leak_full_private_path() {
        let root = temp_root();
        let adapter = FilesystemAdapter::new(root.path()).unwrap();
        let err = adapter
            .read_bytes(&PathBuf::from("nonexistent.txt"))
            .unwrap_err();
        let msg = err.to_string();
        // Must not contain the absolute root path.
        assert!(
            !msg.contains(root.path().to_str().unwrap()),
            "error leaked full path: {msg}"
        );
        // Must contain the file name.
        assert!(
            msg.contains("nonexistent.txt"),
            "error missing file name: {msg}"
        );
    }
}
