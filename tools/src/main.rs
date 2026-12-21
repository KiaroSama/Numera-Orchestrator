mod brand;
mod check;
#[cfg(windows)]
mod compare;
mod coverage;
#[cfg(windows)]
mod gui;

#[path = "../../src/Numera Orchestrator/checksum.rs"]
mod checksum;
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn main() -> Result<()> {
    // Discard argv[0]. Only explicit, trusted development commands select executables.
    // nosemgrep: rust.lang.security.args-os.args-os
    let mut args = env::args_os().skip(1);
    let command = args.next();
    let rest: Vec<_> = args.collect();
    env::set_current_dir(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .ok_or("Missing project root")?,
    )?;
    match (command.as_deref().and_then(|cmd|cmd.to_str()),rest.as_slice()) {
        (Some("build"),[]) => build(),
        (Some("coverage"),[]) => coverage::run(),
        (Some("icons"),[]) => brand::generate(),
        (Some("check-icon"),[path]) => brand::verify(Path::new(path)),
        #[cfg(windows)]
        (Some("compare"),[a,b]) => compare::run(a.as_ref(),b.as_ref(),false),
        #[cfg(windows)]
        (Some("compare"),[a,b,flag]) if flag=="--gui"=>compare::run(a.as_ref(),b.as_ref(),true),
        _=>Err("Use build, coverage, icons, check-icon <exe> or compare <original> <candidate> [--gui].".into()),
    }
}

fn output(cmd: &mut Command) -> Result<String> {
    let out = cmd.stderr(std::process::Stdio::inherit()).output()?;
    if !out.status.success() {
        return Err(format!("{cmd:?} failed with {}", out.status).into());
    }
    Ok(String::from_utf8(out.stdout)?)
}

fn cargo() -> Command {
    Command::new(env!("CARGO"))
}

fn build() -> Result<()> {
    if !cfg!(windows) {
        return Err("Build the Windows package on Windows.".into());
    }
    let status = cargo()
        .args([
            "build",
            "--locked",
            "--release",
            "--bin",
            "numera-orchestrator",
        ])
        .status()?;
    check::assert_true(
        status.success(),
        format!("Cargo build failed with {status}"),
    )?;
    let json =
        output(cargo().args(["metadata", "--locked", "--format-version", "1", "--no-deps"]))?;
    let metadata: serde_json::Value = serde_json::from_str(&json)?;
    let source = PathBuf::from(
        metadata["target_directory"]
            .as_str()
            .ok_or("Cargo target path missing")?,
    )
    .join("release/numera-orchestrator.exe");
    brand::verify(&source)?;
    let bytes = fs::read(&source)?;
    let product: Vec<_> = "Numera Orchestrator"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    check::assert_true(
        bytes.windows(product.len()).any(|s| s == product),
        "Missing Windows product identity".into(),
    )?;
    let digest = checksum::digest(&bytes);
    fs::create_dir_all("bin")?;
    let dest = Path::new("bin/Numera Orchestrator.exe");
    let tmp = tempfile::NamedTempFile::new_in("bin")?;
    fs::copy(source, tmp.path())?;
    check::assert_true(
        checksum::digest(&fs::read(tmp.path())?) == digest,
        "Executable checksum mismatch".into(),
    )?;
    tmp.persist(dest)?;
    println!("Built {} ({digest})", dest.display());
    Ok(())
}
