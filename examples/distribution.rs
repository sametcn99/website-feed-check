//! Render downstream manifests from the checksums of a complete release.
use serde_json::json;
use std::{collections::HashMap, fs, io, path::Path};
const VERSION: &str = env!("CARGO_PKG_VERSION");
const REPO: &str = env!("CARGO_PKG_REPOSITORY");
const NAME: &str = env!("CARGO_PKG_NAME");
const DESC: &str = env!("CARGO_PKG_DESCRIPTION");
fn main() -> io::Result<()> {
    let sums = fs::read_to_string("SHA256SUMS")?;
    let hashes: HashMap<_, _> = sums
        .lines()
        .map(|row| {
            let (hash, name) = row.split_once("  ").expect("sha256sum format");
            assert!(hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()));
            (name, hash)
        })
        .collect();
    let out = Path::new("manifests");
    fs::create_dir_all(out)?;
    let release = format!("{REPO}/releases/download/v{VERSION}");
    let asset = |target: &str| {
        let ext = if target.contains("windows") {
            "zip"
        } else {
            "tar.gz"
        };
        let file = format!("{NAME}-v{VERSION}-{target}.{ext}");
        (format!("{release}/{file}"), hashes[file.as_str()])
    };
    let mut brew = format!(
        r#"class WebsiteFeedCheck < Formula
  desc "{DESC}"
  homepage "{REPO}"
  version "{VERSION}"
  license "Unlicense"
"#
    );
    for (os, triple) in [("macos", "apple-darwin"), ("linux", "unknown-linux-musl")] {
        brew.push_str(&format!("  on_{os} do\n"));
        for (cpu, arch) in [("arm", "aarch64"), ("intel", "x86_64")] {
            let (url, hash) = asset(&format!("{arch}-{triple}"));
            brew.push_str(&format!(
                "    on_{cpu} do\n      url \"{url}\"\n      sha256 \"{hash}\"\n    end\n"
            ));
        }
        brew.push_str("  end\n")
    }
    brew.push_str("  def install\n    bin.install \"website-feed-check\"\n  end\n  test do\n    assert_match version.to_s, shell_output(\"#{bin}/website-feed-check --version\")\n  end\nend\n");
    fs::write(out.join("website-feed-check.rb"), brew)?;
    let (win, xhash) = asset("x86_64-pc-windows-msvc");
    let (arm, ahash) = asset("aarch64-pc-windows-msvc");
    let scoop = json!({"version":VERSION,"description":DESC,"homepage":REPO,"license":"Unlicense","bin":"website-feed-check.exe","architecture":{"64bit":{"url":win,"hash":xhash},"arm64":{"url":arm,"hash":ahash}}});
    fs::write(
        out.join("website-feed-check.json"),
        serde_json::to_string_pretty(&scoop)?,
    )?;
    let winget = format!(
        r#"PackageIdentifier: sametcn99.website-feed-check
PackageVersion: {VERSION}
PackageLocale: en-US
Publisher: sametcn99
PackageName: website-feed-check
PackageUrl: {REPO}
License: Unlicense
ShortDescription: {DESC}
InstallerType: zip
NestedInstallerType: portable
NestedInstallerFiles:
  - RelativeFilePath: website-feed-check.exe
    PortableCommandAlias: website-feed-check
Installers:
  - Architecture: x64
    InstallerUrl: {win}
    InstallerSha256: {xhash}
  - Architecture: arm64
    InstallerUrl: {arm}
    InstallerSha256: {ahash}
ManifestType: singleton
ManifestVersion: 1.9.0
"#
    );
    fs::write(out.join("sametcn99.website-feed-check.yaml"), winget)?;
    let (linux, lhash) = asset("x86_64-unknown-linux-musl");
    let (linux_arm, lahash) = asset("aarch64-unknown-linux-musl");
    let render = |template: &str| {
        template
            .replace("@REPO@", REPO)
            .replace("@VERSION@", VERSION)
            .replace("@X64_URL@", &linux)
            .replace("@X64_SHA@", lhash)
            .replace("@ARM_URL@", &linux_arm)
            .replace("@ARM_SHA@", lahash)
    };
    fs::write(
        out.join("default.nix"),
        render(include_str!("../packaging/linux/default.nix.in")),
    )?;
    fs::write(
        out.join("template"),
        render(include_str!("../packaging/linux/void-template.in")),
    )?;
    if !VERSION.contains('-') {
        fs::write(
            out.join(format!("website-feed-check-bin-{VERSION}.ebuild")),
            render(include_str!(
                "../packaging/linux/website-feed-check-bin.ebuild.in"
            )),
        )?;
    }
    fs::write(
        out.join("PKGBUILD"),
        format!(
            r#"pkgname=website-feed-check-bin
pkgver={VERSION}
pkgrel=1
pkgdesc='{DESC}'
arch=('x86_64' 'aarch64')
url='{REPO}'
license=('Unlicense')
options=('!strip')
provides=('website-feed-check')
conflicts=('website-feed-check')
source_x86_64=('{linux}')
sha256sums_x86_64=('{lhash}')
source_aarch64=('{linux_arm}')
sha256sums_aarch64=('{lahash}')
package() {{
  install -Dm755 website-feed-check "$pkgdir/usr/bin/website-feed-check"
  install -Dm644 LICENSE "$pkgdir/usr/share/licenses/$pkgname/LICENSE"
}}
"#
        ),
    )
}
