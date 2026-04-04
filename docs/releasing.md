# Releasing Arashi Browser

This repository is set up so GitHub Releases can publish source archives and platform binaries without committing build output to git.

## What GitHub Adds Automatically

When you push a version tag such as `v1.0.0`, GitHub automatically adds these source-code archives to the release page:

- Source code (`zip`)
- Source code (`tar.gz`)

You do not need to build those manually.

## What This Repository Builds Automatically

The workflow in `.github/workflows/release.yml` builds these binary assets when a `v*` tag is pushed:

- `arashibrowser-<version>-linux.tar.gz`
- `arashibrowser-<version>-windows.zip`
- `arashibrowser-<version>-macos.tar.gz`
- `SHA256SUMS.txt`

Each archive contains the compiled binary plus `README.md`, `CONTRIBUTING.md`, and `LICENSE`.

## Release Notes File

Release notes live in `docs/releases/` and should match the tag name. For example:

- tag: `v1.0.0`
- notes file: `docs/releases/v1.0.0.md`

The release workflow uses that markdown file as the release body.

## Release Steps

1. Make sure `main` is clean and pushed.
2. Confirm the version in Cargo metadata matches the release version.
3. Add or update the release notes file in `docs/releases/`.
4. Create an annotated tag.
5. Push `main` and the tag.
6. Wait for the GitHub Actions release workflow to finish.
7. Verify that the binary assets and source archives appear on the GitHub Release page.

## Commands

```bash
git push origin main
git tag -a v1.0.0 -m "Arashi Browser v1.0.0"
git push origin v1.0.0
```

## Notes About macOS and Windows Binaries

- The GitHub Actions runners build those assets on their native operating systems.
- The macOS and Windows binaries are not code-signed by this repository.
- If you later want signed binaries, notarization, installers, or `.dmg` and `.msi` packages, add a separate signing and packaging workflow.

## Local Packaging

For local manual packaging, use `arashibrowser/scripts/package-binaries.sh`. On Linux or macOS it packages the host build, and if `cargo-xwin` is installed it also packages a Windows binary.