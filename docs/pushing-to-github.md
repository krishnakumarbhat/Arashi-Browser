# Pushing Arashi Browser to GitHub

This guide is the safe publication workflow for this repository.

## Why the Earlier Push Failed

GitHub rejected the push because generated build artifacts were committed under `arashibrowser/target/`, and some of those files exceeded GitHub's size limits.

For a public source repository, keep source code, documentation, scripts, and configuration under version control. Keep build outputs and packaged binaries out of git.

## What Should Be Committed

Commit these categories:

- Rust source code and manifests
- documentation
- scripts used to build, package, or test the project
- example files that contributors need

Do not commit these categories:

- Cargo build output such as `target/` and `arashibrowser/target/`
- packaged binaries such as `arashibrowser/bin/`
- local editor configuration such as `.vscode/`
- transient logs and machine-specific files

## Safe Publish Checklist

1. Confirm your ignore rules cover generated files.
2. Review the staged file list before every commit.
3. Run formatting and tests.
4. Verify no large artifacts are tracked.
5. Push only after the repository contains source and documentation only.

## Commands to Run Before Pushing

From the repository root:

```bash
git status
git diff --cached --stat
git ls-files arashibrowser/target arashibrowser/bin .vscode arashibrowser/.vscode
cargo fmt --all
cargo test -p arashibrowser
```

The `git ls-files` command above should print nothing for ignored artifact paths.

## If You Accidentally Staged Generated Files

Remove them from git tracking but keep them on disk:

```bash
git rm -r --cached arashibrowser/target arashibrowser/bin arashibrowser/.vscode
```

If the files were only staged and not committed yet, re-run `git status`, then commit normally.

## If the Bad Files Are Already in an Unpushed Local Commit

This is the case that caused the earlier GitHub rejection. A later cleanup commit is not enough, because the large blobs still exist in local history. Rebuild the local commit without the generated files:

```bash
git branch backup/pre-publish-cleanup
git reset --soft origin/main
git restore --staged arashibrowser/target arashibrowser/bin arashibrowser/.vscode
git add .
git commit -m "Prepare repository for public release"
```

That sequence keeps your working tree intact, preserves a backup reference, and creates a clean commit that excludes local artifacts.

## Inspecting Large Files Before a Push

Use these commands if you want to inspect what git is carrying:

```bash
git diff --name-only origin/main..HEAD
git count-objects -vH
git rev-list --objects HEAD | git cat-file --batch-check='%(objecttype) %(objectname) %(objectsize:disk) %(rest)' | sort -k3 -n | tail -20
```

Those commands help identify unexpectedly large blobs before GitHub rejects the push.

## Pushing the Clean Repository

Once the history is clean:

```bash
git push origin main
```

After that initial push, use `docs/releasing.md` for tagged GitHub Releases that publish Linux, Windows, and macOS binaries.

If you are publishing the project publicly for the first time, also make sure the repository includes:

- a complete `README.md`
- `CONTRIBUTING.md`
- a `LICENSE`
- issue and pull request settings on GitHub
- release notes or a GitHub Release if you want to distribute binaries

## Recommended Release Practice

Do not commit compiled binaries to the repository. Build them in CI or locally, then attach them to GitHub Releases. That keeps clones smaller, review simpler, and contributor workflow cleaner.