# Contributing to Arashi Browser

Arashi Browser is a Rust desktop application with a privacy-first, local-first product direction. Contributions should improve the browser without weakening that stance.

## Before You Start

- Open an issue or discussion before starting large features, architectural changes, or broad UI rewrites.
- Keep pull requests focused. Small, reviewable changes are easier to merge and less likely to regress the app.
- If you are fixing a bug, include clear reproduction steps and the scope of the fix.

## Development Environment

- Rust stable toolchain with `cargo`.
- Platform GUI dependencies required by `eframe`.
- On Linux, make sure the machine has the graphics and window-system libraries needed for Wayland or X11 builds.
- Optional: `cargo xwin` if you are working on Windows packaging.

## Repository Layout

- `Cargo.toml`: root workspace entry and default binary target.
- `arashibrowser/crates/arashi-core/`: shared manifest, privacy, workflow, and agent logic.
- `arashibrowser/crates/arashibrowser/`: desktop application, GUI shell, runtime logic, memory, profile, and task handling.
- `arashibrowser/docs/upstream-reference.md`: preserved design and product reference notes.
- `arashibrowser/scripts/package-binaries.sh`: local packaging helper for release artifacts.

## Local Setup

From the repository root:

```bash
cargo fmt --all
cargo test -p arashibrowser
cargo run -p arashibrowser
```

From inside `arashibrowser/`:

```bash
cargo fmt
cargo test
cargo run -p arashibrowser
```

## Contribution Workflow

1. Start from an up-to-date `main` branch.
2. Create a short-lived feature branch.
3. Make the smallest change that solves the problem.
4. Add or update tests when behavior changes.
5. Update documentation when commands, setup, or user-facing behavior changes.
6. Run formatting and tests before opening a pull request.

## Code Standards

- Follow existing Rust style and crate boundaries.
- Prefer clear names and straightforward control flow over clever abstractions.
- Avoid unrelated refactors in the same pull request.
- Preserve privacy-first and local-first behavior unless the change explicitly discusses that tradeoff.
- Keep comments brief and only where they clarify non-obvious behavior.

## Testing Expectations

Before submitting a pull request, run the commands that apply to your change:

```bash
cargo fmt --all
cargo test -p arashibrowser
```

If you modify CLI flows or packaging behavior, include the exact commands you ran in the pull request description.

If you change the GUI, include screenshots or a short recording when practical.

## Generated Files

Do not commit generated output or local editor state. In this repository that includes:

- `target/`
- `arashibrowser/target/`
- `arashibrowser/bin/`
- `.vscode/`

If these files are already staged, remove them from git tracking before committing:

```bash
git rm -r --cached arashibrowser/target arashibrowser/bin arashibrowser/.vscode
```

## Pull Request Checklist

- The change is scoped to one problem.
- Formatting passes.
- Relevant tests pass.
- Documentation is updated when needed.
- Generated files are not included.
- The pull request explains the user-visible impact and any follow-up work.

## Reporting Bugs

Include the following when opening an issue:

- operating system and version
- Rust version if the issue is build-related
- exact commands run
- expected behavior
- actual behavior
- logs or screenshots if relevant

## Security Notes

Do not post sensitive security details publicly if the issue could expose users. If there is no dedicated private reporting channel yet, open a minimal issue asking for a maintainer contact path without disclosing exploit details.