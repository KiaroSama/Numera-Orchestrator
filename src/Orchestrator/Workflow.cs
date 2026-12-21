namespace Orchestrator;

internal static class Workflow
{
    public static readonly string[] Names = ["Planner", "Executor", "Light worker", "Reviewer"];
    public static readonly string[] Keys = ["orchestrator", "orch_executor", "orch_light", "orch_review"];
    public static string Key(int i) => i < Keys.Length ? Keys[i] : $"orch_executor_{i - 2}";
    public static string Name(int i) => i == 1 ? "Executor 1" : i < Names.Length ? Names[i] : $"Executor {i - 2}";
    public static string[] Files(int count) => Enumerable.Range(0, count + 3)
        .Select(i => $"agents/{Key(i)}.toml")
        .Concat(["skills/orchestrator/agents/openai.yaml", "skills/orchestrator/SKILL.md"]).ToArray();

    private static string PoolPolicy(Profile settings)
    {
        var count = settings.ExecutorCount;
        var keys = string.Join(", ", settings.Plan(count).Select(Key));
        var sizing = settings.AutoSize
            ? $"Auto sizing with a ceiling of {count}. Count distinct, useful execution packages in the approved plan. " +
              $"Select N = min({count}, max(1, package count)). Use the first N slots in order. " +
              "Keep tightly coupled work in one package. Never inflate a task just to fill the pool."
            : $"Manual sizing. Select exactly {count} executor profiles, even when they must run sequentially. " +
              "Give each a distinct scoped responsibility, such as a separate edge case. " +
              "If there is not enough meaningful work, stop and ask before reducing the count.";
        var example = settings.Plan(count).Chunk(settings.MaxConcurrent)
            .Select(batch => string.Join(" + ", batch.Select(Key)));
        return $"""
            {sizing}
            Executor order: {keys}.
            After the planner returns, announce the selected count, slot names and distinct assignments.
            Preflight all selected names before releasing executor work. Unselected slots are optional.
            A missing selected executor is BLOCKED. Never skip, replace or renumber it without explicit permission.
            Apply the same readiness, identity and approval checks to every selected slot.
            Run at most {settings.MaxConcurrent} executor thread(s) concurrently, including pending starts and retries.
            Honor lower host limits. Release completed threads before starting queued ones. Wait or queue
            when capacity is full. Never silently change the selected total because of a concurrency limit.
            Serialize dependencies and overlapping write scopes. Only independent work can run in parallel.
            Full pool example with sufficient capacity and independent work: {string.Join(" then ", example)}.
            One active instance per slot. Reuse its original thread for corrections when possible.
            """;
    }
    public static readonly string[] Descriptions =
    [
        "Plan the work and revise the plan if execution stalls. Use with the orchestrator skill.",
        "Implement a bounded change or assess feasibility within the assigned scope.",
        "Gather evidence or handle a routine, low-risk task.",
        "Independently review the result and its supporting evidence."
    ];

    private static readonly string[] Directions =
    [
        """
        You are the Orchestrator planner. Inspect the relevant starting state without editing it.
        Return a concrete plan for the parent to dispatch. Specify the exact goal, file ownership,
        ordered dependencies, acceptance checks, a list of distinct execution packages and a narrow task for orch_light.
        Use orch_light for narrow research or mechanical work. Reserve code changes involving
        judgment for orch_executor. For a replanning request, inspect the current diff and failed
        checks. Change the approach or return BLOCKED with the smallest missing prerequisite.
        The parent coordinates your siblings. If invoked by name outside the skill, include
        the handoff plan for the parent and direct it to the orchestrator skill for execution.
        """,
        """
        Implement only your assigned change. Preserve the user's and other workers' edits.
        For a read-only assignment, assess feasibility or draft the requested result without editing.
        Run the permitted focused checks. Report actual results, changed paths and unresolved
        assumptions. Stop for an unexpected contract or scope boundary. Do not repeat a failed
        attempt unchanged. Return REPLAN with the failing check, evidence and remaining work.
        """,
        """
        Work only on the assigned small, repeatable step. Stay read-only unless explicitly
        assigned specific files for a mechanical change. Return paths and concise evidence.
        Return REPLAN if a design decision, larger edit, or unexpected risk is required.
        """,
        """
        Review without editing. Inspect the user's goal and actual evidence independently.
        For changes, inspect the diff and check results for regressions and failure handling.
        For read-only and planning work, verify the result against its sources. Check requirements
        and scope. Report ACCEPT, FIX with actionable references and verification, or BLOCKED with missing evidence.
        Never approve solely from another agent's summary.
        """
    ];

    public static Dictionary<string, string> Render(Profile settings)
    {
        var files = new Dictionary<string, string>();
        var routes = new List<string>();
        for (int i = 0; i < settings.Roles.Length; i++)
        {
            var choice = settings.Roles[i];
            var family = i < Keys.Length ? i : 1;
            routes.Add($"- {Name(i)} → {Key(i)} ({choice.Model}, {choice.Effort})");
            files[$"agents/{Key(i)}.toml"] = $"""
                name = "{Key(i)}"
                description = "{Name(i)}. {Descriptions[family]}"
                model = "{choice.Model}"
                model_reasoning_effort = "{choice.Effort}"
                developer_instructions = '''
                {Directions[family]}
                If asked for readiness only, acknowledge readiness and wait for the parent to release your assignment.
                While waiting, do not start work, use tools, or edit files.
                Follow the parent scope and approvals. Do not spawn more agents or publish.
                '''

                """;
        }
        var auto = settings.Automatic ? "true" : "false";
        files["skills/orchestrator/agents/openai.yaml"] = $$"""
            interface:
              display_name: "Numera Orchestrator"
              short_description: "Plan, delegate, verify and recover with your model choices."
              default_prompt: "Use $orchestrator and its named agents to complete the following task."
            policy:
              allow_implicit_invocation: {{auto}}

            """;
        files["skills/orchestrator/SKILL.md"] = $"""
            ---
            name: orchestrator
            description: Coordinate Codex work with a planner, a pool of executors, a light worker and a reviewer. Use for Orchestrator requests and substantial multi-step changes. Respect requests for a plan or a report only.
            ---

            # Numera Orchestrator
            You are the parent coordinator in the current Codex chat. Use native subagents.
            Do not call a second Codex process, change the chat model, or use an external provider.

            ## Personal roles
            {string.Join("\n", routes)}

            Use all four named profiles on every explicit `$orchestrator` invocation, including simple tasks.
            These are the mandatory base profiles. Additional executors belong to the same executor role.
            Apply the same policy whenever the skill activates implicitly.

            Before starting task work, check the current session's advertised agent types for
            `orchestrator`, `orch_light`, `orch_executor`, and `orch_review`.
            Select each exact profile with `agent_type` and use `fork_turns` set to `none` for a fresh
            context. Use `task_name` only as a label. Use the saved model and reasoning effort without
            overrides. If verification requires a spawn, send a readiness-only initial message with no task details.
            Tell the agent to wait for release without starting work, using tools, or editing files.
            Verify the actual selected profile, model and effort against the saved settings using trusted host evidence
            for that agent. A readiness acknowledgment confirms only that the agent is waiting.
            Release each assignment, including read-only analysis, only after verification. Provide only the context
            needed for the assignment and omit credentials and full transcripts.

            If any required profile or setting is missing, unavailable, mismatched, denied, or unknown,
            withhold the assignment. Leave any unverified agent idle or close it when supported. Stop as BLOCKED
            and identify the affected role and reason. A same-model built-in or generic
            agent and execution by the parent each count as a substitute. Ask the user to explicitly approve
            the exact substitute profile or execution method, exact model, reasoning effort, and assigned task
            before using a substitute. Approval applies only to this invocation. Silence, previous permission
            and retries grant no approval. Higher-priority rules and host permissions still apply.
            If blocked, report the missing role and ask a direct permission question in the chat.
            Wait for the user's reply without completing the delegated task or giving its answer.
            Include the required usage report below even when you stop before the first assignment.

            ## Executor selection and scheduling
            {PoolPolicy(settings)}

            ## Routing
            1. Give `orchestrator` the goal, root, constraints, evidence, excluded paths and completion
               criteria. Ask for a plan with checks and ownership, then wait. The parent dispatches
               every other role. For plan-only and read-only requests, keep all roles read-only. Have
               the planner outline the approach, the light worker gather evidence, the executor analyze
               feasibility or draft the requested result, and the reviewer independently validate it.
            2. Give `orch_light` a narrow lookup, extraction, or allowed reversible mechanical edit.
               Assign implementation, debugging and engineering judgment to the selected executor profiles
               as the scope allows. Give each worker a precise task, allowed files and checks, and tell it to
               preserve others' work. Follow the scheduling limits above. Do not duplicate their edits.
            3. Inspect actual results. For a fixable failure send evidence to the same worker.
               After two failed attempts on a step, or immediately on an unexpected interface,
               scope change or design issue, send evidence back to the planner. Ask for a revised
               plan from the current state. Allow one replan and one revised attempt per step.
               Stop as BLOCKED for denied permissions, missing requirements or exhausted retries.
            4. Run permitted checks and request a fresh read-only `orch_review` for every result.
               Give it the user's goal and actual evidence, including any diff and check results.
               For FIX, allow one bounded correction, rerun checks and spawn a fresh read-only `orch_review`
               for a new verdict.
               Stop if still unresolved. Never claim success on missing evidence or a BLOCKED verdict.
            5. Deliver one concise answer in the user's language. Identify the agents actually
               used, changes, checks and gaps. Distinguish requested models from verified ones.
               Close finished workers when supported. Do not change settings or publish.

            ## Required usage report
            Only when this skill is active, end every final answer, including BLOCKED, failure, refusal and permission requests,
            with one usage line. Send the same status before waiting for a tool-based approval.
            Count only distinct verified named profiles that actually performed assigned work during this invocation.
            Count the four base roles only once each. The executor role is complete only if all selected slots worked.
            Readiness, attempted spawns, substitute agents and retries do not increase the count.
            Never present a missing or unverified profile as used. List any verified roles and any approved substitutes
            separately in the answer. Usage describes participation, not whether the task succeeded.

            - All four worked: `Orchestrator: YES | 4/4`
            - One to three worked: `Orchestrator: PARTIAL | n/4` (replace n with the count)
            - No verified role worked, including when preflight stops the run: `Orchestrator: NO | 0/4`

            Append ` | Executors: used/selected | peak: observed/{settings.MaxConcurrent}` to that same line.
            Count distinct executor slots that actually worked, not configured capacity or retry attempts.
            List each used executor name and its verified model and effort in the answer. State any skipped
            assignments. Use 0 selected before selection and "unknown" for an unobserved peak. Never infer
            the peak from the limit. Measure peak by overlapping assignment intervals from host dispatch
            to completion. Exclude idle threads and readiness probes. If the host only shows open threads
            or incomplete timing, report peak: unknown/{settings.MaxConcurrent}. Do not count the planner,
            light worker or reviewer as executors.

            """;
        return files;
    }
}
