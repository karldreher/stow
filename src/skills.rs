//! Agent skills compiled into the binary and served over MCP by [`crate::mcp`].
//!
//! Each skill is a single `SKILL.md` under `skills/<name>/` in the repository.
//! Compiling them in means an agent always learns the API of the exact server
//! build it is talking to.

use std::sync::OnceLock;

use sha2::{Digest, Sha256};

/// The `SKILL.md` sources, in the order they are listed.
const SOURCES: [&str; 2] = [
    include_str!("../skills/stow/SKILL.md"),
    include_str!("../skills/stow-hooks/SKILL.md"),
];

/// One served skill, parsed from its `SKILL.md`.
pub(crate) struct Skill {
    /// `skill://<name>/SKILL.md`, the skill's identity on this server.
    pub(crate) uri: String,
    /// `name` from the frontmatter; also the skill's path segment.
    pub(crate) name: &'static str,
    /// `description` from the frontmatter, which hosts use to decide when to
    /// load the skill.
    pub(crate) description: &'static str,
    /// The whole `SKILL.md`, frontmatter included.
    pub(crate) text: &'static str,
    /// `sha256:<hex>` of `text`, which hosts check after reading the file.
    pub(crate) digest: String,
}

/// Every served skill, parsed once on first use.
///
/// # Panics
///
/// Panics if a compiled-in `SKILL.md` has malformed frontmatter. The unit
/// tests parse every source, so this cannot happen in a tested build.
pub(crate) fn all() -> &'static [Skill] {
    static SKILLS: OnceLock<Vec<Skill>> = OnceLock::new();
    SKILLS.get_or_init(|| SOURCES.iter().map(|text| parse(text)).collect())
}

/// Finds the skill whose `SKILL.md` URI is `uri`.
pub(crate) fn find(uri: &str) -> Option<&'static Skill> {
    all().iter().find(|skill| skill.uri == uri)
}

/// Parses a `SKILL.md` with `name` and `description` frontmatter.
///
/// Only single-line `key: value` fields are accepted. The MCP Skills extension
/// requires hosts to compare the listed frontmatter field by field with the
/// file, so a field this parser skipped would fail that check. Rejecting it
/// here keeps the two in step.
///
/// # Panics
///
/// Panics if the frontmatter is missing, has a field other than `name` or
/// `description`, or lacks either of them.
fn parse(text: &'static str) -> Skill {
    let front = text
        .strip_prefix("---\n")
        .and_then(|rest| rest.split_once("\n---\n"))
        .map(|(front, _)| front)
        .expect("SKILL.md starts with --- frontmatter");
    let (mut name, mut description) = (None, None);
    for line in front.lines() {
        match line.split_once(": ") {
            Some(("name", value)) => name = Some(value),
            Some(("description", value)) => description = Some(value),
            _ => panic!("unsupported SKILL.md frontmatter line: {line:?}"),
        }
    }
    let name = name.expect("SKILL.md frontmatter has a name");
    let hash = Sha256::digest(text.as_bytes());
    Skill {
        uri: format!("skill://{name}/SKILL.md"),
        name,
        description: description.expect("SKILL.md frontmatter has a description"),
        text,
        digest: format!(
            "sha256:{}",
            hash.iter().map(|b| format!("{b:02x}")).collect::<String>()
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The Agent Skills naming rule: 1 to 64 lowercase letters, digits, and
    /// single hyphens, not starting or ending with a hyphen.
    fn valid_name(name: &str) -> bool {
        (1..=64).contains(&name.len())
            && name
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            && !name.starts_with('-')
            && !name.ends_with('-')
            && !name.contains("--")
    }

    #[test]
    fn every_source_parses_with_a_valid_name_and_description() {
        let names: Vec<_> = all().iter().map(|skill| skill.name).collect();
        assert_eq!(names, ["stow", "stow-hooks"]);
        for skill in all() {
            assert!(valid_name(skill.name), "{}", skill.name);
            assert!(
                (1..=1024).contains(&skill.description.len()),
                "{}",
                skill.name
            );
            assert_eq!(skill.uri, format!("skill://{}/SKILL.md", skill.name));
        }
    }

    #[test]
    fn digest_is_lowercase_sha256_hex_of_the_whole_file() {
        let skill = parse("---\nname: x\ndescription: y\n---\nbody\n");
        assert_eq!(skill.digest.len(), "sha256:".len() + 64);
        assert!(skill.digest.starts_with("sha256:"));
        assert!(
            skill.digest[7..]
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        );
    }

    #[test]
    fn find_matches_the_skill_md_uri_only() {
        assert_eq!(find("skill://stow/SKILL.md").unwrap().name, "stow");
        assert!(find("skill://stow").is_none());
        assert!(find("skill://missing/SKILL.md").is_none());
    }

    #[test]
    #[should_panic(expected = "unsupported SKILL.md frontmatter line")]
    fn extra_frontmatter_fields_are_rejected() {
        parse("---\nname: x\ndescription: y\nlicense: MIT\n---\n");
    }
}
