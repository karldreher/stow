//! The served skills stay in step with the binary: every `stow` command they
//! teach parses with the real CLI, and every JSON block is valid JSON.

use clap::Parser;
use stow::cli::Cli;

/// Every served `SKILL.md`, by name.
const SKILLS: [(&str, &str); 2] = [
    ("stow", include_str!("../skills/stow/SKILL.md")),
    ("stow-hooks", include_str!("../skills/stow-hooks/SKILL.md")),
];

/// Placeholders and shell variables in the skills, with sample values.
const SAMPLES: [(&str, &str); 9] = [
    ("<key>", "lock/build"),
    ("<token>", "agent-1"),
    ("<seconds>", "60"),
    ("<value>", "plan-b"),
    ("\"$2\"", "lock/build"),
    ("\"$3\"", "60"),
    ("\"${4:-300}\"", "300"),
    ("\"$owner\"", "claude-test"),
    ("\"$key\"", "lock/build"),
];

/// The contents of each fenced block tagged `lang`, one string per block.
fn blocks(text: &str, lang: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut current: Option<String> = None;
    for line in text.lines() {
        let trimmed = line.trim();
        match &mut current {
            None if trimmed == format!("```{lang}") => current = Some(String::new()),
            Some(_) if trimmed == "```" => found.extend(current.take()),
            Some(block) => {
                block.push_str(line);
                block.push('\n');
            }
            None => {}
        }
    }
    found
}

/// Every `stow ...` invocation in a shell block, cut at the end of its
/// shell command and with placeholders filled in.
fn stow_commands(block: &str) -> Vec<String> {
    let mut commands = Vec::new();
    for line in block.lines().filter(|line| !line.trim().starts_with('#')) {
        let mut rest = line;
        while let Some(at) = rest.find("stow ") {
            let starts_word = at == 0 || matches!(rest.as_bytes()[at - 1], b' ' | b'(');
            let tail = &rest[at..];
            let end = tail.find([';', ')', '|', '&']).unwrap_or(tail.len());
            if starts_word {
                let mut command = tail[..end].trim().to_string();
                for (placeholder, sample) in SAMPLES {
                    command = command.replace(placeholder, sample);
                }
                commands.push(command);
            }
            rest = &tail[end.max(1)..];
        }
    }
    commands
}

#[test]
fn every_stow_command_in_the_skills_parses() {
    let mut checked = 0;
    for (name, text) in SKILLS {
        for block in blocks(text, "sh") {
            for command in stow_commands(&block) {
                let args: Vec<&str> = command.split_whitespace().collect();
                if let Err(err) = Cli::try_parse_from(&args) {
                    panic!("{name}: `{command}` does not parse:\n{err}");
                }
                checked += 1;
            }
        }
    }
    assert!(checked >= 5, "only {checked} commands found");
}

#[test]
fn every_json_block_in_the_skills_is_valid() {
    for (name, text) in SKILLS {
        for block in blocks(text, "json") {
            let parsed: Result<serde_json::Value, _> = serde_json::from_str(&block);
            assert!(parsed.is_ok(), "{name}: {block}");
        }
    }
}
