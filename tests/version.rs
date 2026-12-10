//! Checks that every file naming the release version agrees with `Cargo.toml`,
//! so a version bump cannot leave one of them behind.

/// The Ansible role's defaults, which name the release the role installs.
const ANSIBLE_DEFAULTS: &str = include_str!("../examples/ansible/roles/stow/defaults/main.yml");

#[test]
fn ansible_role_installs_the_cargo_version() {
    let expected = format!("stow_version: \"{}\"", env!("CARGO_PKG_VERSION"));
    assert!(
        ANSIBLE_DEFAULTS.lines().any(|line| line == expected),
        "examples/ansible/roles/stow/defaults/main.yml must contain `{expected}` to match Cargo.toml"
    );
}
