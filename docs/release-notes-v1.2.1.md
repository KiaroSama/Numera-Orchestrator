# Numera Orchestrator 1.2.1

- Signed ZIPs for Windows and Linux on x64 and Arm64. Each ZIP contains the standalone editor in `bin/`.
- Verify downloads against the signed `SHA256SUMS` manifest, detached ZIP signatures and GitHub build provenance. Windows executables also carry timestamped Authenticode from the project's self-signed certificate.
- The generated skill now reports host-measured token usage per agent thread for each invocation before the participation footer. It marks incomplete or unavailable usage and includes a coordinator snapshot. On an existing installation, open the updated editor, select **Apply changes**, then start a new chat.
- Source builds and CI use Rust 1.100.1.

[Release verification guide](https://github.com/KiaroSama/Numera-Orchestrator/blob/v1.2.1/docs/verification.md#verify-a-release-download)
