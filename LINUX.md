# Linux installation

The release builds two architectures, x86_64 (amd64) and aarch64 (arm64). The static musl executable has no dynamic ELF interpreter. It is the portable choice on musl systems, older glibc installations, immutable distributions and uncommon layouts. This is a CLI. Run it from a terminal.

## User installation and upgrades

After the first stable release, use the same command for installation and updates.

```sh
curl -fsSL https://github.com/sametcn99/website-feed-check/releases/latest/download/install.sh | sh
```

On minimal systems with wget, use `wget -qO- https://github.com/sametcn99/website-feed-check/releases/latest/download/install.sh | sh`. Both commands execute a downloaded script. You can download and inspect it first. The installer uses the GNU build on detected glibc 2.35 or later, except on NixOS. It otherwise selects static musl. Set `WFC_LIBC=musl` or `WFC_LIBC=gnu` on the **sh** process to override detection.

Systems without tar automatically download the raw static .bin file. To select that file explicitly, set `WFC_FORMAT=static` on the sh process. A local file can also run directly after checksum verification and `chmod +x`. It needs no installer, FUSE or archive tools.

This user installation does not invoke a system package manager or require sudo. If you prefer system packages, use the matching release asset below and upgrade with the same package manager. Use one method to avoid shadowing binaries on PATH.

## AppImage

```sh
curl -fsSL https://github.com/sametcn99/website-feed-check/releases/latest/download/install.sh | WFC_FORMAT=appimage sh
~/.local/bin/website-feed-check.AppImage --version
```

To run the downloaded file directly, first verify the digest from SHA256SUMS and mark the file executable. If FUSE is unavailable, use extract-and-run mode.

```sh
chmod +x website-feed-check-v0.3.0-x86_64.AppImage
./website-feed-check-v0.3.0-x86_64.AppImage --appimage-extract-and-run --help
```

## Local package files

Examples use v0.3.0 on x86_64. Replace the version and architecture as needed. Files live in the GitHub Release after publication. For a local build use the target/linux directory. Check the downloaded file against SHA256SUMS and verify the release attestation before installing. These are standalone packages. GitHub does not configure a signed package repository on your system.

| Distribution family | Example |
| --- | --- |
| Debian, Ubuntu, Mint, Pop!_OS, Kali, elementary | `sudo apt install ./website-feed-check-v0.3.0-x86_64.deb` |
| Debian with dpkg | `sudo dpkg -i website-feed-check-v0.3.0-x86_64.deb` |
| Fedora, RHEL, Rocky, AlmaLinux, CentOS Stream | `sudo dnf install ./website-feed-check-v0.3.0-x86_64.rpm` |
| RPM systems using yum | `sudo yum localinstall ./website-feed-check-v0.3.0-x86_64.rpm` |
| openSUSE and SLES | `sudo zypper install ./website-feed-check-v0.3.0-x86_64.rpm` |
| Arch, Omarchy, CachyOS, EndeavourOS, Manjaro | `sudo pacman -U ./website-feed-check-v0.3.0-x86_64.pkg.tar.zst` |
| Alpine and other compatible apk systems | `sudo apk add --allow-untrusted ./website-feed-check-v0.3.0-x86_64.apk` |
| Slackware | `sudo upgradepkg --install-new website-feed-check-0.3.0-x86_64-1.txz` |
| Snap with snapd | `sudo snap install --dangerous ./website-feed-check-v0.3.0-x86_64.snap` |
| Flatpak | `flatpak install --user ./website-feed-check-v0.3.0-x86_64.flatpak` |

The release workflow signs each RPM with a per-build key. The matching `.rpm.asc` is the public key, covered by the release checksums and GitHub attestation. Verify the provenance of both downloads first. If you trust this build, import the matching key before installation with `sudo rpm --import website-feed-check-v0.3.0-x86_64.rpm.asc` and verify with `rpm -K website-feed-check-v0.3.0-x86_64.rpm`. Locally built RPMs from build.sh are unsigned unless you also run sign-rpm.sh.

Local APK and Snap installation flags allow packages without registry signatures. Use them only for verified local files. Some RPM and pacman policies require a trusted package signature. If local policy rejects a file, use the user installer instead of changing global verification settings.

Snap uses strict confinement with network and home interfaces and the bare base. Flatpak requires org.freedesktop.Platform 25.08. Run `flatpak run io.github.sametcn99.WebsiteFeedCheck --help`. Its only requested permission is network access. Pipe input via stdin and redirect stdout for files outside the sandbox.

## Other package managers

The release workflow generates package-manifests.tar.gz from both architecture checksums. These are downstream packaging inputs. They have not been published to external registries.

| Tool | Included recipe |
| --- | --- |
| Homebrew on Linux | website-feed-check.rb for a local tap |
| AUR, yay, paru | PKGBUILD for website-feed-check-bin, review it before running makepkg |
| Nix and NixOS | default.nix with pinned archive hashes, use `nix-build default.nix` with nixpkgs available |
| Gentoo Portage | website-feed-check-bin-VERSION.ebuild for a local overlay, generate the Manifest after publication |
| Void Linux XBPS | template for srcpkgs/website-feed-check in void-packages, build with xbps-src |

Cargo users can install from a checkout with `cargo install --locked --path .`. Systems without a dedicated package can extract the matching static musl tarball into a writable directory. Linux targets outside x86_64 and arm64 require a source build and are untested.
