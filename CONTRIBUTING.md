# Contributing

Code style rules live in [.claude/CLAUDE.md](.claude/CLAUDE.md).

## Pull request checks

Every pull request must pass these checks, defined in `.github/workflows/ci.yml`. Run the commands before opening a PR:

```sh
# lint
cargo fmt --all --check
cargo clippy --all-targets --locked -- -D warnings  # also fails on missing doc comments

# tests
cargo test --locked --verbose

# rustdoc (broken intra-doc links and other doc warnings fail)
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --document-private-items --locked

# release build
cargo build --release --locked
./target/release/stow --help
```

## Changing the version

Every change that ships in a release bumps the version in each of these places, in the same pull request:

| File | What to change |
|------|----------------|
| `Cargo.toml` | `version` |
| `Cargo.lock` | The `stow` entry. Run `cargo build` and it updates itself. |
| `examples/ansible/roles/stow/defaults/main.yml` | `stow_version`, so the Ansible role installs the new release |

The release workflow reads the version from `Cargo.toml` and checks it against the tag. Nothing else in the repository holds a version number: the install steps in `examples/INSTALLATION.md` look up the latest release on their own. `tests/version.rs` fails if the Ansible role and `Cargo.toml` disagree, and `--locked` in CI does the same for `Cargo.lock`. If you add another place that names a version, add it to this table and to that test.

The Ansible role downloads the release that `stow_version` names, so it can't install the new version until that release is published (see below). The maintainer tags right after merge, which keeps the gap short.

## Releasing

Releases are built by `.github/workflows/release.yml` when a semver tag is pushed.

1. Bump the version everywhere it lives, as described in [Changing the version](#changing-the-version).
2. Merge to `main`, then tag and push: `git tag vX.Y.Z && git push origin vX.Y.Z`. The workflow fails if the tag and `Cargo.toml` version differ.
