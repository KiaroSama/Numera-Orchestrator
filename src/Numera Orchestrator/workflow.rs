use crate::model::Profile;
use crate::pool::{agent_name, select};

const DESCRIPTIONS: [&str; 4] = [
    "Plan the work and revise the plan if execution stalls. Use with the orchestrator skill.",
    "Implement a bounded change or assess feasibility within the assigned scope.",
    "Gather evidence or handle a routine, low-risk task.",
    "Independently review the result and its supporting evidence.",
];
const INSTRUCTIONS: [&str; 4] = [
    include_str!("templates/planner.txt"),
    include_str!("templates/executor.txt"),
    include_str!("templates/light.txt"),
    include_str!("templates/review.txt"),
];
const POLICY: &str = "skills/orchestrator/agents/openai.yaml";
const SKILL: &str = "skills/orchestrator/SKILL.md";

pub fn key(index: usize) -> String {
    agent_name(index as i64).unwrap_or_default()
}
pub fn name(i: usize) -> String {
    match i {
        0 => "Planner".into(),
        1 => "Executor 1".into(),
        2 => "Light worker".into(),
        3 => "Reviewer".into(),
        _ => format!("Executor {}", i - 2),
    }
}
pub fn files(count: usize) -> Vec<String> {
    if !(1..=crate::model::LIMIT).contains(&count) {
        return Vec::new();
    }
    (0..count + 3)
        .map(|i| format!("agents/{}.toml", key(i)))
        .chain([POLICY.into(), SKILL.into()])
        .collect()
}
fn pool(p: &Profile) -> Result<String, String> {
    let count = p.count();
    let cap = p.max_concurrent;
    let names = select(count as i64, p.auto_size, cap as i64, count as i64)?
        .into_iter()
        .map(agent_name)
        .collect::<Result<Vec<_>, _>>()?;
    let sizing = if p.auto_size {
        format!(
            "Auto sizing with a ceiling of {count}. Count distinct, useful execution packages in the approved plan. Select N = min({count}, max(1, package count)). Use the first N slots in order. Keep tightly coupled work in one package. Never inflate a task just to fill the pool."
        )
    } else {
        format!(
            "Manual sizing. Select exactly {count} executor profiles, even when they must run sequentially. Give each a distinct scoped responsibility, such as a separate edge case. If there is not enough meaningful work, stop and ask before reducing the count."
        )
    };
    let example = names
        .chunks(cap)
        .map(|batch| batch.join(" + "))
        .collect::<Vec<_>>()
        .join(" then ");
    Ok(format!(
        include_str!("templates/pool.txt"),
        sizing = sizing,
        keys = names.join(", "),
        cap = cap,
        example = example
    ))
}
pub fn render(p: &Profile) -> Result<Vec<(String, String)>, String> {
    if !p.valid_shape() {
        return Err("Invalid executor settings.".into());
    }
    let mut output = Vec::with_capacity(p.roles.len() + 2);
    let mut routes = Vec::with_capacity(p.roles.len());
    for (i, c) in p.roles.iter().enumerate() {
        let family = if i < 4 { i } else { 1 };
        let role = agent_name(i as i64)?;
        let title = name(i);
        routes.push(format!("- {title} → {role} ({}, {})", c.model, c.effort));
        let content = format!(
            include_str!("templates/role.toml.in"),
            key = role,
            name = title,
            description = DESCRIPTIONS[family],
            model = c.model,
            effort = c.effort,
            instructions = INSTRUCTIONS[family].trim_end()
        );
        output.push((format!("agents/{role}.toml"), content));
    }
    output.push((
        POLICY.to_owned(),
        format!(
            include_str!("templates/openai.yaml.in"),
            automatic = p.automatic
        ),
    ));
    output.push((
        SKILL.to_owned(),
        format!(
            include_str!("templates/skill.md.in"),
            routes = routes.join("\n"),
            policy = pool(p)?,
            cap = p.max_concurrent
        ),
    ));
    Ok(output)
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Catalog;
    #[test]
    fn templates_and_scheduling() -> Result<(), String> {
        let mut p = Profile::defaults(&Catalog::fallback());
        for count in 1..=16 {
            let e = p.roles[1].clone();
            p.roles.resize(count + 3, e);
            p.max_concurrent = count.min(3);
            for auto in [false, true] {
                p.auto_size = auto;
                let rendered = render(&p)?;
                assert_eq!(
                    files(count),
                    rendered.iter().map(|(k, _)| k.clone()).collect::<Vec<_>>()
                );
                let skill = &rendered[count + 4].1;
                assert!(skill.contains(if auto { "Auto sizing" } else { "Manual sizing" }));
                assert!(
                    skill.contains("explicit permission")
                        && skill.contains("only after verification")
                );
                let (_, reports) = skill
                    .split_once("\n## Token usage by agent\n")
                    .ok_or("Missing token usage section")?;
                let (tokens, participation) = reports
                    .split_once("\n## Required usage report\n")
                    .ok_or("Missing participation section after token usage")?;
                assert!(!tokens.contains("\n## "));
                for rule in [
                    "even if the invocation is blocked or fails",
                    "each observed child thread",
                    "every executor slot, retry",
                    "fresh\nreviewer",
                    "Keep probes out of the participation count",
                    "parent coordinator separately as a snapshot",
                    "`token_usage_record`",
                    "`root_turn_id`",
                    "`thread_id`",
                    "Deduplicate by `response_id`",
                    "input, cached input, output, and total tokens",
                    "Never add those subsets to the total or sum cumulative session counters",
                    "Mark missing values as unknown",
                    "incomplete records as partial",
                    "Never estimate token counts or disclose transcripts",
                    "last row must be **Grand total**",
                    "including the coordinator snapshot exactly once",
                    "Mark a column sum as partial",
                    "use unknown if no values are available",
                ] {
                    assert!(
                        tokens.contains(rule),
                        "Missing token reporting rule: {rule}"
                    );
                }
                assert!(
                    participation.contains("verified named profiles")
                        && participation.contains("Orchestrator: YES | 4/4")
                );
                assert!(skill.contains(&format!("peak: unknown/{}", p.max_concurrent)));
                if count == 6 {
                    assert!(skill.contains("orch_executor_3 then orch_executor_4"))
                }
            }
        }
        Ok(())
    }
}
