# Release checklist

Use Semantic Versioning. Cargo.toml determines the CLI version and archive names. Update the package version, refresh Cargo.lock with `cargo check`, add a matching level-two heading in CHANGELOG.md and run the checks in README.md. Keep compatible additions under the existing JSON schema version. Bump schema_version when changing existing field types or semantics.

Once the reviewed files are committed and pushed to GitHub, run **Check and release** manually on the desired branch. This builds and tests the packages without publishing. Inspect the release-bundle artifact. The release job runs only for a pushed version tag matching Cargo.toml. For example, for version 0.3.0 use the following commands after reviewing the commit.

```sh
git tag -a v0.3.0 -m "Release v0.3.0"
git push origin v0.3.0
```

## Artifacts

The workflow targets x86_64 and aarch64 on Linux glibc, Linux musl, macOS and Windows MSVC. Every job tests the target and runs the extracted program to check its version. Tagged releases include eight platform archives, eighteen additional Linux files and two per-build RPM public keys, package-manifests.tar.gz, install.sh, install.ps1 and SHA256SUMS. Prerelease tags containing a hyphen are marked as prereleases.

The publish job requests GitHub artifact attestations using OIDC. It requires a repository with artifact attestations enabled and appropriate workflow permissions. Verify downloaded artifacts with `gh attestation verify ARCHIVE -R sametcn99/website-feed-check` and check the SHA-256 digest. See [GitHub’s attestation instructions](https://docs.github.com/en/actions/how-tos/secure-your-work/use-artifact-attestations/use-artifact-attestations). This covers release archives and checksums. No Apple notarization or Windows Authenticode certificate is configured.

## Downstream distribution

The Rust example `cargo run --locked --example distribution` reads GNU-style SHA256SUMS from the working directory and renders manifests against the package version and repository URL. The workflow runs this on the complete archive set. Check the archive URLs and hashes before submitting to independent package repositories.

- Homebrew uses website-feed-check.rb in a tap's Formula directory.
- Scoop uses website-feed-check.json in a bucket.
- AUR uses the binary PKGBUILD. Review it and generate .SRCINFO with makepkg before submission.
- WinGet uses the portable singleton YAML. Validate with winget validate before submission.
- For crates.io, inspect `cargo package --list` and run `cargo publish --dry-run --locked` from a clean checkout before a separate authorized publication.

None of these registry submissions run on tag push. Local packages and draft manifests do not establish availability on a registry.


## Installer checks

Keep the executable at the archive root and preserve the versioned asset names. Installers read the stable manifest via GitHub's [latest release asset URL](https://docs.github.com/en/repositories/releasing-projects-on-github/linking-to-releases). The actual archive request uses the exact version from the manifest. Prereleases are excluded. Before the first publication, use WFC_RELEASE_DIR to test an extracted release bundle offline. The checksum protects against corrupted downloads. To independently verify release provenance use GitHub attestations before running the installer.

The packaging matrix exercises the scripts with isolated installation directories. To run the Linux test locally use `sh tests/installer.sh target/packages/0.3.0/website-feed-check-v0.3.0-x86_64-unknown-linux-gnu.tar.gz 0.3.0`. On Windows run `./tests/installer.ps1 ARCHIVE.zip 0.3.0` in a fresh PowerShell process.


## Linux package builds

See [Linux installation](LINUX.md) for the distribution matrix. The native Linux jobs use the musl target as the payload for every additional package. For local builds, install the native Rust musl target and C compiler, curl, tar, jq, binutils, squashfs-tools, xz, flatpak, ostree, GnuPG and rpmsign. Run from the project root on x86_64 or aarch64.

```sh
cargo build --release --locked --target "$(uname -m)-unknown-linux-musl"
sh packaging/linux/tools.sh target/linux-tools
sh packaging/linux/build.sh target/linux-tools
sh packaging/linux/sign-rpm.sh target/linux/*.rpm
(cd target/linux && sha256sum website-feed-check-* > SHA256SUMS)
sh packaging/linux/test-distro.sh debian:stable-slim deb
```

The tools script checks pinned SHA-256 digests for [nFPM](https://nfpm.goreleaser.com/) and the [AppImage type 2 runtime](https://github.com/AppImage/type2-runtime). The build checks the static executable, runs the AppImage without FUSE, extracts the Snap, imports the Flatpak bundle into a temporary repository and compares the embedded binary. If Freedesktop Platform 25.08 is already installed it also runs the Flatpak build tree.

The distribution jobs install packages in disposable Docker containers with networking disabled. The Ubuntu runners provide build hosts. Package installations are tested separately on Debian, Ubuntu, Fedora, Rocky Linux, openSUSE, Arch and Alpine x86_64. ARM64 packages are built on native ARM64 runners. Nix, Void and Gentoo recipes are generated for downstream distribution. No store submission is automatic.

## Container publication

On each main push, pull request and manual run, native Linux amd64 and arm64 runners build the Dockerfile and run tests/api.sh. Release tags run those checks again. After the package tests and bundle succeed, the registry job publishes the exact tested images using the workflow token with packages write access. Stable tags publish VERSION, vVERSION and latest. Prereleases skip latest. The GitHub Release also includes two compressed docker save archives covered by SHA256SUMS and attestations.

On first publication check [package visibility](https://docs.github.com/en/packages/learn-github-packages/configuring-a-packages-access-control-and-visibility). Enable public access for anonymous pulls. Check both architectures with `docker buildx imagetools inspect ghcr.io/sametcn99/website-feed-check:0.3.0` and run [the API example](DOCKER.md) against a fresh pull. Update the pinned versions in compose.yaml and the guides for each stable release.
