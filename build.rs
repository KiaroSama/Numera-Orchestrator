fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-changed=ui/editor.slint");
    println!("cargo:rerun-if-changed=assets/Numera Orchestrator.ico");
    if std::env::var("CARGO_CFG_TARGET_OS")? == "windows" {
        winresource::WindowsResource::new()
            .set_icon("assets/Numera Orchestrator.ico")
            .set("ProductName", "Numera Orchestrator")
            .set("CompanyName", "KiaroSama")
            .set("FileDescription", "Numera Orchestrator")
            .set("OriginalFilename", "Numera Orchestrator.exe")
            .set(
                "LegalCopyright",
                "Copyright 2026 KiaroSama. GPL-3.0-or-later",
            )
            .compile()?;
    }
    slint_build::compile_with_config(
        "ui/editor.slint",
        slint_build::CompilerConfiguration::new().with_style("fluent-dark".into()),
    )?;
    Ok(())
}
