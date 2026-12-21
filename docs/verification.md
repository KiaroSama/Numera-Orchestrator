# Windows migration checks

The reference was the [1.1.1 Windows editor](https://github.com/KiaroSama/Numera-Orchestrator/tree/15ddf85bb3b92eeb27abf09f2043cd841f4572da). The new executable is built from Rust with the Slint software renderer. The installer runs before the graphical backend starts.

## Compatibility

The Rust Anything bridge covered the public test adapter for executor selection and role identifiers. All 349 recorded comparisons matched, including 154 error cases. A separate generated-input run matched 987 calls. The C# bridge itself slowed small calls substantially, so the final application uses native Rust directly. The standalone build passed all four command-line replay cases with the original hidden.

The adapter does not exercise the graphical interface or Windows file replacement. The [Rust comparison tool](../tools/src/compare.rs) checks the original and candidate in separate temporary homes. It compares the generated files byte for byte, normalizing only the random revision in the receipt. It checks cache failures, protected files and refusal to overwrite an existing installation. The optional GUI check opens a version 1 installation in both editors and exercises manual and automatic activation and sizing.

Run this in an interactive Windows session with both executables available.

```powershell
cargo run --locked -p numera-tools -- compare "$previousEditor" "./bin/Numera Orchestrator.exe" --gui
```

## First installation timing

A local Windows comparison alternated the order of the two executables over 30 pairs. Each process ran `--install-defaults` in a new home and produced the same verified installation. The first two rows measure the process itself. The third includes the Fast Anything launcher, verification and cleanup.

| Measurement | 1.1.1 | 1.2.0 |
| --- | ---: | ---: |
| Process median | 471.9 ms | 76.2 ms |
| Process p90 | 577.8 ms | 100.3 ms |
| Fast Anything command median | 660.2 ms | 265.2 ms |

Fast Anything measured a 2.49× improvement over 21 samples per group, with a 95% interval of 2.29–2.74×. Timings depend on local hardware and filesystem behavior. The comparison does not measure model latency, agent throughput or GUI startup.

## Dependency scope

The complete lockfile includes optional graphics dependencies. Snyk flagged [Naga](https://security.snyk.io/vuln/SNYK-RUST-NAGA-7251687) through an optional wgpu feature. Cargo reported no Naga path in the selected features for Windows or Linux on x64 or Arm64. The CycloneDX scan of the combined active package graphs covered 383 dependencies and reported no vulnerable paths. Check the feature graph again when changing renderers.

The Windows comparison harness only runs trusted executables you supply. Its Win32 and UI Automation safety comments document process ownership, pointer lifetimes and handle cleanup. The narrowly scoped Semgrep audit notes beside the Windows calls record handle ownership and pointer lifetimes. The program discards the caller-provided executable argument and creates a fresh log only inside a verified sibling directory. The six acknowledged maintenance notices and reasons are in [deny.toml](../deny.toml).
