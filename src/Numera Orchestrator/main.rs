#![cfg_attr(windows, windows_subsystem = "windows")]

use std::process::ExitCode;

fn main() -> ExitCode {
    // Discard argv[0]. Only the exact install flag selects unattended installation.
    // nosemgrep: rust.lang.security.args-os.args-os
    let mut args = std::env::args_os().skip(1);
    let install = args.next().is_some_and(|v| v == "--install-defaults") && args.next().is_none();
    numera_orchestrator::start(install)
}
