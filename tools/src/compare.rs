use std::{
    collections::BTreeMap,
    env,
    error::Error,
    ffi::OsStr,
    fs::{self, File, Metadata, OpenOptions},
    io,
    os::windows::{
        ffi::OsStrExt,
        fs::{MetadataExt, OpenOptionsExt},
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{Command, ExitStatus},
};

use serde_json::Value;
use sha2::{Digest, Sha256};
use uuid::Uuid;
use windows::{
    Win32::{
        Foundation::{HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT},
        Storage::FileSystem::{
            FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
        },
        System::{
            IO::DeviceIoControl,
            Ioctl::FSCTL_SET_REPARSE_POINT,
            JobObjects::{
                AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
                JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
                SetInformationJobObject,
            },
            SystemServices::IO_REPARSE_TAG_MOUNT_POINT,
            Threading::{CREATE_NO_WINDOW, WaitForSingleObject},
        },
    },
    core::PCWSTR,
};

const RECEIPT: &str = "skills/orchestrator/installation.json";
const SKILL: &str = "skills/orchestrator/SKILL.md";
const POLICY: &str = "skills/orchestrator/agents/openai.yaml";
const MANAGED: [&str; 6] = [
    "agents/orchestrator.toml",
    "agents/orch_executor.toml",
    "agents/orch_light.toml",
    "agents/orch_review.toml",
    POLICY,
    SKILL,
];

const DEFAULT_MODELS: [&str; 4] = [
    "gpt-6.3-astra",
    "gpt-6.2-sol",
    "gpt-6-luna",
    "gpt-6.3-astra",
];
const HIGH: [&str; 4] = ["high"; 4];
const INSTALL_CASES: [InstallCase; 4] = [
    InstallCase {
        name: "Fresh Ω home",
        cache: None,
        models: DEFAULT_MODELS,
        efforts: HIGH,
    },
    InstallCase {
        name: "Broken JSON",
        cache: Some("{"),
        models: DEFAULT_MODELS,
        efforts: HIGH,
    },
    InstallCase {
        name: "Broken cache entry",
        cache: Some(
            r#"{"models":[{"visibility":"list","slug":"partial","supported_reasoning_levels":[{"effort":"low"}]},{"visibility":"list","slug":"incomplete"}]}"#,
        ),
        models: DEFAULT_MODELS,
        efforts: HIGH,
    },
    InstallCase {
        name: "Filtered model cache",
        cache: Some(
            r#"{"models":[
  {"visibility":"hide","slug":"gpt-6.3-astra"},
  {"visibility":"list","slug":"bad input"},
  {"visibility":"list","slug":"custom-one","supported_reasoning_levels":[{"effort":"ultra"},{"effort":"low"},{"effort":"persistent"}]},
  {"visibility":"list","slug":"custom-one","supported_reasoning_levels":[{"effort":"high"}]},
  {"visibility":"list","slug":"gpt-6.2-sol","supported_reasoning_levels":[{"effort":"xhigh"}]}
]}"#,
        ),
        models: ["custom-one", "gpt-6.2-sol", "custom-one", "custom-one"],
        efforts: ["low", "xhigh", "low", "low"],
    },
];

type Result<T> = std::result::Result<T, Box<dyn Error>>;
type Snapshot = BTreeMap<String, String>;

struct InstallCase {
    name: &'static str,
    cache: Option<&'static str>,
    models: [&'static str; 4],
    efforts: [&'static str; 4],
}

struct Install {
    home: PathBuf,
    before: Snapshot,
    after: Snapshot,
    receipt: String,
}

struct Editor {
    label: &'static str,
    exe: PathBuf,
    folder: PathBuf,
}

pub fn run(original: &Path, candidate: &Path, include_gui: bool) -> Result<()> {
    let project = env::current_dir()?;
    let artifacts = project.join(".artifacts");
    let parity = artifacts.join("parity");
    for folder in [&artifacts, &parity] {
        match fs::create_dir(folder) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            result => result?,
        }
        check_directory(folder)?;
    }
    let anchor = parity.canonicalize()?;
    let root = parity.join(format!("run {}", Uuid::new_v4().simple()));
    fs::create_dir(&root)?;

    let outcome = run_cases(&root, original, candidate, include_gui);
    let cleanup: Result<()> = (|| {
        for folder in [&artifacts, &parity, &root] {
            check_directory(folder)?;
        }
        if root.canonicalize()?.parent() != Some(anchor.as_path()) {
            return Err(format!("Unexpected cleanup location {}", root.display()).into());
        }
        fs::remove_dir_all(&root)?;
        Ok(())
    })();
    match (outcome, cleanup) {
        (Err(error), Err(cleanup)) => {
            Err(format!("{error}\nCleanup failed for {}. {cleanup}", root.display()).into())
        }
        (outcome, cleanup) => outcome.and(cleanup),
    }
}

fn run_cases(root: &Path, original: &Path, candidate: &Path, include_gui: bool) -> Result<()> {
    let original = copy_editor(root, "Original", original)?;
    let candidate = copy_editor(root, "Candidate", candidate)?;
    let bundle = root.join("bundle");
    let fresh_original = install(&original, root, &bundle, &INSTALL_CASES[0])?;
    let fresh_candidate = install(&candidate, root, &bundle, &INSTALL_CASES[0])?;
    compare_installs(&fresh_original, &fresh_candidate, INSTALL_CASES[0].name)?;

    for case in &INSTALL_CASES[1..] {
        let reference = install(&original, root, &bundle, case)?;
        let replacement = install(&candidate, root, &bundle, case)?;
        compare_installs(&reference, &replacement, case.name)?;
    }

    test_refusals(&original, root, &bundle, &fresh_original)?;
    test_refusals(&candidate, root, &bundle, &fresh_original)?;
    for (editor, install) in [(&original, &fresh_candidate), (&candidate, &fresh_original)] {
        invoke_installer(editor, &install.home, &bundle, 1)?;
        compare_snapshots(
            &install.after,
            &snapshot(&install.home)?,
            "Cross-version repeat install",
        )?;
    }
    println!("PASS  cross-version repeat installs preserved the generated files");
    if include_gui {
        test_gui(&original, &candidate, root, &fresh_original)?;
    }
    Ok(())
}

fn copy_editor(root: &Path, label: &'static str, source: &Path) -> Result<Editor> {
    let folder = root.join(label);
    fs::create_dir(&folder)?;
    let exe = folder.join("Numera Orchestrator.exe");
    let mut input = File::open(source)
        .map_err(|error| format!("Could not open {}. {error}", source.display()))?;
    let mut output = File::create_new(&exe)?;
    io::copy(&mut input, &mut output)?;
    Ok(Editor { label, exe, folder })
}

fn write_fixture(folder: &Path, name: &str, value: &str) -> Result<()> {
    let path = folder.join(name);
    let parent = path
        .parent()
        .ok_or("Fixture must have a parent directory")?;
    fs::create_dir_all(parent)?;
    fs::write(path, value)?;
    Ok(())
}

fn is_link(metadata: &Metadata) -> bool {
    metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0
}

fn check_directory(folder: &Path) -> Result<()> {
    let metadata = fs::symlink_metadata(folder)?;
    if !metadata.is_dir() || is_link(&metadata) {
        return Err(format!("Expected an ordinary directory at {}", folder.display()).into());
    }
    Ok(())
}

fn snapshot(folder: &Path) -> Result<Snapshot> {
    fn record(root: &Path, folder: &Path, files: &mut Snapshot) -> Result<()> {
        for entry in fs::read_dir(folder)? {
            let path = entry?.path();
            let metadata = fs::symlink_metadata(&path)?;
            if is_link(&metadata) {
                return Err(format!("Unexpected linked fixture at {}", path.display()).into());
            }
            if metadata.is_dir() {
                record(root, &path, files)?;
            } else if metadata.is_file() {
                let name = path
                    .strip_prefix(root)?
                    .to_str()
                    .ok_or("Fixture filename is not valid Unicode")?
                    .replace('\\', "/");
                files.insert(name, format!("{:X}", Sha256::digest(fs::read(path)?)));
            }
        }
        Ok(())
    }

    check_directory(folder)?;
    let mut files = Snapshot::new();
    record(folder, folder, &mut files)?;
    Ok(files)
}

fn compare_snapshots(expected: &Snapshot, actual: &Snapshot, label: &str) -> Result<()> {
    if expected.len() != actual.len() {
        return Err(format!(
            "{label} changed the file inventory. Expected {}, got {}.",
            expected.len(),
            actual.len()
        )
        .into());
    }
    compare_files(expected, actual, label)
}

fn compare_files(expected: &Snapshot, actual: &Snapshot, label: &str) -> Result<()> {
    for (name, digest) in expected {
        if actual.get(name) != Some(digest) {
            return Err(format!("{label} changed {name}.").into());
        }
    }
    Ok(())
}

fn install(editor: &Editor, root: &Path, bundle: &Path, case: &InstallCase) -> Result<Install> {
    let home = root.join(format!("{} {}", case.name, editor.label));
    write_fixture(&home, "config.toml", "# unrelated Ω\r\n")?;
    write_fixture(&home, "agents/unrelated.toml", "name = \"unrelated\"\r\n")?;
    if let Some(cache) = case.cache {
        write_fixture(&home, "models_cache.json", cache)?;
    }
    let before = snapshot(&home)?;
    invoke_installer(editor, &home, bundle, 0)?;
    let after = snapshot(&home)?;
    let receipt = verify_receipt(&home, &before, &after, &case.models, &case.efforts, false)?;
    invoke_installer(editor, &home, bundle, 1)?;
    let label = format!("Repeat install ({}, {})", editor.label, case.name);
    compare_snapshots(&after, &snapshot(&home)?, &label)?;
    Ok(Install {
        home,
        before,
        after,
        receipt,
    })
}

fn compare_installs(original: &Install, candidate: &Install, label: &str) -> Result<()> {
    let mut original_files = original.after.clone();
    let mut candidate_files = candidate.after.clone();
    original_files.remove(RECEIPT);
    candidate_files.remove(RECEIPT);
    compare_snapshots(&original_files, &candidate_files, label)?;
    if original.receipt != candidate.receipt {
        return Err(format!(
            "{label} generated different receipt bytes after normalizing the revision."
        )
        .into());
    }
    println!("PASS  {label}, exact files, receipt and repeat protection");
    Ok(())
}

fn verify_receipt(
    home: &Path,
    before: &Snapshot,
    after: &Snapshot,
    models: &[&str; 4],
    efforts: &[&str; 4],
    automatic: bool,
) -> Result<String> {
    let label = home.display().to_string();
    if after.len() != before.len() + MANAGED.len() + 1 {
        return Err(format!("{label} has an unexpected file inventory.").into());
    }
    compare_files(before, after, &label)?;

    let raw = fs::read_to_string(home.join(RECEIPT))?;
    let receipt: Value = serde_json::from_str(&raw)?;
    if receipt["Version"].as_u64() != Some(2) {
        return Err(format!("{label} has an invalid receipt version.").into());
    }
    let revision = receipt["Revision"]
        .as_str()
        .filter(|value| value.len() == 36 && Uuid::parse_str(value).is_ok_and(|id| !id.is_nil()))
        .ok_or_else(|| format!("{label} has an invalid revision."))?;
    let settings = &receipt["Settings"];
    if settings["Automatic"].as_bool() != Some(automatic)
        || settings["AutoSize"].as_bool() != Some(automatic)
        || settings["MaxConcurrent"].as_u64() != Some(1)
    {
        return Err(format!("{label} has incorrect activation or pool settings.").into());
    }
    let roles = settings["Roles"]
        .as_array()
        .filter(|roles| roles.len() == models.len())
        .ok_or_else(|| format!("{label} has an unexpected role count."))?;
    for (i, role) in roles.iter().enumerate() {
        if role["Model"].as_str() != Some(models[i]) || role["Effort"].as_str() != Some(efforts[i])
        {
            return Err(format!("{label} chose unexpected defaults for {}.", MANAGED[i]).into());
        }
    }

    let hashes = receipt["Hashes"]
        .as_object()
        .filter(|hashes| hashes.len() == MANAGED.len())
        .ok_or_else(|| format!("{label} has unexpected managed receipt paths."))?;
    for name in MANAGED {
        let contents = fs::read_to_string(home.join(name))?;
        if contents.is_empty() || contents.starts_with('\u{feff}') {
            return Err(format!("{label} emitted empty or BOM-prefixed text for {name}.").into());
        }
        let digest = after.get(name).map(String::as_str);
        if digest.is_none() || hashes.get(name).and_then(Value::as_str) != digest {
            return Err(
                format!("{label} did not record the exact uppercase digest for {name}.").into(),
            );
        }
        if name == SKILL && !contents.contains("Planner → orchestrator") {
            return Err(format!("{label} did not emit a UTF-8 routing arrow.").into());
        }
        if name == POLICY && !contents.contains(&format!("allow_implicit_invocation: {automatic}"))
        {
            return Err(format!("{label} installed the wrong activation policy.").into());
        }
    }
    Ok(raw.replace(revision, &Uuid::nil().to_string()))
}

fn copy_install(install: &Install, target: &Path) -> Result<()> {
    for name in install.after.keys() {
        let path = target.join(name);
        let parent = path
            .parent()
            .ok_or("Fixture must have a parent directory")?;
        fs::create_dir_all(parent)?;
        fs::copy(install.home.join(name), path)?;
    }
    Ok(())
}

fn write_legacy_receipt(folder: &Path) -> Result<()> {
    let path = folder.join(RECEIPT);
    let mut receipt: Value = serde_json::from_slice(&fs::read(&path)?)?;
    receipt["Version"] = Value::from(1);
    let settings = receipt["Settings"]
        .as_object_mut()
        .ok_or("Receipt has invalid settings")?;
    settings.shift_remove("AutoSize");
    settings.shift_remove("MaxConcurrent");
    fs::write(path, serde_json::to_vec_pretty(&receipt)?)?;
    Ok(())
}

fn require_absent(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
        Ok(_) => Err(format!("Installer unexpectedly created {}", path.display()).into()),
    }
}

fn test_refusals(editor: &Editor, root: &Path, bundle: &Path, fresh: &Install) -> Result<()> {
    let occupied = "agents/orch_executor.toml";
    let refusal_cases = [
        "unowned file",
        "occupied directory",
        "damaged receipt",
        "locally edited install",
        "legacy receipt",
    ];
    for case in refusal_cases {
        let label = format!("{} {case}", editor.label);
        let home = root.join(&label);
        write_fixture(&home, "config.toml", "# preserved")?;
        match case {
            "unowned file" => write_fixture(&home, occupied, "custom profile")?,
            "occupied directory" => fs::create_dir_all(home.join(occupied))?,
            "damaged receipt" => write_fixture(&home, RECEIPT, "{")?,
            "locally edited install" => {
                copy_install(fresh, &home)?;
                write_fixture(&home, occupied, "custom edit")?;
            }
            "legacy receipt" => {
                copy_install(fresh, &home)?;
                write_legacy_receipt(&home)?;
            }
            _ => return Err(format!("Unknown refusal fixture {case}").into()),
        }
        let before = snapshot(&home)?;
        invoke_installer(editor, &home, bundle, 1)?;
        compare_snapshots(&before, &snapshot(&home)?, &label)?;
        if case == "occupied directory" {
            check_directory(&home.join(occupied))?;
        }
    }

    let missing = root.join(format!("{} missing home", editor.label));
    invoke_installer(editor, &missing, bundle, 1)?;
    require_absent(&missing)?;
    let relative = Path::new("relative home");
    let home = editor.folder.join(relative);
    write_fixture(&home, "config.toml", "# preserved")?;
    let before = snapshot(&home)?;
    invoke_installer(editor, relative, bundle, 1)?;
    compare_snapshots(
        &before,
        &snapshot(&home)?,
        &format!("{} relative home", editor.label),
    )?;

    let home = root.join(format!("{} linked target", editor.label));
    let external = root.join(format!("{} outside home", editor.label));
    write_fixture(&home, "config.toml", "# preserved")?;
    write_fixture(&external, "unrelated.toml", "# preserve linked data")?;
    let before = snapshot(&external)?;
    let home_before = snapshot(&home)?;
    let link = home.join("agents");
    fs::create_dir(&link)?;
    let result = (|| {
        create_junction(&link, &external)?;
        if link.canonicalize()? != external.canonicalize()? {
            return Err(
                format!("Unexpected target for fixture junction {}", link.display()).into(),
            );
        }
        invoke_installer(editor, &home, bundle, 1)?;
        compare_snapshots(
            &before,
            &snapshot(&external)?,
            &format!("{} linked target", editor.label),
        )?;
        require_absent(&home.join(RECEIPT))
    })();
    let unlink = fs::remove_dir(&link).map_err(Into::into);
    result.and(unlink)?;
    compare_snapshots(
        &home_before,
        &snapshot(&home)?,
        &format!("{} linked home", editor.label),
    )?;

    println!(
        "PASS  {} rejects occupied paths, edited files, existing receipts, missing or relative homes, and junctions",
        editor.label
    );
    Ok(())
}

fn test_gui(original: &Editor, candidate: &Editor, root: &Path, fresh: &Install) -> Result<()> {
    let original_home = root.join(format!("{} GUI", original.label));
    let candidate_home = root.join(format!("{} GUI", candidate.label));
    for home in [&original_home, &candidate_home] {
        copy_install(fresh, home)?;
        write_legacy_receipt(home)?;
    }
    for (mode, automatic) in [("Automatic", true), ("Manual", false)] {
        let apply = |editor: &Editor, home: &Path| -> Result<(Snapshot, String)> {
            crate::gui::activate(&editor.exe, home, automatic)?;
            let mut files = snapshot(home)?;
            let receipt = verify_receipt(
                home,
                &fresh.before,
                &files,
                &DEFAULT_MODELS,
                &HIGH,
                automatic,
            )?;
            files.remove(RECEIPT);
            Ok((files, receipt))
        };
        let (original_files, original_receipt) = apply(original, &original_home)?;
        let (candidate_files, candidate_receipt) = apply(candidate, &candidate_home)?;
        let label = format!("GUI {mode}");
        compare_snapshots(&original_files, &candidate_files, &label)?;
        if original_receipt != candidate_receipt {
            return Err(format!("{label} receipt differs.").into());
        }
    }
    println!(
        "PASS  both editors loaded a version 1 receipt, then saved identical automatic and manual activation and sizing profiles"
    );
    Ok(())
}

fn invoke_installer(editor: &Editor, home: &Path, bundle: &Path, expected: i32) -> Result<()> {
    let job = installer_job()?;
    let mut child = Command::new(&editor.exe)
        .current_dir(&editor.folder)
        .env("CODEX_HOME", home)
        .env("DOTNET_BUNDLE_EXTRACT_BASE_DIR", bundle)
        .arg("--install-defaults")
        .creation_flags(CREATE_NO_WINDOW.0)
        .spawn()
        .map_err(|error| format!("Could not launch {}. {error}", editor.exe.display()))?;
    let handle = HANDLE(child.as_raw_handle());
    // SAFETY: The job and process handles are owned until the wait completes.
    let status: ExitStatus =
        match unsafe { AssignProcessToJobObject(HANDLE(job.as_raw_handle()), handle) } {
            // SAFETY: The child still owns the process handle for the bounded wait.
            Ok(()) => match unsafe { WaitForSingleObject(handle, 15_000) } {
                WAIT_OBJECT_0 => child.wait()?,
                wait_result => {
                    let error = if wait_result == WAIT_TIMEOUT {
                        format!("{} installer did not exit within 15 seconds.", editor.label)
                    } else {
                        format!(
                            "Waiting for {} installer failed. {}",
                            editor.label,
                            io::Error::last_os_error()
                        )
                    };
                    drop(job);
                    child.wait()?;
                    return Err(error.into());
                }
            },
            Err(error) => match child.try_wait() {
                Ok(Some(status)) => status,
                _ => {
                    let _ = child.kill();
                    child.wait()?;
                    return Err(format!(
                        "Could not contain the {} installer process. {error}",
                        editor.label
                    )
                    .into());
                }
            },
        };
    if status.code() != Some(expected) {
        return Err(format!(
            "{} returned {status}. Expected exit code {expected}.",
            home.display()
        )
        .into());
    }
    Ok(())
}

fn installer_job() -> Result<OwnedHandle> {
    // SAFETY: An unnamed job with no security attributes returns a new owned handle.
    let handle = unsafe { CreateJobObjectW(None, PCWSTR::null()) }?;
    // SAFETY: The new handle is valid and its ownership is transferred exactly once.
    let job = unsafe { OwnedHandle::from_raw_handle(handle.0) };
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    // SAFETY: The limits buffer has the layout and size required by this information class.
    unsafe {
        SetInformationJobObject(
            handle,
            JobObjectExtendedLimitInformation,
            std::ptr::from_ref(&limits).cast(),
            u32::try_from(std::mem::size_of_val(&limits))?,
        )
    }?;
    Ok(job)
}

fn create_junction(link: &Path, target: &Path) -> Result<()> {
    let canonical = target.canonicalize()?;
    let wide: Vec<u16> = canonical.as_os_str().encode_wide().collect();
    let prefix: Vec<u16> = OsStr::new(r"\\?\").encode_wide().collect();
    let target = wide
        .strip_prefix(prefix.as_slice())
        .filter(|path| path.get(1) == Some(&u16::from(b':')))
        .ok_or("A junction fixture requires a local volume")?;
    let substitute: Vec<u16> = OsStr::new(r"\??\")
        .encode_wide()
        .chain(target.iter().copied())
        .collect();
    let substitute_bytes = u16::try_from(substitute.len() * 2)?;
    let target_bytes = u16::try_from(target.len() * 2)?;
    let print_offset = substitute_bytes
        .checked_add(2)
        .ok_or("Junction target path is too long")?;
    let data_length = u16::try_from(8 + usize::from(print_offset) + usize::from(target_bytes) + 2)?;

    // The mount-point buffer records byte offsets and lengths for two NUL-terminated UTF-16 paths.
    let mut data = Vec::new();
    data.extend(IO_REPARSE_TAG_MOUNT_POINT.to_le_bytes());
    for value in [
        data_length,
        0,
        0,
        substitute_bytes,
        print_offset,
        target_bytes,
    ] {
        data.extend(value.to_le_bytes());
    }
    for unit in substitute
        .into_iter()
        .chain([0])
        .chain(target.iter().copied())
        .chain([0])
    {
        data.extend(unit.to_le_bytes());
    }

    let directory = OpenOptions::new()
        .write(true)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0 | FILE_FLAG_OPEN_REPARSE_POINT.0)
        .open(link)?;
    let mut returned = 0;
    // SAFETY: The directory handle and buffer remain valid for the synchronous reparse request.
    unsafe {
        DeviceIoControl(
            HANDLE(directory.as_raw_handle()),
            FSCTL_SET_REPARSE_POINT,
            Some(data.as_ptr().cast()),
            u32::try_from(data.len())?,
            None,
            0,
            Some(&mut returned),
            None,
        )
    }?;
    Ok(())
}
