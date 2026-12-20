namespace Orchestrator;

internal static class Workflow
{
    public static readonly string[] Names = ["Planner", "Executor", "Light worker", "Reviewer"];
    public static readonly string[] Keys = ["orchestrator", "orch_executor", "orch_light", "orch_review"];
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
        ordered dependencies, acceptance checks, and separate assignments for orch_executor and orch_light.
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
        for (int i = 0; i < Keys.Length; i++)
        {
            var choice = settings.Roles[i];
            routes.Add($"- {Names[i]} → {Keys[i]} ({choice.Model}, {choice.Effort})");
            files[$"agents/{Keys[i]}.toml"] = $"""
                name = "{Keys[i]}"
                description = "{Descriptions[i]}"
                model = "{choice.Model}"
                model_reasoning_effort = "{choice.Effort}"
                developer_instructions = '''
                {Directions[i]}
                If asked for readiness only, acknowledge readiness and wait for the parent to release your assignment.
                While waiting, do not start work, use tools, or edit files.
                Follow the parent scope and approvals. Do not spawn more agents or publish.
                '''

                """;
        }
        var auto = settings.Automatic ? "true" : "false";
        files["skills/orchestrator/agents/openai.yaml"] = $$"""
            interface:
              display_name: "Orchestrator"
              short_description: "Plan, delegate, verify and recover with your model choices."
              default_prompt: "Use $orchestrator and its named agents to complete the following task."
            policy:
              allow_implicit_invocation: {{auto}}

            """;
        files["skills/orchestrator/SKILL.md"] = $"""
            ---
            name: orchestrator
            description: Coordinate Codex work with four named profiles. Use for Orchestrator requests and substantial multi-step changes. Respect requests for a plan or a report only.
            ---

            # Orchestrator
            You are the parent coordinator in the current Codex chat. Use native subagents.
            Do not call a second Codex process, change the chat model, or use an external provider.

            ## Personal roles
            {string.Join("\n", routes)}

            Use all four named profiles on every explicit `$orchestrator` invocation, including simple tasks.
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

            ## Routing
            1. Give `orchestrator` the goal, root, constraints, evidence, excluded paths and completion
               criteria. Ask for a plan with checks and ownership, then wait. The parent dispatches
               every other role. For plan-only and read-only requests, keep all roles read-only. Have
               the planner outline the approach, the light worker gather evidence, the executor analyze
               feasibility or draft the requested result, and the reviewer independently validate it.
            2. Give `orch_light` a narrow lookup, extraction, or allowed reversible mechanical edit.
               Assign implementation, debugging and engineering judgment to `orch_executor` as the
               scope allows. Give each worker a precise task, allowed files and checks, and tell it to
               preserve others' work. Serialize dependent or shared-file edits. Use at most two workers
               concurrently and only for independent, disjoint work. Do not duplicate their edits.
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
            Readiness, attempted spawns, substitute agents and retries do not increase the count.
            Never present a missing or unverified profile as used. List any verified roles and any approved substitutes
            separately in the answer. Usage describes participation, not whether the task succeeded.

            - All four worked: `Orchestrator: YES | 4/4`
            - One to three worked: `Orchestrator: PARTIAL | n/4` (replace n with the count)
            - No verified role worked, including when preflight stops the run: `Orchestrator: NO | 0/4`

            """;
        return files;
    }
}
