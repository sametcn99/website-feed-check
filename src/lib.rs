//! Local, bounded RSS, Atom and JSON Feed discovery.
//! ```no_run
//! let result = website_feed_check::FeedChecker::new().check("example.org")?;
//! for feed in result.feeds { println!("{}", feed.url); }
//! # Ok::<(), website_feed_check::Error>(())
//! ```
mod discovery;
mod feed;
mod network;
pub use discovery::{Feed, Report, Status};
pub use feed::{Entry, Health};
pub use network::address;
use network::{Session, Shared};
use serde::{Deserialize, Serialize};
use std::{fmt, sync::Arc};

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Quick,
    #[default]
    Normal,
    Deep,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub mode: Mode,
    pub include_external: bool,
    pub strict: bool,
    pub health: bool,
    pub entries: usize,
    pub max_requests: Option<u16>,
    pub timeout: Option<u64>,
    pub retries: u8,
}
impl Config {
    pub fn validate(&self) -> Result<(), Error> {
        if self.entries > 1000
            || self.retries > 3
            || !matches!(self.timeout.unwrap_or(7), 1..=120)
            || !matches!(self.max_requests.unwrap_or(14), 1..=200)
        {
            return Err(Error::Config);
        }
        Ok(())
    }
    pub fn budget(&self) -> u16 {
        self.max_requests
            .unwrap_or(if self.mode == Mode::Deep { 64 } else { 14 })
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "code", content = "status")]
pub enum Error {
    InvalidUrl,
    Config,
    Http(u16),
    Transport,
    Timeout,
    Limit,
    Redirect,
    External,
    Blocked,
    Robots,
    Size,
    Encoding,
    InvalidFeed,
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::InvalidUrl => {
                "Expected a public HTTPS URL without credentials, private parameters or custom ports"
            }
            Self::Config => {
                "Invalid configuration (entries 0–1000, retries 0–3, timeout 1–120, max_requests 1–200)"
            }
            Self::Http(code) => return write!(f, "HTTP {code}"),
            Self::Transport => "HTTPS request failed",
            Self::Timeout => "Time limit reached",
            Self::Limit => "Request limit reached",
            Self::Redirect => "Invalid or excessive redirects",
            Self::External => "External site skipped",
            Self::Blocked => "Blocked by robots.txt",
            Self::Robots => "Cannot read robots.txt",
            Self::Size => "Response too large",
            Self::Encoding => "Invalid or unsupported encoding",
            Self::InvalidFeed => "Invalid or unsupported feed",
        };
        f.write_str(message)
    }
}
impl std::error::Error for Error {}

#[derive(Clone, Default)]
pub struct FeedChecker {
    config: Config,
    shared: Arc<Shared>,
}
impl FeedChecker {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn with_config(config: Config) -> Result<Self, Error> {
        config.validate()?;
        Ok(Self {
            config,
            ..Self::default()
        })
    }
    pub fn check(&self, input: &str) -> Result<Report, Error> {
        let url = address(input, None)?;
        let mut session = Session::new(&self.config, &self.shared);
        let mut report = discovery::discover(url, &self.config, |url| session.read(url))?;
        report.requests = self.config.budget() - session.remaining;
        Ok(report)
    }
}
