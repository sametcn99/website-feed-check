# Changelog

## 0.3.0

- Add an optional Rust HTTP API with bearer authentication, health checks and bounded concurrent discovery.
- Publish tested Linux amd64 and arm64 images to GHCR and attach portable Docker archives to releases.
- Add Docker Compose, a Render Blueprint and deployment instructions for VPS, Coolify and Dokploy.

## 0.2.0

- Add portable Linux installation, AppImage, Flatpak, Snap, DEB, RPM, APK, pacman and Slackware packages for x64 and ARM64.
- Generate Nix, Void and Gentoo recipes and test native packages in distribution containers.
- Add user-local install and update scripts with platform detection, version checks and SHA-256 verification.
- Add quick and deep discovery, parent and root fallback, external link reporting, JSON Feed and charset detection.
- Add strict health analysis, entry previews, podcast indicators and date statistics.
- Support batch input, OPML, CSV, JSON Lines, URL export, checkpoints, configuration and shell completions.
- Expose a Rust library, typed errors and output schema v1.
- Expand release automation to eight targets with archive checks, signed provenance and downstream package templates.
- Match Cargo metadata to the Unlicense file.

## 0.1.0

- Discover RSS, RSS 1.0 and Atom feeds from public HTTPS pages or direct feed URLs.
- Show feed titles, entry counts, discovery methods and verification results.
- Support JSON output and separate exit codes for incomplete searches and errors.
- Add versioned release packages for Linux, macOS and Windows on x64 and ARM64.
