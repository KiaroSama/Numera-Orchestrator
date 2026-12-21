# Verification

## Verify a release download

Download one ZIP, its matching `.zip.sig`, `SHA256SUMS` and `SHA256SUMS.sig` from the [v1.2.1 release](https://github.com/KiaroSama/Numera-Orchestrator/releases/tag/v1.2.1). Get the [publisher public key](signing/publisher-key.pem) and [Windows publisher certificate](signing/publisher-cert.pem) from a trusted checkout of the repository. A release download needs to verify against a key you already trust.

In Bash with OpenSSL, `sha256sum` and an authenticated GitHub CLI on your path, run these commands in the download directory. Substitute the ZIP filename for your system. Extract the ZIP only after all checks succeed.

```bash
set -euo pipefail
archive=numera-orchestrator-1.2.1-linux-x64.zip
repo=KiaroSama/Numera-Orchestrator
openssl dgst -sha256 -verify publisher-key.pem -signature SHA256SUMS.sig SHA256SUMS
openssl dgst -sha256 -verify publisher-key.pem -signature "$archive.sig" "$archive"
grep -F "  $archive" SHA256SUMS | sha256sum --check
gh attestation verify "$archive" --repo "$repo" \
  --signer-workflow "$repo/.github/workflows/release.yml" \
  --source-ref refs/tags/v1.2.1
```

OpenSSL verifies the detached signatures against the pinned key. `sha256sum` checks the selected ZIP against the signed manifest. GitHub verifies that the ZIP digest has build provenance from this repository's release workflow at the specified tag. [OpenSSL verification options](https://docs.openssl.org/3.5/man1/openssl-dgst/), [GitHub CLI attestation verification](https://cli.github.com/manual/gh_attestation_verify).

### Windows Authenticode

After extracting a verified Windows ZIP, inspect the signature in PowerShell. `Status` reflects Windows trust policy. The signature should include a timestamp certificate, and the signer should match the repository's `publisher-cert.pem`.

```powershell
$signature = Get-AuthenticodeSignature -LiteralPath './bin/Numera Orchestrator.exe'
$signature | Format-List Status, StatusMessage, SignerCertificate, TimeStamperCertificate
```

The Windows executables use timestamped Authenticode with a self-signed certificate, so Windows may report an untrusted publisher. A timestamp records when the executable was signed. Windows decides whether it trusts the publisher. The detached ZIP signature and build provenance can be verified without changing the Windows trust store. [Microsoft Authenticode inspection](https://learn.microsoft.com/en-us/powershell/module/microsoft.powershell.security/get-authenticodesignature), [Microsoft SignTool](https://learn.microsoft.com/en-us/dotnet/framework/tools/signtool-exe).

### Release environment

The GitHub signing environment allows the exact `v1.2.1` tag through a **Tag** rule under **Settings → Environments → Selected branches and tags**. For a later release, update the rule to that exact tag. Keep signing credentials in the protected environment. The release tag must match the Cargo version and point to a commit that passed CI and Gitleaks. [GitHub deployment environments](https://docs.github.com/en/actions/how-tos/deploy/configure-and-manage-deployments/manage-environments).

## Windows migration checks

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

The lockfile includes optional graphics dependencies. During the 1.2.0 migration, Snyk flagged Naga through an optional wgpu feature. Cargo found no Naga path in the selected features for the four targets, and a CycloneDX scan of those active graphs reported no vulnerable paths. [Snyk advisory for Naga](https://security.snyk.io/vuln/SNYK-RUST-NAGA-7251687).

The 1.2.1 build, test and runtime graphs contain 389 distinct packages across Windows and Linux on x64 and Arm64. Snyk found no vulnerable paths in the combined CycloneDX inventory. Check the feature graph again when changing renderers.

The Windows comparison harness only runs trusted executables you supply. Its Win32 and UI Automation safety comments document process ownership, pointer lifetimes and handle cleanup. The narrowly scoped Semgrep audit notes beside the Windows calls record handle ownership and pointer lifetimes. The program discards the caller-provided executable argument and creates a fresh log only inside a verified sibling directory. The six acknowledged maintenance notices and reasons are in [deny.toml](../deny.toml).
