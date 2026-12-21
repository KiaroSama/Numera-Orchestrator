<p align="center">
  <img src="assets/Logo.png" width="240" alt="Numera Orchestrator logo" />
</p>

# Numera Orchestrator

<div align="center">

[![CI](https://img.shields.io/github/actions/workflow/status/KiaroSama/Numera-Orchestrator/ci.yml?branch=main&label=CI&style=flat-square)](https://github.com/KiaroSama/Numera-Orchestrator/actions/workflows/ci.yml)
[![Coverage](https://img.shields.io/badge/dynamic/json?url=https%3A%2F%2Fapi.github.com%2Frepos%2FKiaroSama%2FNumera-Orchestrator%2Fcommits%2Fmain%2Fstatus&query=%24.statuses%5B%3F%28%40.context%3D%3D%22coverage%22%29%5D.description&label=coverage&color=287a65&style=flat-square)](https://github.com/KiaroSama/Numera-Orchestrator/actions/workflows/ci.yml)
[![Gitleaks](https://img.shields.io/github/actions/workflow/status/KiaroSama/Numera-Orchestrator/gitleaks.yml?branch=main&label=Gitleaks&color=047857&style=flat-square)](https://github.com/KiaroSama/Numera-Orchestrator/actions/workflows/gitleaks.yml)
[![GPL 3 or later](https://img.shields.io/badge/License-GPL--3.0--or--later-2164a7?style=flat-square)](#license)
[![Rust](https://img.shields.io/badge/dynamic/toml?url=https%3A%2F%2Fraw.githubusercontent.com%2FKiaroSama%2FNumera-Orchestrator%2Fmain%2FCargo.toml&query=%24.package.rust-version&label=Rust&color=8b5cf6&style=flat-square)](Cargo.toml)
[![Windows x64](https://img.shields.io/badge/Windows-x64-0891b2?style=flat-square)](#build-and-verify)
[![Install](https://img.shields.io/badge/Install-from%20source-d97706?style=flat-square)](#build-and-verify)
[![Usage](https://img.shields.io/badge/Guide-Codex%20Desktop-4c659a?style=flat-square)](#use-in-codex-desktop)
[![Size](https://img.shields.io/github/repo-size/KiaroSama/Numera-Orchestrator?color=ca8a04&style=flat-square)](https://github.com/KiaroSama/Numera-Orchestrator/tree/main)
[![Issues](https://img.shields.io/github/issues/KiaroSama/Numera-Orchestrator?color=6655b5&style=flat-square)](https://github.com/KiaroSama/Numera-Orchestrator/issues)
[![CodeQL](https://img.shields.io/github/actions/workflow/status/KiaroSama/Numera-Orchestrator/codeql.yml?label=CodeQL&color=2671ae&style=flat-square)](https://github.com/KiaroSama/Numera-Orchestrator/actions/workflows/codeql.yml)
[![Semgrep](https://img.shields.io/github/actions/workflow/status/KiaroSama/Numera-Orchestrator/semgrep.yml?label=Semgrep&color=23755d&style=flat-square)](https://github.com/KiaroSama/Numera-Orchestrator/actions/workflows/semgrep.yml)
[![Support donations](https://img.shields.io/badge/Support-donations-d04a9a?style=flat-square)](#donate)

</div>

Numera Orchestrator is a Windows editor for Codex Desktop, written in Rust. The interface is defined with the inline Slint macro. Choose a model and reasoning effort for each personal Codex agent. Set how many executors to use and how many may run at once. Codex Desktop runs the workflow, so the editor can stay closed.

![Numera Orchestrator on Windows with six configurable executors and a concurrency limit of three](docs/Numera-Orchestrator.png)

## Use in Codex Desktop

[Build the editor from source](#build-and-verify), then open **bin/Numera Orchestrator.exe** on Windows x64. The editor runs as a standalone executable. If the status says **Installed**, the personal files are present. Choose the models and efforts, then select **Apply changes**. The first installation uses **Install agents**.

Open a **new chat**. Select **Numera Orchestrator** in the skills picker or use the editor's **Copy prompt** button.

```text
Use $orchestrator and its named agents to add a CSV export, test quoting and review the result.
```

For **planning only**, ask `$orchestrator` for a plan without edits. The planner outlines the approach, the light worker gathers evidence, the executor assesses feasibility, and the reviewer checks the plan. All four roles stay read-only for plan-only and read-only requests.

| Role | Agent | Default model | Effort |
| --- | --- | --- | --- |
| Planner | `orchestrator` | GPT-6.3 Astra | High |
| Executor 1 | `orch_executor` | GPT-6.2 Sol | High |
| More executors | `orch_executor_2` through `orch_executor_16` | Copy the first executor when added | Editable |
| Light worker | `orch_light` | GPT-6 Luna | High |
| Reviewer | `orch_review` | GPT-6.3 Astra | High |

## Executor settings

On **Executors**, select **Manual** or **Auto** and configure 1–16 slots. Choose the model and reasoning effort independently in each row. If the new model cannot use the selected effort, choose a compatible effort before saving.

- **Manual** asks for the exact count. If the task cannot support that many useful assignments, the skill asks before reducing the number.
- **Auto** uses the first N slots in order. N is the number of meaningful execution packages identified by the planner, bounded by 1 and **Maximum executors**. A tightly coupled change stays together.
- **Max parallel** limits how many executors work at once. With Auto set to 6 and a limit of 3, a single package needs one executor. Four independent packages can run in groups of three and one. Dependencies and shared files force serial work.

Select **Apply changes**. Decreasing the count retires only managed numbered profiles. A locally modified file prevents the update. The editor leaves existing Codex concurrency settings alone. The [host thread limit](https://learn.chatgpt.com/docs/agent-configuration/subagents) can further restrict parallelism. Codex follows the scheduling instructions within the limits of its host.

**Other roles & activation** configures the planner, light worker and reviewer. Here **Manual** requires explicit skill selection and **Automatic** lets Codex choose the skill. This switch is independent of executor sizing. All four base roles remain mandatory. No model is added to the Codex picker.

High is the default for each role. You can still change it per agent. The light worker handles small tasks like extracting a value from a document. Its name describes the scope of the assignment, independent of reasoning effort.

Start a new chat after installing or changing the profiles. An older chat may lack the named agents.

## What happens during a task

Before starting work, the parent checks that the session advertises all four profiles. It selects each by `agent_type`, uses `fork_turns: none` for a fresh context, and lets the profile supply its saved model and reasoning effort. `task_name` is a label. If the host needs to start an agent before it can show the settings, the first message asks the agent to wait and includes no task details. While waiting, the agent stays idle without using tools or editing files. The parent verifies the selected profile, model, and effort from trusted host evidence before giving the agent its assignment, including read-only work. You can inspect the subagent threads to see what ran.

If a required profile or setting is missing, unavailable, mismatched, denied, or unknown, the parent withholds the assignment, leaves any unverified agent idle or closes it, and stops as `BLOCKED`. A generic or built-in agent with the same settings and work done by the parent both count as substitutes. To use any substitute, the parent needs your explicit approval for the exact profile or execution method, model, reasoning effort, and task for this invocation. Silence, past approval, and retries grant no approval. Host permissions and higher-priority rules still apply.

The planner sets the scope and checks. The light worker handles a narrow step and the executor handles implementation or analysis within scope. Only independent work with disjoint files can run concurrently. After two failed attempts on a step or an unexpected interface, scope, or design issue, the planner can revise the plan once and the worker gets one revised attempt. The reviewer independently checks every result, including lookups. A `FIX` verdict gets one bounded correction, a new check run, and a verdict from a fresh reviewer. Missing permissions or exhausted retries stop the task.

The editor never makes model calls. A chat needs host evidence for each role, model and reasoning effort. If the host cannot provide it, the workflow stops for approval. Running Codex agents uses your existing plan and can consume additional quota.

## Reading the usage report

The report distinguishes the four role families from individual executors. For example:

```text
Orchestrator: YES | 4/4 | Executors: 4/4 | peak: 2/3
```

The first fraction counts complete role families. The second counts distinct executors that worked versus those selected for this task. Here, two assignments overlapped under a limit of three. Measure each interval using host events from dispatch to completion. Open threads and readiness checks alone cannot establish overlap. If timing is incomplete, the report shows `peak: unknown/3`. Idle agents, retries and substitutes do not add to the participation count. A blocked request reports partial or zero participation and waits for your decision.

The report is a skill instruction. It does not modify global Codex instructions. A chat that never loads the skill has no reporting requirement from this project.

## Storage and removal

The application resolves `CODEX_HOME`, falling back to `%USERPROFILE%\.codex`. It reads visible choices from `models_cache.json` and labels its fallback list if the cache is missing. The model menu filters reasoning levels. Session modes such as Persistent are excluded. Restart the editor to reread an updated catalog.

- `agents/orchestrator.toml`, `agents/orch_executor.toml`, `agents/orch_light.toml`, `agents/orch_review.toml` and the configured numbered executor files contain role settings.
- `skills/orchestrator/SKILL.md` and `skills/orchestrator/agents/openai.yaml` contain the workflow and invocation policy.
- `skills/orchestrator/installation.json` stores your choices, sizing mode, parallel limit, revision and file hashes. Version 1 settings open as one manual executor. Applying changes upgrades the record to version 2.
- The editor writes operational logs beside the executable in `logs/` when the directory is writable. It does not log prompts, credentials or project contents.

**Reset to defaults** changes the form. Save to apply. **Uninstall** removes only the managed files after confirmation. Changes to existing sessions may require opening a new chat or reopening Desktop. Project or administrator policy can restrict access. The installer leaves existing Codex instructions, providers, hooks and other agents alone. It stops on conflicting files, edits or linked destination paths. Back up manual changes before restoring files. Individual writes are atomic, with rollback on errors. A sudden power loss can still interrupt a multi-file update.

## Build and verify

On Windows x64, install [Git](https://git-scm.com/downloads/win), [Rust with the MSVC toolchain](https://rustup.rs/) and Visual Studio Build Tools with Desktop development with C++ and the Windows SDK. CI uses Rust 1.100.1. The installed editor needs neither Rust nor .NET.

```powershell
git clone https://github.com/KiaroSama/Numera-Orchestrator.git
cd Numera-Orchestrator
cargo test --workspace --locked
cargo run --locked -p numera-tools -- build
& "./bin/Numera Orchestrator.exe"
```

The Rust packaging tool checks the product name, all nine icon images and the checksum before replacing the executable in `bin`. For unattended first installation, use `& "./bin/Numera Orchestrator.exe" --install-defaults`. It returns 0 on success and 1 if the profile already exists or the update fails. Open Codex Desktop once before installation so its home directory exists.

### Artwork

The README displays the [official logo](assets/Logo.png) at 240 pixels wide. Run `cargo run --locked -p numera-tools -- icons` after replacing that PNG to regenerate the window image and multi-resolution Windows icon. Use `cargo run --locked -p numera-tools -- check-icon "bin/Numera Orchestrator.exe"` to check a build.

### Upgrading from 1.1

Keep the existing Codex home. The Rust editor reads versions 1 and 2 of the installation record. The skill remains `$orchestrator`. Existing model choices, activation and concurrency settings stay in place. First-time installations start with one manual executor.

### Tests and security

The suite exercises Slint controls, profile migration, executor scheduling, conflict detection and recovery using temporary homes. Windows CI measures instrumented library tests with LLVM. For a local report, install the `llvm-tools-preview` Rust component and run `cargo run --locked -p numera-tools -- coverage`. The coverage check requires more than 85%.

The [migration checks](docs/verification.md) describe the Windows comparison and timing method. [deny.toml](deny.toml) documents six maintenance advisories from indirect dependencies. The editor uses Slint’s software renderer. Review the dependency graph again before enabling GPU features.

## Design references

Independent implementation inspired by [Astra Orchestrator](https://github.com/dante01yoon/astra-orchestrator), [Codex Model Router](https://github.com/hooyao/codex-model-router) and [Antigravity's planner handoff](https://antigravity.google/docs/models/#orchestrator). The integration uses [Codex subagents](https://learn.chatgpt.com/docs/agent-configuration/subagents) and [skills](https://learn.chatgpt.com/docs/build-skills).

## Author

[KiaroSama](https://github.com/KiaroSama)

## License

Copyright © 2026 KiaroSama. You may redistribute and modify Numera Orchestrator under the [GNU General Public License](LICENSE), version 3 or any later version at your option (`GPL-3.0-or-later`).

## Donate

[Support KiaroSama’s open-source work](https://github.com/KiaroSama/Numera-Hook-Maker#donate).
