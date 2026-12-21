mod checksum;
mod model;
mod pool;
mod storage;
mod ui;
mod workflow;

use std::{
    env, fs,
    io::Write,
    path::PathBuf,
    process::ExitCode,
    sync::{Mutex, OnceLock},
};
use time::{OffsetDateTime, format_description::well_known::Rfc3339, macros::format_description};

fn home() -> Result<PathBuf, String> {
    if let Some(path) = env::var_os("CODEX_HOME").filter(|v| !v.to_string_lossy().trim().is_empty())
    {
        return Ok(path.into());
    }
    env::home_dir()
        .map(|p| p.join(".codex"))
        .ok_or_else(|| "Set CODEX_HOME to your personal Codex folder.".into())
}

fn log_directory(parent: &std::path::Path) -> Option<PathBuf> {
    let folder = parent.join("logs");
    if let Err(error) = fs::create_dir(&folder)
        && error.kind() != std::io::ErrorKind::AlreadyExists
    {
        return None;
    }
    let metadata = folder.symlink_metadata().ok()?;
    if !metadata.is_dir() || metadata.is_symlink() {
        return None;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes() & 0x400 != 0 {
            return None;
        }
    }
    let actual = folder.canonicalize().ok()?;
    (actual.parent() == Some(parent)).then_some(actual)
}

fn log_event(level: &str, component: &str, message: &str) {
    static FILE: OnceLock<Option<Mutex<fs::File>>> = OnceLock::new();
    let now = OffsetDateTime::now_utc();
    let sink = FILE.get_or_init(|| {
        // Only for sibling diagnostic logs. Never execute a path or load configuration from it.
        // nosemgrep: rust.lang.security.current-exe.current-exe
        let exe = env::current_exe().ok()?.canonicalize().ok()?;
        let folder = log_directory(exe.parent()?)?;
        let stamp = now
            .format(format_description!(
                "[year]-[month]-[day]_[hour]-[minute]-[second]"
            ))
            .ok()?;
        let path = folder.join(format!(
            "Numera-Orchestrator_{stamp}_UTC_{}.log",
            std::process::id()
        ));
        fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(path)
            .ok()
            .map(Mutex::new)
    });
    if let Some(file) = sink
        && let Ok(mut f) = file.lock()
        && let Ok(ts) = now.format(&Rfc3339)
    {
        let _ = writeln!(f, "[{ts}] [{level}] [{component}] {message}");
    }
}

fn run(path: &std::path::Path, install: bool) -> Result<(), String> {
    let store = storage::Store::new(path)?;
    let catalog = model::Catalog::read(&store.home);
    if install {
        if store.read()?.is_some() {
            return Err("Existing installation. Use the editor to update settings.".into());
        }
        let profile = model::Profile::defaults(&catalog);
        store.apply(&profile, &catalog, None)?;
        log_event("INFO", "Deployment", "installed defaults");
        return Ok(());
    }
    ui::run(store, catalog)
}

#[cfg(windows)]
fn show_error(message: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
    let text: Vec<_> = message.encode_utf16().chain([0]).collect();
    let title: Vec<_> = "Numera Orchestrator".encode_utf16().chain([0]).collect();
    // SAFETY: both null-terminated strings stay valid for the synchronous dialog.
    // nosemgrep: rust.lang.security.unsafe-usage.unsafe-usage
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            MB_ICONERROR | MB_OK,
        );
    }
}
#[cfg(not(windows))]
fn show_error(message: &str) {
    eprintln!("{message}");
}

pub fn start(install: bool) -> ExitCode {
    log_event(
        "INFO",
        "App",
        concat!("start version=", env!("CARGO_PKG_VERSION")),
    );
    match home().and_then(|p| run(&p, install)) {
        Ok(()) => {
            log_event("INFO", "App", "exit code=0");
            ExitCode::SUCCESS
        }
        Err(error) => {
            log_event("ERROR", "Startup", "initialization failed");
            if !install {
                show_error(&error)
            }
            log_event("INFO", "App", "exit code=1");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn untouched_on_repeat() -> Result<(), Box<dyn std::error::Error>> {
        let d = tempfile::tempdir()?;
        let root = d.path();
        run(root, true)?;
        let state = root.join("skills/orchestrator/installation.json");
        let original = fs::read(&state)?;
        assert!(run(root, true).is_err());
        assert_eq!(fs::read(state)?, original);
        assert!(run(&root.join("does not exist"), true).is_err());
        Ok(())
    }
}
