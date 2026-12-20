# Orchestrator

Choose a model and reasoning effort for four personal Codex agents from a native Windows editor. The editor writes the profiles once. Codex Desktop runs the workflow, so the editor can stay closed.

![Orchestrator on Windows showing the four agent assignments](docs/Orchestrator.png)

## Use in Codex Desktop

Open **bin/Orchestrator.exe** on Windows x64 with the .NET 8 Desktop Runtime. If the status says **Installed**, the personal files are present. Choose the models and efforts, then select **Apply changes**. The first installation uses **Install agents**.

Open a **new chat**. Select **Orchestrator** in the skills picker or use the editor's **Copy prompt** button. For example:

```text
Use $orchestrator and its named agents to add a CSV export, test quoting and review the result.
```

For **planning only**, ask Codex to use the named `orchestrator` agent and return a plan without editing anything. The companion skill tells the main chat to coordinate all four roles. Asking for the planner alone can return just a plan.

| Role | Agent | Default model | Effort |
| --- | --- | --- | --- |
| Planner | `orchestrator` | GPT-6.3 Astra | High |
| Executor | `orch_executor` | GPT-6.2 Sol | High |
| Light worker | `orch_light` | GPT-6 Luna | High |
| Reviewer | `orch_review` | GPT-6.3 Astra | High |

**Manual** requires explicit skill selection. **Automatic** lets Codex choose the skill for suitable tasks. The host controls selection and may decline to delegate. Changing these settings does not replace the open chat's model or add a model to the model picker.

High is the default for each role. You can still change it per agent. The light worker handles small tasks like extracting a value from a document. Its name describes the scope of the assignment, independent of reasoning effort.

Start a new chat after installing or changing the profiles. An older chat may lack the named agents. To require a particular agent, ask Codex to use that exact profile and stop if it is unavailable. To test all four, request all four by name and disallow fallback. Check the subagent threads for actual activity.

## What happens during a task

The parent sends the goal and scope to the planner. It assigns narrow lookups to the light worker and implementation to the executor. Only independent changes with disjoint files can run concurrently. After two failed attempts, or an unexpected design issue, the planner gets the evidence and revises the plan once. After a change, a separate reviewer checks the result. A rejected change gets one correction and a new review. Missing permissions or exhausted retries stop the task.

These are agent instructions. The host controls tool permissions, model access and execution. Inspect subagent activity in the chat to verify what was actually delegated. If a named role is unavailable, the skill can request the same model and effort on a built-in worker. It must report an unavailable choice. The editor never makes model calls. Running Codex agents uses your existing plan and can consume additional quota.

## Storage and removal

The application resolves `CODEX_HOME`, falling back to `%USERPROFILE%\.codex`. It reads visible choices from `models_cache.json` and labels its fallback list if the cache is missing. The model menu filters reasoning levels. Session modes such as Persistent are excluded. Restart the editor to reread an updated catalog.

- `agents/orchestrator.toml`, `agents/orch_executor.toml`, `agents/orch_light.toml`, `agents/orch_review.toml` contain role settings.
- `skills/orchestrator/SKILL.md` and `skills/orchestrator/agents/openai.yaml` contain the workflow and invocation policy.
- `skills/orchestrator/installation.json` stores your choices, revision and file hashes.
- The editor writes operational logs beside the executable in `logs/`. It does not log prompts, credentials or project contents.

**Reset to defaults** changes the form. Save to apply. **Uninstall** removes only the managed files after confirmation. Changes to existing sessions may require opening a new chat or reopening Desktop. Project or administrator policy can restrict access. The installer leaves existing Codex instructions, providers, hooks and other agents alone. It stops on conflicting files, edits or linked destination paths. Back up manual changes before restoring files. Individual writes are atomic, with rollback on errors. A sudden power loss can still interrupt a multi-file update.

## Build and verify

Use the .NET 8 SDK specified in `global.json`. From the project folder in PowerShell:

```powershell
dotnet build tests/Checks.csproj
dotnet run --no-build --project tests/Checks.csproj
dotnet publish src/Orchestrator/Orchestrator.csproj -c Release -r win-x64 --self-contained false -p:PublishSingleFile=true -o bin
```

The test program uses disposable homes under `.artifacts/`. It checks the model filter, ownership, rollback, removal and WPF interactions. It opens an off-screen test window. It never runs a paid model task. For unattended first installation only, run `Orchestrator.exe --install-defaults`. The command refuses to replace an existing installation.

## Design references

Independent implementation inspired by [Astra Orchestrator](https://github.com/dante01yoon/astra-orchestrator), [Codex Model Router](https://github.com/hooyao/codex-model-router) and [Antigravity's planner handoff](https://antigravity.google/docs/models/#orchestrator). The integration uses [Codex subagents](https://learn.chatgpt.com/docs/agent-configuration/subagents) and [skills](https://learn.chatgpt.com/docs/build-skills).
