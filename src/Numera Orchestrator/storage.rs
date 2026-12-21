use crate::{
    model::{Catalog, Profile},
    workflow,
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    fs::{self, Metadata, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::LazyLock,
};
use uuid::Uuid;

const STATE: &str = "skills/orchestrator/installation.json";
const INVALID_HOME: &str = "Open Codex Desktop first to create your personal Codex folder.";
const INVALID_STATE: &str =
    "Installation record is incomplete. Restore the original installation.json.";
const BUSY: &str = "Another update is running. Try again.";
static ALLOWED: LazyLock<HashSet<String>> =
    LazyLock::new(|| workflow::files(crate::model::LIMIT).into_iter().collect());

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct Receipt {
    pub version: u32,
    pub settings: Profile,
    pub hashes: Map<String, Value>,
    pub revision: Uuid,
}

pub struct Store {
    pub home: PathBuf,
}

struct Change<'a> {
    name: &'a str,
    before: Option<Vec<u8>>,
    after: Option<&'a [u8]>,
}

impl Store {
    pub fn new(path: &Path) -> Result<Self, String> {
        if !path.is_absolute() || !path.is_dir() {
            return Err(INVALID_HOME.into());
        }
        let home = path.canonicalize().map_err(|error| error.to_string())?;
        Ok(Self { home })
    }

    fn target(&self, relative: &str) -> Result<PathBuf, String> {
        if relative != STATE && !ALLOWED.contains(relative) {
            return Err("Unrecognized installation path.".into());
        }
        let mut path = self.home.clone();
        for part in relative.split('/') {
            path.push(part);
            match fs::symlink_metadata(&path) {
                Ok(metadata) if platform::is_link(&metadata) => {
                    return Err(format!("Linked path blocked: {}", path.display()));
                }
                Ok(_) => {}
                Err(error) if path_is_absent(&error) => return Ok(self.home.join(relative)),
                Err(error) => return Err(error.to_string()),
            }
        }
        Ok(path)
    }

    pub fn read(&self) -> Result<Option<Receipt>, String> {
        let Some(data) = file_bytes(&self.target(STATE)?)? else {
            return Ok(None);
        };
        let receipt: Receipt = serde_json::from_slice(&data).map_err(|error| error.to_string())?;
        if !receipt.settings.valid_shape() || receipt.revision.is_nil() {
            return Err(INVALID_STATE.into());
        }
        let count = receipt.settings.count();
        let paths = workflow::files(count);
        if !matches!(receipt.version, 1 | 2)
            || (receipt.version == 1 && count != 1)
            || receipt.hashes.len() != paths.len()
            || !paths.iter().all(|name| {
                receipt
                    .hashes
                    .get(name)
                    .is_some_and(|hash| hash.is_string() || hash.is_null())
            })
        {
            return Err(INVALID_STATE.into());
        }
        Ok(Some(receipt))
    }

    pub fn apply(
        &self,
        settings: &Profile,
        catalog: &Catalog,
        expected: Option<&Receipt>,
    ) -> Result<Receipt, String> {
        settings.validate(catalog)?;
        let mut next: Vec<(String, Vec<u8>)> = workflow::render(settings)?
            .into_iter()
            .map(|(name, contents)| (name, contents.into_bytes()))
            .collect();
        let receipt = Receipt {
            version: 2,
            settings: settings.clone(),
            hashes: next
                .iter()
                .map(|(name, bytes)| (name.clone(), Value::String(digest(bytes))))
                .collect(),
            revision: Uuid::new_v4(),
        };
        let state = serde_json::to_string_pretty(&receipt).map_err(|error| error.to_string())?;
        next.push((STATE.into(), state.replace('\n', "\r\n").into_bytes()));
        self.commit(&next, expected)?;
        Ok(receipt)
    }

    pub fn remove(&self, expected: &Receipt) -> Result<(), String> {
        self.commit(&[], Some(expected))
    }

    fn commit(&self, next: &[(String, Vec<u8>)], expected: Option<&Receipt>) -> Result<(), String> {
        let _gate = platform::UpdateGate::acquire(&self.home)?;
        let saved = self.read()?;
        if saved.as_ref().map(|receipt| receipt.revision)
            != expected.map(|receipt| receipt.revision)
        {
            return Err("Settings changed in another window. Reopen Numera Orchestrator.".into());
        }
        let previous = saved.as_ref().map_or_else(Vec::new, |receipt| {
            workflow::files(receipt.settings.count())
        });
        let mut paths: Vec<_> = previous.iter().map(String::as_str).collect();
        for (name, _) in next {
            if name != STATE && !paths.contains(&name.as_str()) {
                paths.push(name);
            }
        }
        paths.push(STATE);
        let mut changes = Vec::new();
        for name in paths {
            let path = self.target(name)?;
            let before = file_bytes(&path)?;
            let owned = saved
                .as_ref()
                .is_some_and(|receipt| name == STATE || receipt.hashes.contains_key(name));
            if path.is_dir() || (!owned && before.is_some()) {
                return Err(format!("Existing file or directory protected: {name}"));
            }
            if let Some(saved) = saved.as_ref().filter(|_| owned) {
                let original = before.as_deref().ok_or_else(|| local_edit(name))?;
                if name != STATE
                    && saved.hashes.get(name).and_then(Value::as_str)
                        != Some(digest(original).as_str())
                {
                    return Err(local_edit(name));
                }
            }
            let after = next
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, data)| data.as_slice());
            if before.as_deref() != after {
                changes.push(Change {
                    name,
                    before,
                    after,
                });
            }
        }
        let mut written = Vec::new();
        for change in &changes {
            let cleanup = match self.write(change.name, change.after, change.before.as_deref()) {
                Ok(cleanup) => cleanup,
                Err(error) => return Err(self.rollback(written, error)),
            };
            written.push(change);
            if let Some(error) = cleanup {
                return Err(self.rollback(written, error));
            }
            let verified = self.target(change.name).and_then(|path| file_bytes(&path));
            if !matches!(verified, Ok(ref bytes) if bytes.as_deref() == change.after) {
                let error = format!("Could not verify {}.", change.name);
                return Err(self.rollback(written, error));
            }
        }
        Ok(())
    }

    fn rollback(&self, written: Vec<&Change<'_>>, error: String) -> String {
        let mut failed = Vec::new();
        for change in written.into_iter().rev() {
            let result = self.write(change.name, change.before.as_deref(), change.after);
            let verified = self.target(change.name).and_then(|path| file_bytes(&path));
            if !matches!(result, Ok(None))
                || !matches!(verified, Ok(ref bytes) if bytes == &change.before)
            {
                failed.push(change.name);
            }
        }
        if failed.is_empty() {
            error
        } else {
            format!(
                "Rollback incomplete. Inspect {}. {error}",
                failed.join(", ")
            )
        }
    }

    // A cleanup error can occur after publication. Return it separately so the caller rolls back that write.
    fn write(
        &self,
        name: &str,
        data: Option<&[u8]>,
        expected: Option<&[u8]>,
    ) -> Result<Option<String>, String> {
        let path = self.target(name)?;
        let check = || -> Result<(), String> {
            let current = self.target(name)?;
            if file_bytes(&current)?.as_deref() != expected {
                let file_name = name.rsplit('/').next().unwrap_or(name);
                return Err(format!("Concurrent edit protected: {file_name}"));
            }
            Ok(())
        };
        let Some(data) = data else {
            check()?;
            return fs::remove_file(&path)
                .map(|()| None)
                .map_err(|error| error.to_string());
        };
        let parent = path.parent().ok_or("Missing destination directory.")?;
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        self.target(name)?;
        let stage = parent.join(format!(".orch-{}.tmp", Uuid::new_v4().simple()));
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&stage)
            .map_err(|error| error.to_string())?;
        let staged = file.write_all(data).and_then(|()| file.sync_all());
        drop(file);
        let result = staged
            .map_err(|error| error.to_string())
            .and_then(|()| check())
            .and_then(|()| {
                if expected.is_none() {
                    platform::publish_new(&stage, &path)
                        .map(|()| None)
                        .map_err(|error| error.to_string())
                } else {
                    platform::replace(&stage, &path)
                }
            });
        let cleanup = delete_if_present(&stage)
            .err()
            .map(|error| format!("Could not remove {}. {error}", stage.display()));
        match (result, cleanup) {
            (Ok(cleanup), stage_cleanup) => Ok(cleanup.or(stage_cleanup)),
            (Err(error), Some(stage_error)) => Err(format!("{error} {stage_error}")),
            (Err(error), None) => Err(error),
        }
    }
}

fn local_edit(name: &str) -> String {
    format!("Local changes protected. Restore or back up {name} before retrying.")
}

fn path_is_absent(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
    )
}

fn file_bytes(path: &Path) -> Result<Option<Vec<u8>>, String> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if platform::is_link(&metadata) => {
            Err(format!("Linked path blocked: {}", path.display()))
        }
        Ok(metadata) if metadata.is_dir() => Ok(None),
        Ok(_) => match fs::read(path) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(error) if path_is_absent(&error) => Ok(None),
            Err(error) => Err(error.to_string()),
        },
        Err(error) if path_is_absent(&error) => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

fn delete_if_present(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

fn digest(data: &[u8]) -> String {
    format!("{:X}", Sha256::digest(data))
}

#[cfg(windows)]
mod platform {
    use super::*;
    use std::{
        ffi::OsStr,
        os::windows::{ffi::OsStrExt, fs::MetadataExt},
        ptr,
    };
    use windows_sys::Win32::{
        Foundation::{CloseHandle, HANDLE, WAIT_ABANDONED, WAIT_OBJECT_0, WAIT_TIMEOUT},
        Storage::FileSystem::{FILE_ATTRIBUTE_REPARSE_POINT, MoveFileW, ReplaceFileW},
        System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject},
    };

    fn wide(value: &OsStr) -> Vec<u16> {
        value.encode_wide().chain(std::iter::once(0)).collect()
    }

    pub(super) fn is_link(metadata: &Metadata) -> bool {
        metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }

    pub(super) struct UpdateGate(HANDLE);

    impl UpdateGate {
        pub(super) fn acquire(_home: &Path) -> Result<Self, String> {
            let name = wide(OsStr::new(r"Local\Orchestrator-Codex-Roles-v1"));
            // SAFETY: The name is NUL terminated and default security is requested.
            // nosemgrep: rust.lang.security.unsafe-usage.unsafe-usage
            let handle = unsafe { CreateMutexW(ptr::null(), 0, name.as_ptr()) };
            if handle.is_null() {
                return Err(io::Error::last_os_error().to_string());
            }
            // SAFETY: CreateMutexW returned a live mutex handle owned by this function.
            // nosemgrep: rust.lang.security.unsafe-usage.unsafe-usage
            let status = unsafe { WaitForSingleObject(handle, 3_000) };
            if matches!(status, WAIT_OBJECT_0 | WAIT_ABANDONED) {
                return Ok(Self(handle));
            }
            let error = if status == WAIT_TIMEOUT {
                BUSY.into()
            } else {
                io::Error::last_os_error().to_string()
            };
            // SAFETY: The wait failed and the handle is still live and owned here.
            // nosemgrep: rust.lang.security.unsafe-usage.unsafe-usage
            unsafe { CloseHandle(handle) };
            Err(error)
        }
    }

    impl Drop for UpdateGate {
        fn drop(&mut self) {
            // SAFETY: The guard holds the mutex on this thread and owns this handle.
            // nosemgrep: rust.lang.security.unsafe-usage.unsafe-usage
            unsafe {
                ReleaseMutex(self.0);
                CloseHandle(self.0);
            }
        }
    }

    pub(super) fn publish_new(stage: &Path, path: &Path) -> io::Result<()> {
        let stage = wide(stage.as_os_str());
        let path = wide(path.as_os_str());
        // SAFETY: Both buffers are NUL terminated and live for the call.
        // nosemgrep: rust.lang.security.unsafe-usage.unsafe-usage
        if unsafe { MoveFileW(stage.as_ptr(), path.as_ptr()) } != 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }

    pub(super) fn replace(stage: &Path, path: &Path) -> Result<Option<String>, String> {
        let backup = stage.with_extension("bak");
        let backup_wide = wide(backup.as_os_str());
        let stage_wide = wide(stage.as_os_str());
        let path_wide = wide(path.as_os_str());
        // SAFETY: All three path buffers are NUL terminated and kept alive across the call.
        // nosemgrep: rust.lang.security.unsafe-usage.unsafe-usage
        let replaced = unsafe {
            ReplaceFileW(
                path_wide.as_ptr(),
                stage_wide.as_ptr(),
                backup_wide.as_ptr(),
                0,
                ptr::null(),
                ptr::null(),
            )
        };
        if replaced != 0 {
            return Ok(delete_if_present(&backup)
                .err()
                .map(|error| format!("Could not remove {}. {error}", backup.display())));
        }
        let error = io::Error::last_os_error();
        // Some ReplaceFileW errors move the old file before the replacement can be installed.
        // Restore it without overwriting a destination another process may have recreated.
        match fs::symlink_metadata(&backup) {
            Ok(_) => publish_new(&backup, path).map_err(|restore| {
                format!(
                    "Replacement failed and the original remains at {}. {error} {restore}",
                    backup.display()
                )
            })?,
            Err(missing) if path_is_absent(&missing) => {}
            Err(inspect) => {
                return Err(format!(
                    "Cannot check replacement backup {}. {error} {inspect}",
                    backup.display()
                ));
            }
        }
        Err(error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> io::Result<tempfile::TempDir> {
        tempfile::Builder::new()
            .prefix(".storage-test-")
            .tempdir_in(env!("CARGO_MANIFEST_DIR"))
    }

    #[test]
    fn legacy_install_updates_and_uninstalls() -> Result<(), Box<dyn std::error::Error>> {
        let folder = fixture()?;
        let store = Store::new(folder.path())?;
        let catalog = Catalog::fallback();
        let defaults = Profile::defaults(&catalog);
        let kept = folder.path().join("config.toml");
        fs::write(&kept, "# preserved\r\n")?;
        let baseline = store.apply(&defaults, &catalog, None)?;
        let mut legacy = serde_json::to_value(&baseline)?;
        legacy["Version"] = Value::from(1);
        let settings = legacy["Settings"]
            .as_object_mut()
            .ok_or("Missing legacy settings")?;
        settings.remove("AutoSize");
        settings.remove("MaxConcurrent");
        fs::write(folder.path().join(STATE), serde_json::to_vec(&legacy)?)?;
        let loaded = store.read()?.ok_or("Missing legacy receipt")?;
        assert_eq!(loaded.settings, defaults);
        let mut expanded = defaults.clone();
        expanded.automatic = true;
        expanded.roles.push(defaults.roles[1].clone());
        let receipt = store.apply(&expanded, &catalog, Some(&loaded))?;
        assert!(folder.path().join("agents/orch_executor_2.toml").is_file());
        assert!(store.apply(&defaults, &catalog, Some(&loaded)).is_err());
        let updated = store.apply(&defaults, &catalog, Some(&receipt))?;
        assert!(!folder.path().join("agents/orch_executor_2.toml").exists());
        let worker = folder.path().join("agents/orch_executor.toml");
        let original = fs::read(&worker)?;
        fs::write(&worker, "# local edit")?;
        assert!(store.remove(&updated).is_err());
        fs::write(&worker, original)?;
        store.remove(&updated)?;
        assert!(store.read()?.is_none());
        assert_eq!(fs::read_to_string(kept)?, "# preserved\r\n");
        Ok(())
    }

    #[cfg(windows)]
    #[test]
    fn locked_worker_rolls_back_earlier_changes() -> Result<(), Box<dyn std::error::Error>> {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;
        let folder = fixture()?;
        let store = Store::new(folder.path())?;
        let catalog = Catalog::fallback();
        let defaults = Profile::defaults(&catalog);
        let receipt = store.apply(&defaults, &catalog, None)?;
        let planner = folder.path().join("agents/orchestrator.toml");
        let before = fs::read(&planner)?;
        let locked = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(folder.path().join("agents/orch_executor.toml"))?;
        let mut edited = defaults.clone();
        edited.roles[0].effort = "medium".into();
        edited.roles[1].effort = "medium".into();
        assert!(store.apply(&edited, &catalog, Some(&receipt)).is_err());
        assert_eq!(fs::read(planner)?, before);
        assert_eq!(
            store.read()?.ok_or("Missing original receipt")?.revision,
            receipt.revision
        );
        drop(locked);
        store.apply(&edited, &catalog, Some(&receipt))?;
        Ok(())
    }
}

#[cfg(not(windows))]
mod platform {
    use super::*;
    use std::{
        thread,
        time::{Duration, Instant},
    };

    pub(super) fn is_link(metadata: &Metadata) -> bool {
        metadata.is_symlink()
    }

    pub(super) struct UpdateGate {
        _directory: fs::File,
    }

    impl UpdateGate {
        pub(super) fn acquire(home: &Path) -> Result<Self, String> {
            let directory = fs::File::open(home).map_err(|error| error.to_string())?;
            let deadline = Instant::now() + Duration::from_secs(3);
            loop {
                match fs2::FileExt::try_lock_exclusive(&directory) {
                    Ok(()) => {
                        return Ok(Self {
                            _directory: directory,
                        });
                    }
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                        if Instant::now() >= deadline {
                            return Err(BUSY.into());
                        }
                        thread::sleep(Duration::from_millis(25));
                    }
                    Err(error) => return Err(error.to_string()),
                }
            }
        }
    }

    pub(super) fn publish_new(stage: &Path, path: &Path) -> io::Result<()> {
        fs::hard_link(stage, path)
    }

    pub(super) fn replace(stage: &Path, path: &Path) -> Result<Option<String>, String> {
        fs::rename(stage, path)
            .map(|()| None)
            .map_err(|error| error.to_string())
    }
}
