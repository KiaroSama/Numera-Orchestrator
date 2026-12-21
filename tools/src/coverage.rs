use crate::{Result, cargo, check, output};
use serde_json::Value;
use std::{env, fs, io::Write, path::PathBuf, process::Command};

fn report(key: &str, s: &str) -> Result<()> {
    if let Some(file) = env::var_os(key) {
        writeln!(
            fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(file)?,
            "{s}"
        )?;
    }
    Ok(())
}

pub fn run() -> Result<()> {
    let version = output(Command::new("rustc").arg("-vV"))?;
    let host = version
        .lines()
        .find_map(|l| l.strip_prefix("host: "))
        .ok_or("Missing Rust host")?;
    let sysroot = output(Command::new("rustc").args(["--print", "sysroot"]))?;
    let tools = PathBuf::from(sysroot.trim())
        .join("lib/rustlib")
        .join(host)
        .join("bin");
    let dir = PathBuf::from("target/coverage");
    fs::create_dir_all(&dir)?;
    let work = tempfile::tempdir_in(dir)?;
    let raw = work.path().join("tests.profraw");
    let prof = work.path().join("tests.profdata");
    let output_json = output(cargo().args([
        "rustc",
        "--locked",
        "-p",
        "numera-orchestrator",
        "--profile",
        "test",
        "--lib",
        "--message-format=json",
        "--",
        "-C",
        "instrument-coverage",
    ]))?;
    let mut exe = None;
    for line in output_json.lines() {
        let obj: Value = serde_json::from_str(line)?;
        if obj["reason"] == "compiler-artifact"
            && obj["profile"]["test"] == true
            && let Some(path) = obj["executable"].as_str()
        {
            exe = Some(PathBuf::from(path));
        }
    }
    let exe = exe.ok_or("No instrumented library tests found")?;
    let status = Command::new(&exe).env("LLVM_PROFILE_FILE", &raw).status()?;
    check::assert_true(status.success(), format!("Tests failed with {status}"))?;
    output(
        Command::new(tools.join("llvm-profdata"))
            .args(["merge", "-sparse"])
            .arg(raw)
            .arg("-o")
            .arg(&prof),
    )?;
    let mut cov = Command::new(tools.join("llvm-cov"));
    cov.args(["export", "-summary-only"])
        .arg(format!("-instr-profile={}", prof.display()))
        .arg(exe);
    for entry in fs::read_dir("src/Numera Orchestrator")? {
        let path = entry?.path();
        if path.extension().is_some_and(|e| e == "rs") {
            cov.arg(std::path::absolute(path)?);
        }
    }
    let payload: Value = serde_json::from_str(&output(&mut cov)?)?;
    let data = &payload["data"][0];
    let files = data["files"].as_array().ok_or("Missing source coverage")?;
    let mut total = 0;
    let mut covered = 0;
    let mut measured = 0;
    let src = std::path::absolute("src/Numera Orchestrator")?;
    for file in files {
        let path = std::path::Path::new(file["filename"].as_str().ok_or("Missing file name")?);
        if !path.starts_with(&src) {
            continue;
        }
        let lines = &file["summary"]["lines"];
        covered += lines["covered"]
            .as_i64()
            .ok_or("Missing covered line count")?;
        total += lines["count"].as_i64().ok_or("Missing total lines")?;
        measured += 1;
        println!("{} {}%", path.display(), lines["percent"]);
    }
    check::assert_true(measured >= 7, "Incomplete application report".into())?;
    let percent = check::measure_coverage(covered, total)?
        .as_f64()
        .ok_or("Invalid percentage")?;
    let summary = format!("Application test coverage {percent:.2}% ({covered}/{total} lines)");
    println!("{summary}");
    report("GITHUB_STEP_SUMMARY", &summary)?;
    report("GITHUB_OUTPUT", &format!("coverage={percent:.2}"))
}
