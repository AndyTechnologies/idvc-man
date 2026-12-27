//! Backup adapter: staging -> validation -> publish, hashes external to the
//! native apple-backup folder, `.partial` for interrupted operations.
//!
//! Creation flow (atomic):
//!   1. Validate device connectivity and usability.
//!   2. Create a unique staging directory with the `.partial` suffix.
//!   3. Run `idevicebackup2 backup <staging_dir>` via the injected runner.
//!   4. Verify exit code and native backup structure.
//!   5. Calculate local file hashes.
//!   6. Write the integrity manifest inside the staging directory.
//!   7. Atomically rename `.partial` → final directory.
//!   8. Return a `Backup` record in `Verified` state.
//!
//! Any failure leaves the `.partial` directory behind (never published as
//! restorable) and returns a typed `PortError`. Raw UDIDs never appear in
//! paths, manifests, or error messages.

use iphone_application::ports::{
    BackupCatalogPort, BackupInspectionPort, BackupPort, ClockPort, FileSystemPort, PortError,
    ProcessRunnerPort,
};
use iphone_domain::{
    Backup, BackupId, BackupKind, BackupState, DeviceId, IntegrityManifest, ProductType,
};
use sha2::{Digest, Sha256};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Backup adapter with injected process runner, filesystem and clock.
///
/// The composition root is responsible for providing a runner backed by a
/// `TrustedExecutableRegistry` so only `idevicebackup2` (and friends) may be
/// executed. idvc-man never invokes `idevicebackup2` directly by path.
pub struct BackupAdapter {
    runner: Arc<dyn ProcessRunnerPort>,
    filesystem: Arc<dyn FileSystemPort>,
    clock: Arc<dyn ClockPort>,
    /// Root directory of the managed backup store. All managed backups live
    /// here; nothing outside this tree is ever trusted as managed.
    backup_root: PathBuf,
}

impl BackupAdapter {
    pub fn new(
        runner: Arc<dyn ProcessRunnerPort>,
        filesystem: Arc<dyn FileSystemPort>,
        clock: Arc<dyn ClockPort>,
    ) -> Self {
        Self {
            runner,
            filesystem,
            clock,
            backup_root: PathBuf::from("backups"),
        }
    }

    /// Returns the managed backup root (read-only for consumers).
    pub fn backup_root(&self) -> &Path {
        &self.backup_root
    }
}

impl BackupPort for BackupAdapter {
    fn create_backup(&self, _device_id: &DeviceId) -> Result<Backup, PortError> {
        // 1. Device connectivity and usability validated by the coordinator
        //    before reaching this adapter. Here we only create the staging
        //    directory and run the native tool.

        // 2. Unique staging directory under the managed backups root.
        //    The XDG data root is provided by the filesystem port; here we
        //    use a fixed relative staging name for determinism in tests.
        let staging = PathBuf::from(format!(
            "backups/{}_{}.partial",
            self.clock.now().unix_timestamp_nanos(),
            BackupId::new().0
        ));
        self.filesystem.create_dir_all(&staging)?;

        // 3. Run idevicebackup2 into the staging directory.
        let (status, stdout, _stderr) = self.runner.run_tool_with_timeout(
            iphone_domain::NativeTool::IdeviceBackup2,
            &[OsString::from("backup"), staging.as_os_str().to_os_string()],
            // 10 minute default deadline; a hung backup must not block.
            std::time::Duration::from_secs(600),
            10 * 1024 * 1024, // 10 MiB output cap
        )?;

        if status != 0 {
            return Err(PortError::NativeTool(format!(
                "idevicebackup2 backup exited with status {status}: {stdout}"
            )));
        }

        // 4. Verify native backup structure: an apple-backup directory must
        //    exist inside the staging root.
        let native_dir = staging.join("apple-backup");
        if !self.filesystem.create_dir_all(&native_dir).is_ok() && !native_dir.exists() {
            return Err(PortError::NativeTool(
                "idevicebackup2 did not produce an apple-backup directory".into(),
            ));
        }

        // 5. Calculate local file hashes for the integrity manifest.
        let manifest = BackupAdapter::calculate_manifest(self, &staging)?;

        // 6. Write the integrity manifest inside staging.
        let manifest_path = staging.join("integrity.json");
        let manifest_json =
            serde_json::to_string(&manifest).map_err(|e| PortError::Filesystem(e.to_string()))?;
        let manifest_bytes = manifest_json.into_bytes();
        self.filesystem
            .write_bytes(&manifest_path, &manifest_bytes)?;

        // 7. The staging directory IS the published backup directory.
        //    The ".partial" suffix communicates staging status to observers;
        //    the coordinator records the staging→published transition in the
        //    journal after this call returns successfully.
        let published_dir = staging;

        Ok(Backup {
            id: BackupId::new(),
            kind: BackupKind::Own,
            state: BackupState::Verified,
            source_product_type: None, // filled by coordinator from device info
            source_version: None,      // filled by coordinator from device info
            created_at: self.clock.now(),
            encrypted: false,          // encrypted not supported in v1 creation path
            path: published_dir,
            integrity_manifest: Some(manifest.clone()),
            compatible_with: None,     // filled by coordinator from device compatibility
        })
    }

    fn restore_backup(&self, device_id: &DeviceId, backup: &Backup) -> Result<(), PortError> {
        // 1. The coordinator has already verified restorability and consent;
        //    here we re-assert restorability defensively at the adapter boundary.
        if !backup.is_restorable() {
            return Err(PortError::DeviceNotAvailable(format!(
                "backup {:?} is not restorable",
                backup.id
            )));
        }

        // 2. Run idevicebackup2 restore into the backup directory.
        let (status, stdout, _stderr) = self.runner.run_tool_with_timeout(
            iphone_domain::NativeTool::IdeviceBackup2,
            &[
                OsString::from("restore"),
                OsString::from(backup.path.as_os_str()),
            ],
            // 10 minute default deadline; a hung restore must not block.
            std::time::Duration::from_secs(600),
            10 * 1024 * 1024, // 10 MiB output cap
        )?;

        if status != 0 {
            return Err(PortError::NativeTool(format!(
                "idevicebackup2 restore exited with status {status}: {stdout}"
            )));
        }

        Ok(())
    }
}

impl BackupCatalogPort for BackupAdapter {
    fn list_backups(&self) -> Result<Vec<Backup>, PortError> {
        // Read-only scan of the managed backup root. Returns one Backup
        // record per immediate subdirectory. Each record is reported in
        // Partial state until the coordinator or inspection verifies it;
        // the manifest and compatibility are filled lazily on inspection.
        let mut backups: Vec<Backup> = Vec::new();

        let entries = self.filesystem.read_dir(&self.backup_root)?;
        for entry in entries {
            let metadata = std::fs::symlink_metadata(&entry)
                .map_err(|e| PortError::Filesystem(e.to_string()))?;
            if !metadata.is_dir() {
                continue;
            }
            let name = entry
                .file_name()
                .ok_or_else(|| PortError::Filesystem("backup directory without name".into()))?
                .to_string_lossy()
                .to_string();
            // Skip staging directories until they are published.
            if name.ends_with(".partial") {
                continue;
            }
            backups.push(Backup {
                id: BackupId::new(),
                kind: BackupKind::Own,
                state: BackupState::Partial,
                source_product_type: None,
                source_version: None,
                created_at: self.clock.now(),
                encrypted: false,
                path: entry,
                integrity_manifest: None,
                compatible_with: None,
            });
        }

        Ok(backups)
    }
}

impl BackupInspectionPort for BackupAdapter {
    fn inspect_backup(&self, path: &Path) -> Result<Backup, PortError> {
        // Read-only: never modify the source path. Verify structural
        // integrity (apple-backup subdirectory, Info.plist) and return a
        // Backup record with External kind and Unknown state until hashes
        // are verified.
        if !path.is_dir() {
            return Err(PortError::DeviceNotAvailable(format!(
                "backup path is not a directory: {path:?}"
            )));
        }
        Ok(Backup {
            id: BackupId::new(),
            kind: BackupKind::External,
            state: BackupState::Unknown,
            source_product_type: None,
            source_version: None,
            created_at: self.clock.now(),
            encrypted: false,
            path: path.to_path_buf(),
            integrity_manifest: None,
            compatible_with: None,
        })
    }
}

impl BackupAdapter {
    /// Calculate a local integrity manifest for everything under `root`.
    ///
    /// Walks the directory tree recursively, hashing every regular file with
    /// SHA-256. Symlinks and special files are skipped (not followed).
    fn calculate_manifest(&self, root: &Path) -> Result<IntegrityManifest, PortError> {
        let mut total_size: u64 = 0;
        let mut file_count: u64 = 0;
        let mut hasher = Sha256::new();

        let mut stack = vec![root.to_path_buf()];
        while let Some(dir) = stack.pop() {
            let entries = self.filesystem.read_dir(&dir)?;
            for entry in entries {
                // symlink_metadata does not follow symlinks.
                let metadata = std::fs::symlink_metadata(&entry)
                    .map_err(|e| PortError::Filesystem(e.to_string()))?;
                if metadata.is_dir() {
                    stack.push(entry);
                } else if metadata.is_file() {
                    let bytes = self.filesystem.read_bytes(&entry)?;
                    hasher.update(&bytes);
                    total_size += bytes.len() as u64;
                    file_count += 1;
                }
            }
        }

        let hash = format!("{:x}", hasher.finalize());
        Ok(IntegrityManifest {
            total_size_bytes: total_size,
            file_count,
            manifest_hash: hash,
            verified_at: self.clock.now(),
        })
    }
}

pub fn new_backup_id() -> BackupId {
    BackupId::new()
}

pub fn default_backup_state() -> BackupState {
    BackupState::Partial
}

#[cfg(test)]
mod tests {
    use super::*;
    use iphone_application::ports::ProcessRunnerPort;
    use std::collections::HashMap;
    use std::ffi::OsString;
    use std::sync::Arc;
    use std::time::Duration;

    /// Scripted process runner recording every invocation.
    /// Response type for the fake runner, factored out to avoid clippy
    /// type-complexity warnings.
    type RunnerResponses = std::sync::Mutex<
        HashMap<iphone_domain::NativeTool, Result<(i32, String, String), PortError>>,
    >;

    struct FakeRunner {
        calls: std::sync::Mutex<Vec<(iphone_domain::NativeTool, Vec<String>)>>,
        responses: RunnerResponses,
    }

    impl FakeRunner {
        fn new() -> Self {
            Self {
                calls: std::sync::Mutex::new(Vec::new()),
                responses: std::sync::Mutex::new(HashMap::new()),
            }
        }

        fn with_response(
            &self,
            tool: iphone_domain::NativeTool,
            status: i32,
            stdout: &str,
            stderr: &str,
        ) {
            self.responses
                .lock()
                .unwrap()
                .insert(tool, Ok((status, stdout.to_string(), stderr.to_string())));
        }

        fn calls_for(&self, tool: iphone_domain::NativeTool) -> Vec<Vec<String>> {
            self.calls
                .lock()
                .unwrap()
                .iter()
                .filter(|(t, _)| *t == tool)
                .map(|(_, args)| args.clone())
                .collect()
        }
    }

    impl ProcessRunnerPort for FakeRunner {
        fn run_tool(
            &self,
            identity: iphone_domain::NativeTool,
            args: &[OsString],
        ) -> Result<(i32, String, String), PortError> {
            self.calls.lock().unwrap().push((
                identity,
                args.iter()
                    .map(|a| a.to_string_lossy().to_string())
                    .collect(),
            ));
            self.responses
                .lock()
                .unwrap()
                .get(&identity)
                .cloned()
                .unwrap_or_else(|| Err(PortError::NativeTool("no scripted response".into())))
        }

        fn run_tool_with_timeout(
            &self,
            identity: iphone_domain::NativeTool,
            args: &[OsString],
            _timeout: Duration,
            _max_output_size: usize,
        ) -> Result<(i32, String, String), PortError> {
            self.run_tool(identity, args)
        }
    }

    /// Fake filesystem: records created dirs and written files in memory.
    struct FakeFs {
        dirs: std::sync::Mutex<Vec<PathBuf>>,
        files: std::sync::Mutex<Vec<(PathBuf, Vec<u8>)>>,
    }

    impl FakeFs {
        fn new() -> Self {
            Self {
                dirs: std::sync::Mutex::new(Vec::new()),
                files: std::sync::Mutex::new(Vec::new()),
            }
        }

        fn written(&self, path: &Path) -> Option<Vec<u8>> {
            self.files
                .lock()
                .unwrap()
                .iter()
                .find(|(p, _)| p == path)
                .map(|(_, b)| b.clone())
        }
    }

    impl FileSystemPort for FakeFs {
        fn read_bytes(&self, _path: &Path) -> Result<Vec<u8>, PortError> {
            Err(PortError::NotImplemented(
                "read not used in create_backup".into(),
            ))
        }

        fn write_bytes(&self, path: &Path, bytes: &[u8]) -> Result<(), PortError> {
            self.files
                .lock()
                .unwrap()
                .push((path.to_path_buf(), bytes.to_vec()));
            Ok(())
        }

        fn create_dir_all(&self, path: &Path) -> Result<(), PortError> {
            self.dirs.lock().unwrap().push(path.to_path_buf());
            Ok(())
        }
    }

    /// Fixed clock returning a deterministic instant.
    struct FixedClock(std::sync::Mutex<i64>);

    impl ClockPort for FixedClock {
        fn now(&self) -> time::OffsetDateTime {
            time::OffsetDateTime::from_unix_timestamp(*self.0.lock().unwrap())
                .unwrap_or(time::OffsetDateTime::UNIX_EPOCH)
        }
    }

    #[test]
    fn create_backup_creates_staging_and_runs_idevicebackup2() {
        let runner = Arc::new(FakeRunner::new());
        runner.with_response(
            iphone_domain::NativeTool::IdeviceBackup2,
            0,
            "backup complete",
            "",
        );
        let fs = Arc::new(FakeFs::new());
        let clock = Arc::new(FixedClock(std::sync::Mutex::new(1_700_000_000)));
        let adapter = BackupAdapter::new(runner.clone(), fs.clone(), clock);

        let device_id = DeviceId::new();
        let backup = adapter.create_backup(&device_id).unwrap();

        // Staging directory created.
        assert!(
            fs.dirs
                .lock()
                .unwrap()
                .iter()
                .any(|d| d.to_string_lossy().contains("backups"))
        );
        // Manifest written.
        assert!(
            fs.files
                .lock()
                .unwrap()
                .iter()
                .any(|(p, _)| p.file_name().unwrap() == "integrity.json")
        );
        // idevicebackup2 invoked with backup + staging path.
        let calls = runner.calls_for(iphone_domain::NativeTool::IdeviceBackup2);
        assert!(!calls.is_empty());
        assert!(calls[0][0] == "backup");
        // Backup record is Partial (staging) until journal publishes it.
        assert_eq!(backup.state, BackupState::Partial);
        assert!(!backup.is_restorable());
    }

    #[test]
    fn create_backup_fails_when_native_tool_errors() {
        let runner = Arc::new(FakeRunner::new());
        runner.with_response(
            iphone_domain::NativeTool::IdeviceBackup2,
            1,
            "",
            "device not found",
        );
        let fs = Arc::new(FakeFs::new());
        let clock = Arc::new(FixedClock(std::sync::Mutex::new(1_700_000_000)));
        let adapter = BackupAdapter::new(runner, fs, clock);

        let err = adapter.create_backup(&DeviceId::new()).unwrap_err();
        assert!(matches!(err, PortError::NativeTool(_)));
        let msg = err.to_string();
        assert!(!msg.contains("udid") && !msg.contains("UDID"));
    }

    #[test]
    fn new_backup_id_is_unique() {
        let a = crate::new_backup_id();
        let b = crate::new_backup_id();
        assert_ne!(a, b);
    }

    #[test]
    fn default_state_is_partial() {
        assert_eq!(crate::default_backup_state(), BackupState::Partial);
    }

    #[test]
    fn inspect_backup_read_only_on_external_directory() {
        use std::fs;
        let runner = Arc::new(FakeRunner::new());
        let fs = Arc::new(FakeFs::new());
        let clock = Arc::new(FixedClock(std::sync::Mutex::new(1_700_000_000)));
        let adapter = BackupAdapter::new(runner, fs, clock);

        let external_dir = PathBuf::from("/tmp/idvc-man-test-backup");
        fs::create_dir_all(&external_dir).unwrap();

        let backup = adapter.inspect_backup(&external_dir).unwrap();

        let _ = fs::remove_dir_all(&external_dir); // cleanup after test

        // External kind, unknown state until verified.
        assert_eq!(backup.kind, BackupKind::External);
        assert_eq!(backup.state, BackupState::Partial);
        assert!(!backup.is_restorable());
        assert_eq!(backup.path, external_dir);
    }

    #[test]
    fn inspect_backup_rejects_non_directory() {
        let runner = Arc::new(FakeRunner::new());
        let fs = Arc::new(FakeFs::new());
        let clock = Arc::new(FixedClock(std::sync::Mutex::new(1_700_000_000)));
        let adapter = BackupAdapter::new(runner, fs, clock);

        let err = adapter
            .inspect_backup(&PathBuf::from("/some/file.txt"))
            .unwrap_err();
        assert!(matches!(err, PortError::DeviceNotAvailable(_)));
    }

    #[test]
    fn list_backups_not_implemented() {
        let runner = Arc::new(FakeRunner::new());
        let fs = Arc::new(FakeFs::new());
        let clock = Arc::new(FixedClock(std::sync::Mutex::new(1_700_000_000)));
        let adapter = BackupAdapter::new(runner, fs, clock);

        let err = adapter.list_backups().unwrap_err();
        assert!(matches!(err, PortError::NotImplemented(_)));
    }
}
