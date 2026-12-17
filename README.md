# website-feed-check

A local Rust CLI and library for discovering RSS, Atom, RDF and JSON Feed subscriptions. Inspired by [CSBuddy’s URL checker](https://csbuddy.dev/bot). Requests go directly to the websites you choose. No web service, account or database is required.

## Self-host the HTTP API

Run the optional Rust API using [the Docker package](https://github.com/users/sametcn99/packages/container/package/website-feed-check) on Linux amd64 or arm64. See the [Docker and API guide](DOCKER.md) for authentication, requests, Compose, VPS, Coolify, Dokploy, Render and upgrades. The CLI runs independently.

```sh
export WFC_API_KEY=$(openssl rand -hex 32)
docker run -d --name feed-check -p 127.0.0.1:8080:8080 -e WFC_API_KEY ghcr.io/sametcn99/website-feed-check:0.3.0
curl -fsS http://127.0.0.1:8080/healthz
```

## Linux packages

See [Linux installation](LINUX.md) for the static musl build, AppImage, DEB, RPM, pacman, Alpine APK, Slackware TXZ, Snap, Flatpak and package recipes for Nix, Gentoo, Void, AUR and Homebrew.

## Install or update

After the first stable GitHub Release, use the same command to install or upgrade. No Rust toolchain or administrator account is required.

**Linux, macOS and Git Bash on Windows** (Unix requires sh, curl, tar, grep and sha256sum or shasum. Git Bash delegates to Windows PowerShell.)

```sh
curl -fsSL https://github.com/sametcn99/website-feed-check/releases/latest/download/install.sh | sh
```

**Native Windows PowerShell** (5.1 or 7)

```powershell
irm https://github.com/sametcn99/website-feed-check/releases/latest/download/install.ps1 | iex
```

These commands execute code from this project's latest stable release. You can also download and inspect [install.sh](install.sh) or [install.ps1](install.ps1) first. The installer reads SHA256SUMS, selects the native x64 or ARM64 package, compares numeric versions, verifies the archive digest, and checks the staged executable's version before replacing the old one. An equal or newer version skips the archive download. Running the command triggers the check. No background service is installed.

Linux uses static musl on older glibc, musl, NixOS and unrecognized environments. Set `WFC_FORMAT=appimage` on the installer to install an AppImage instead. Linux and macOS use `~/.local/bin` and add it to a supported shell startup file when missing. Restart the shell to apply this change. Windows uses `%LOCALAPPDATA%\Programs\website-feed-check` and updates the user PATH. Set `WFC_NO_PATH=1` to skip PATH changes or `WFC_INSTALL_DIR` to use a custom absolute directory without changing PATH. An existing version on PATH is checked when the default destination is empty. Other installation directories are never overwritten. If a package manager owns an earlier copy, check which command your shell selects.

For offline installation, put SHA256SUMS and the matching archive in a trusted directory. In a checkout with a locally packaged Linux build, for example, run:

```sh
WFC_RELEASE_DIR="$PWD/target/packages/0.3.0" sh install.sh
```

In PowerShell set `$env:WFC_RELEASE_DIR` to the directory containing the Windows ZIP and SHA256SUMS, then run `./install.ps1`. Clear the variable before checking GitHub again.

## Build from source

Build with current stable Rust. Run without installing using `cargo run --locked -- blog.rust-lang.org`, or install the local checkout.

```sh
cargo install --locked --path .
website-feed-check blog.rust-lang.org
website-feed-check blog.rust-lang.org --health --entries 3
website-feed-check https://blog.rust-lang.org/feed.xml --json
website-feed-check --help
```

For a packaged release, verify the archive against SHA256SUMS, extract it and place the executable on PATH. Windows uses `website-feed-check.exe`. The archives include completions for Bash, Zsh, Fish and PowerShell. You can regenerate them with `website-feed-check --completions bash` or another supported shell.

## Discovery

A direct feed is parsed first. HTML discovery uses alternate HTTP Link headers, HTML alternate links and anchors. Relative links respect the HTML base URL. Up to six distinct candidates per page are followed. Additional candidates make the result partial.

| Mode | Search | Default requests per input |
| --- | --- | ---: |
| `--quick` | Direct feed and advertised links only | 14 |
| Default | Also probe common paths when no candidate verifies, including after a broken link | 14 |
| `--deep` | Also visit blog, news, articles, posts and engineering sections and try extended feed paths | 64 |

Default paths include feed, rss.xml, atom.xml, feed.xml, rss, index.xml, feed.json and atom. The search considers the supplied path, up to three parent directories and the site root. Normal mode stops at the first verified guess. Deep mode keeps looking within budget. JavaScript is never executed.

External links are reported as skipped by default. Use `--include-external` to follow external feed links and redirects. This contacts additional sites. Robots redirects remain restricted to the same registered domain.

## Feed health

`--health` adds the earliest and most recent valid timestamps, mean interval, language, content indicators, podcast namespace detection, explicit flag, duplicate IDs or links, missing dates and missing links. A future date raises a warning and is excluded from date statistics. Unknown dates remain unknown. The interval is calculated from the available dated sample. Content fields indicate whether the feed supplies content or summaries, without estimating article completeness.

`--entries N` previews the first N items in feed order, up to 1000. `--strict` includes health checks and marks feeds with any warnings as unhealthy. This includes empty feeds and missing titles. Default verification checks parseable XML and recognizable feed structure or a supported JSON Feed 1 or 1.1 document. It does not test article reachability or certify standards conformance.

## Batch input and output

```sh
website-feed-check blog.rust-lang.org go.dev --json
website-feed-check --file sites.txt --concurrency 3 --jsonl
website-feed-check --file sites.txt --health --csv -o health.csv
website-feed-check --file sites.txt --opml -o subscriptions.opml
website-feed-check --input subscriptions.opml --health
website-feed-check --file sites.txt --resume scan.checkpoint --urls-only
printf 'blog.rust-lang.org\n' | website-feed-check --stdin --quick
```

Supply one URL per line, optionally with blank lines and whole-line # comments, or an OPML document. Nested outlines with xmlUrl are accepted. Input is also read from piped stdin when no positional URL or file is supplied. Batches preserve input order and buffer results until completion. Workers default to one, with a maximum of 16. Requests to the same registered domain are serialized. Robots rules are cached for the checker lifetime.

Use one output mode. JSON returns one object or a batch array. JSONL emits one object per input. CSV emits one row per feed or unmatched input. OPML and URLs-only export unique verified subscriptions. `-o` creates a new file and refuses to replace existing files. `--quiet` suppresses the batch summary, `--verbose` traces URLs to stderr, and `--no-color` or NO_COLOR disables color.

`--resume PATH` explicitly saves complete results to a local file. Reuse the same path, inputs, version and discovery configuration after interruption. Errors and partial reports are retried. Choose a fresh path for a fresh scan. Checkpoints contain URLs, titles and any requested previews. Treat them as private, trusted files. Only one process should write a given checkpoint.

### Automation

[JSON Schema v1](output.schema.json) defines reports and per-input errors. The checked count covers logical URLs, while requests includes robots lookups, redirects and retries. The attempts array lists attempted logical URLs. Check partial even when a feed was verified. Feed status values are verified, unhealthy, invalid, blocked, skipped and unavailable. Errors include a stable code and HTTP status when applicable. Argument parsing errors go to stderr.

| Exit | Meaning |
| --- | --- |
| 0 | Verified feed found for every input, or informational command |
| 1 | All completed without verified feeds |
| 2 | Invalid arguments, local I/O failure or all inputs failed |
| 3 | Incomplete search without a verified feed, or a mix of exit outcomes |

## Network and configuration

Use public HTTPS addresses without credentials, tokens, IP literals or custom ports. Submitted URLs may appear in shell history and process listings. Common secret parameters are rejected, but the CLI cannot detect every private URL. Destinations see your IP address.

The checker filters resolved addresses, follows up to three redirects per fetch and checks robots.txt for WebsiteFeedCheck. Missing robots.txt (404 or 410) permits access. Other robots failures stop that check. A 429 stops the search. Responses are limited to 2 MiB for content and 512 KiB for robots.txt. Encoding is selected from a BOM, declared charset, XML encoding or UTF-8.

Use `--config examples/check.toml` to load [settings](examples/check.toml). Numeric CLI options override file values. Flags enable optional checks. Set `--max-requests` from 1 to 200, `--timeout` from 1 to 120 seconds (default 7 per request), and `--retries` from 0 to 3 (default 0). Retries cover transport errors and HTTP 502–504 without Retry-After. Elapsed budget is four times the timeout, or twelve times in deep mode. System DNS, lock waits and local parsing can add time.

## Rust library

```rust
use website_feed_check::{Config, FeedChecker};

fn main() -> Result<(), website_feed_check::Error> {
    let checker = FeedChecker::with_config(Config {
        health: true,
        ..Config::default()
    })?;
    let report = checker.check("blog.rust-lang.org")?;
    for feed in report.feeds {
        println!("{:?} {}", feed.status, feed.url);
    }
    Ok(())
}
```

Use a local Cargo path dependency while developing. The blocking checker can be cloned to share per-domain request gates and robots rules.

## Development and releases

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --release --locked
cargo package --locked
```

Tests use offline fixtures and include snapshots. See [release instructions](RELEASING.md), [changelog](CHANGELOG.md) and [Unlicense](LICENSE).
