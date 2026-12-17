mod output;
use clap::{Args, CommandFactory, Parser};
use clap_complete::Shell;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs,
    io::{self, IsTerminal, Read, Write},
    path::PathBuf,
    process::ExitCode,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};
use website_feed_check::{Config, Error, FeedChecker, Mode, Report};

#[derive(Args, Debug)]
#[group(multiple = false)]
struct Format {
    /// Structured report (array for batches)
    #[arg(long)]
    json: bool,
    /// One JSON object per input
    #[arg(long)]
    jsonl: bool,
    /// One CSV row per feed or unmatched input
    #[arg(long)]
    csv: bool,
    /// Export verified subscriptions
    #[arg(long)]
    opml: bool,
    /// Print unique verified URLs
    #[arg(long)]
    urls_only: bool,
}
#[derive(Parser, Debug)]
#[command(
    version,
    about,
    after_help = "Exit 0 verified, 1 no verified feed, 2 invalid input or request failure, 3 incomplete or mixed batch."
)]
struct Cli {
    /// Public HTTPS URLs or hostnames
    urls: Vec<String>,
    /// Text list or OPML file
    #[arg(short, long, visible_alias = "input")]
    file: Option<PathBuf>,
    /// Read a list or OPML from standard input
    #[arg(long)]
    stdin: bool,
    /// Check only explicitly linked candidates
    #[arg(long, conflicts_with = "deep")]
    quick: bool,
    /// Include sections and additional paths
    #[arg(long)]
    deep: bool,
    /// Follow external feed links and page redirects
    #[arg(long)]
    include_external: bool,
    /// Show feed quality and date statistics
    #[arg(long)]
    health: bool,
    /// Reject feeds with health warnings
    #[arg(long)]
    strict: bool,
    /// Preview the first N entries
    #[arg(long)]
    entries: Option<usize>,
    /// Per-input request budget including robots and redirects
    #[arg(long)]
    max_requests: Option<u16>,
    /// Per-request timeout in seconds
    #[arg(long)]
    timeout: Option<u64>,
    /// Retries on connection failures and HTTP 502–504
    #[arg(long)]
    retries: Option<u8>,
    /// Parallel workers (1–16)
    #[arg(long,default_value="1",value_parser=clap::value_parser!(u8).range(1..=16))]
    concurrency: u8,
    /// Read discovery settings from TOML
    #[arg(long)]
    config: Option<PathBuf>,
    /// Store and reuse completed reports in this local checkpoint
    #[arg(long)]
    resume: Option<PathBuf>,
    /// Generate a shell completion script and exit
    #[arg(long)]
    completions: Option<Shell>,
    #[command(flatten)]
    format: Format,
    /// Create a new output file
    #[arg(short, long)]
    output: Option<PathBuf>,
    /// Suppress batch summary
    #[arg(short, long, conflicts_with = "verbose")]
    quiet: bool,
    /// Trace checked URLs on stderr
    #[arg(short, long)]
    verbose: bool,
    /// Disable terminal colors
    #[arg(long)]
    no_color: bool,
}
#[derive(Serialize, Deserialize, Debug)]
#[serde(untagged)]
enum Outcome {
    Success(Box<Report>),
    Failure {
        schema_version: u8,
        input: Option<String>,
        error: String,
        detail: Error,
    },
}
impl Outcome {
    fn success(&self) -> bool {
        matches!(self,Self::Success(r) if r.verified()>0)
    }
    fn code(&self) -> u8 {
        match self {
            Self::Failure { .. } => 2,
            _ if self.success() => 0,
            Self::Success(r) if r.partial => 3,
            _ => 1,
        }
    }
}
fn inputs(content: &str) -> Result<Vec<String>, String> {
    let data = content.trim_start_matches('\u{feff}').trim();
    if data.starts_with('<') {
        let doc = roxmltree::Document::parse(data).map_err(|_| "Malformed OPML")?;
        if !doc.root_element().has_tag_name("opml") {
            return Err("Expected an OPML document".into());
        }
        return Ok(doc
            .descendants()
            .filter(|n| n.has_tag_name("outline"))
            .filter_map(|n| n.attribute("xmlUrl").or_else(|| n.attribute("xmlurl")))
            .map(str::to_owned)
            .collect());
    }
    Ok(data
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.starts_with('#'))
        .map(str::to_owned)
        .collect())
}
fn settings(cli: &Cli) -> Result<Config, String> {
    let mut cfg: Config = if let Some(p) = &cli.config {
        toml::from_str(&fs::read_to_string(p).map_err(|e| e.to_string())?)
            .map_err(|_| "Invalid TOML configuration")?
    } else {
        Config::default()
    };
    if cli.quick {
        cfg.mode = Mode::Quick
    } else if cli.deep {
        cfg.mode = Mode::Deep
    }
    cfg.include_external |= cli.include_external;
    cfg.strict |= cli.strict;
    cfg.health |= cli.health;
    cfg.entries = cli.entries.unwrap_or(cfg.entries);
    cfg.max_requests = cli.max_requests.or(cfg.max_requests);
    cfg.timeout = cli.timeout.or(cfg.timeout);
    cfg.retries = cli.retries.unwrap_or(cfg.retries);
    cfg.validate().map_err(|e| e.to_string())?;
    Ok(cfg)
}
fn batch(cli: &Cli, urls: &[String], config: Config) -> Result<Vec<Outcome>, String> {
    let mut saved = HashMap::new();
    let mut journal = None;
    if let Some(path) = &cli.resume {
        if Some(path) == cli.file.as_ref() || Some(path) == cli.config.as_ref() {
            return Err("Use a separate checkpoint file".into());
        }
        let file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .map_err(|e| e.to_string())?;
        let data = fs::read_to_string(path).map_err(|e| e.to_string())?;
        if !data.is_empty() && !data.ends_with('\n') {
            return Err(
                "Checkpoint ends in an incomplete line. Preserve a copy before repairing it."
                    .into(),
            );
        }
        for line in data.lines() {
            let (key, r): (String, Report) =
                serde_json::from_str(line).map_err(|_| "Invalid checkpoint")?;
            saved.insert(key, r);
        }
        journal = Some(file);
    }
    let prefix = format!(
        "{}:{}",
        env!("CARGO_PKG_VERSION"),
        serde_json::to_string(&config).unwrap()
    );
    let checker = FeedChecker::with_config(config).map_err(|e| e.to_string())?;
    let queue = AtomicUsize::new(0);
    let saved = Mutex::new(saved);
    let (tx, rx) = std::sync::mpsc::channel();
    let mut results = Vec::new();
    std::thread::scope(|scope| -> Result<(), String> {
        for _ in 0..usize::from(cli.concurrency).min(urls.len()) {
            let (tx, queue, saved, checker, prefix) =
                (tx.clone(), &queue, &saved, &checker, &prefix);
            scope.spawn(move || {
                loop {
                    let i = queue.fetch_add(1, Ordering::Relaxed);
                    let Some(url) = urls.get(i) else { break };
                    let key = format!("{:x}", Sha256::digest(format!("{prefix}:{url}")));
                    let cached = saved.lock().unwrap().remove(&key);
                    let reused = cached.is_some();
                    let outcome = match cached.map(Ok).unwrap_or_else(|| checker.check(url)) {
                        Ok(r) => Outcome::Success(Box::new(r)),
                        Err(e) => Outcome::Failure {
                            schema_version: 1,
                            input: website_feed_check::address(url, None)
                                .ok()
                                .map(|u| u.to_string()),
                            error: e.to_string(),
                            detail: e,
                        },
                    };
                    if tx.send((i, key, reused, outcome)).is_err() {
                        break;
                    }
                }
            });
        }
        drop(tx);
        for (i, key, reused, outcome) in rx {
            if let Outcome::Success(r) = &outcome {
                if cli.verbose {
                    for u in &r.attempts {
                        eprintln!(
                            "[{}] {} {u}",
                            i + 1,
                            if reused { "cached" } else { "checked" }
                        )
                    }
                }
                if !reused
                    && !r.partial
                    && let Some(file) = &mut journal
                {
                    writeln!(file, "{}", serde_json::to_string(&(key, r)).unwrap())
                        .map_err(|e| e.to_string())?
                }
            }
            results.push((i, outcome))
        }
        Ok(())
    })?;
    results.sort_by_key(|(i, _)| *i);
    Ok(results.into_iter().map(|(_, r)| r).collect())
}
fn run(cli: &Cli) -> Result<u8, String> {
    if let Some(shell) = cli.completions {
        clap_complete::generate(
            shell,
            &mut Cli::command(),
            "website-feed-check",
            &mut io::stdout(),
        );
        return Ok(0);
    }
    let cfg = settings(cli)?;
    let mut urls = cli.urls.clone();
    if let Some(file) = &cli.file {
        urls.extend(inputs(
            &fs::read_to_string(file).map_err(|e| e.to_string())?,
        )?)
    }
    if cli.stdin || (urls.is_empty() && cli.file.is_none() && !io::stdin().is_terminal()) {
        let mut data = String::new();
        io::stdin()
            .read_to_string(&mut data)
            .map_err(|e| e.to_string())?;
        urls.extend(inputs(&data)?)
    }
    if urls.is_empty() {
        return Err("Supply a URL, --file or stdin. See --help.".into());
    }
    if cli
        .output
        .as_ref()
        .is_some_and(|p| p.exists() || Some(p) == cli.resume.as_ref())
    {
        return Err("Output must be a new file distinct from the checkpoint".into());
    }
    let results = batch(cli, &urls, cfg)?;
    let color = cli.output.is_none()
        && io::stdout().is_terminal()
        && !cli.no_color
        && std::env::var_os("NO_COLOR").is_none();
    let bytes = output::render(&results, &cli.format, color).map_err(|e| e.to_string())?;
    let write = if let Some(path) = &cli.output {
        fs::File::create_new(path).and_then(|mut f| f.write_all(&bytes))
    } else {
        io::stdout().write_all(&bytes)
    };
    if let Err(e) = write
        && e.kind() != io::ErrorKind::BrokenPipe
    {
        return Err(e.to_string());
    }
    let code = results[0].code();
    if results.len() > 1 && !cli.quiet {
        eprintln!(
            "{} inputs · {} with verified feeds · {} errors · {} incomplete",
            results.len(),
            results.iter().filter(|r| r.success()).count(),
            results.iter().filter(|r| r.code() == 2).count(),
            results
                .iter()
                .filter(|r| matches!(r,Outcome::Success(x) if x.partial))
                .count()
        )
    }
    Ok(if results.iter().all(|r| r.code() == code) {
        code
    } else {
        3
    })
}
fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(&cli) {
        Ok(n) => n.into(),
        Err(e) => {
            if cli.format.json || cli.format.jsonl {
                println!(
                    "{}",
                    serde_json::json!({"schema_version":1,"error":e,"detail":{"code":"usage"}})
                )
            } else {
                eprintln!("{e}")
            }
            2.into()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use website_feed_check::{Feed, Status};
    fn fixture() -> Report {
        serde_json::from_str(include_str!("../tests/snapshots/empty.json")).unwrap()
    }
    fn render(r: Report, args: &[&str]) -> String {
        let cli = Cli::parse_from(args);
        String::from_utf8(
            output::render(&[Outcome::Success(Box::new(r))], &cli.format, false).unwrap(),
        )
        .unwrap()
    }
    #[test]
    fn snapshots() {
        assert_eq!(
            render(fixture(), &["test", "--json"]),
            include_str!("../tests/snapshots/empty.json").replace("\r\n", "\n")
        );
        assert_eq!(
            render(fixture(), &["test"]),
            include_str!("../tests/snapshots/empty.txt").replace("\r\n", "\n")
        );
    }
    #[test]
    fn export_roundtrip() {
        let mut r = fixture();
        let u = "https://example.org/feed?a=1&b=2";
        for status in [Status::Verified, Status::Verified, Status::Skipped] {
            r.feeds.push(Feed {
                url: u.into(),
                source: "direct".into(),
                format: Some("RSS".into()),
                status,
                title: Some("=X & \"title\"".into()),
                entries: Some(4),
                reason: None,
                error: None,
                health: None,
                preview: vec![],
            })
        }
        let raw = serde_json::to_string(&r).unwrap();
        let copy = || serde_json::from_str(&raw).unwrap();
        let xml = render(copy(), &["test", "--opml"]);
        assert_eq!(inputs(&xml).unwrap(), [u]);
        assert_eq!(render(copy(), &["test", "--urls-only"]), format!("{u}\n"));
        let csv = render(copy(), &["test", "--csv"]);
        assert!(csv.contains("'=X"));
        assert_eq!(
            csv::Reader::from_reader(csv.as_bytes()).records().count(),
            3
        );
    }
    #[test]
    fn opml_folders() {
        assert_eq!(inputs(r#"<opml><body><outline text="group"><outline xmlUrl="https://example.org/feed"/></outline></body></opml>"#).unwrap(),["https://example.org/feed"]);
        assert!(inputs("<html/>").is_err())
    }
}
