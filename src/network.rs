use std::{
    collections::HashMap,
    io::Read,
    net::{IpAddr, ToSocketAddrs},
    time::{Duration, Instant},
};
use url::Url;

use crate::{Config, Error};
use std::sync::{Arc, Mutex};
const INVALID: Error = Error::InvalidUrl;
const BOT: &str = "WebsiteFeedCheck";
pub struct Page {
    pub url: Url,
    pub body: String,
    pub links: String,
}
pub fn address(raw: &str, base: Option<&Url>) -> Result<Url, Error> {
    let raw = raw.trim();
    if raw.is_empty() || raw.len() > 2048 || raw.contains('\\') || raw.chars().any(char::is_control)
    {
        return Err(INVALID);
    }
    let mut u = match base {
        Some(b) => b.join(raw),
        None if !raw.contains("://") => Url::parse(&format!("https://{raw}")),
        None => Url::parse(raw),
    }
    .map_err(|_| INVALID)?;
    let host = u.domain().ok_or(INVALID)?;
    if u.scheme() != "https"
        || u.port().is_some()
        || !u.username().is_empty()
        || u.password().is_some()
        || host.ends_with('.')
        || psl::domain_str(host).is_none()
        || !psl::suffix(host.as_bytes()).is_some_and(|s| s.is_known())
        || u.query_pairs().any(|(k, _)| {
            let key = k.to_ascii_lowercase();
            [
                "token",
                "password",
                "passwd",
                "pass",
                "apikey",
                "accesstoken",
                "authtoken",
                "accesskey",
                "secret",
                "credential",
                "key",
                "session",
                "auth",
                "signature",
            ]
            .iter()
            .any(|x| key.split(['-', '_', '.', '[', ']']).any(|part| part == *x))
                || matches!(
                    key.as_str(),
                    "sig" | "code" | "expires" | "jwt" | "hmac" | "policy"
                )
        })
    {
        return Err(INVALID);
    }
    u.set_fragment(None);
    if u.as_str().len() > 2048 {
        return Err(INVALID);
    }
    Ok(u)
}
pub fn same_site(a: &Url, b: &Url) -> bool {
    a.domain().and_then(psl::domain_str) == b.domain().and_then(psl::domain_str)
}
fn public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => {
            !v.is_private()
                && !v.is_loopback()
                && !v.is_link_local()
                && !v.is_documentation()
                && !matches!(
                    v.octets(),
                    [0 | 224..=255, ..]
                        | [100, 64..=127, ..]
                        | [192, 0, 0, _]
                        | [192, 88, 99, _]
                        | [198, 18..=19, ..]
                )
        }
        IpAddr::V6(v) => {
            matches!(v.segments(), [0x2000..=0x3fff, ..])
                && !matches!(
                    v.segments(),
                    [0x2001, 0..=0x1ff | 0xdb8, ..] | [0x2002, ..] | [0x3fff, ..]
                )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_private_targets() {
        for raw in [
            "http://example.com",
            "localhost",
            "127.0.0.1",
            "https://user@example.com",
            "example.com:8080",
            "https://example.com/?api_key=test",
            "https://[::1]",
            "file:///tmp/x",
        ] {
            assert!(address(raw, None).is_err(), "{raw}");
        }
        for ip in [
            "127.0.0.1",
            "10.0.0.1",
            "169.254.169.254",
            "100.64.0.1",
            "::1",
            "::ffff:127.0.0.1",
            "fc00::1",
            "fe80::1",
        ] {
            assert!(!public(ip.parse().unwrap()))
        }
    }
    #[test]
    fn robots_blocks_without_downloading() {
        let shared = Shared::default();
        let config = Config::default();
        let mut session = Session::new(&config, &shared);
        shared.rules.lock().unwrap().insert(
            "example.org".into(),
            "User-agent: *\nDisallow: /private".into(),
        );
        assert!(matches!(
            session.read(address("example.org/private", None).unwrap()),
            Err(Error::Blocked)
        ));
        assert_eq!(session.remaining, 14);
    }
}

#[derive(Default)]
pub(crate) struct Shared {
    rules: Mutex<HashMap<String, String>>,
    gates: Mutex<HashMap<String, Arc<Mutex<()>>>>,
}
pub struct Session<'a> {
    agent: ureq::Agent,
    #[cfg(test)]
    mock: Option<fn(&Url) -> ureq::Response>,
    config: &'a Config,
    shared: &'a Shared,
    pub remaining: u16,
    start: Instant,
    stopped: bool,
}
impl<'a> Session<'a> {
    pub fn new(config: &'a Config, shared: &'a Shared) -> Self {
        let agent = ureq::AgentBuilder::new()
            .redirects(0)
            .user_agent(concat!("WebsiteFeedCheck/", env!("CARGO_PKG_VERSION")))
            .resolver(|host: &str| Ok(host.to_socket_addrs()?.filter(|s| public(s.ip())).collect()))
            .build();
        Self {
            agent,
            #[cfg(test)]
            mock: None,
            config,
            shared,
            remaining: config.budget(),
            start: Instant::now(),
            stopped: false,
        }
    }
    pub fn read(&mut self, url: Url) -> Result<Page, Error> {
        self.fetch(url, false)
    }
    fn allowed(&mut self, url: &Url) -> Result<(), Error> {
        let host = url.domain().ok_or(INVALID)?;
        let cached = self.shared.rules.lock().unwrap().get(host).cloned();
        let rules = if let Some(r) = cached {
            r
        } else {
            let text = match self.fetch(url.join("/robots.txt").unwrap(), true) {
                Ok(p) => p.body,
                Err(Error::Http(404 | 410)) => String::new(),
                Err(e @ (Error::Limit | Error::Timeout | Error::Http(429))) => return Err(e),
                Err(_) => return Err(Error::Robots),
            };
            self.shared
                .rules
                .lock()
                .unwrap()
                .insert(host.into(), text.clone());
            text
        };
        if robotstxt::DefaultMatcher::default().one_agent_allowed_by_robots(
            &rules,
            BOT,
            url.as_str(),
        ) {
            Ok(())
        } else {
            Err(Error::Blocked)
        }
    }
    fn fetch(&mut self, mut url: Url, robots: bool) -> Result<Page, Error> {
        for _ in 0..=3 {
            if self.stopped || self.remaining == 0 {
                return Err(Error::Limit);
            }
            if !robots {
                self.allowed(&url)?
            }
            let domain = psl::domain_str(url.domain().ok_or(INVALID)?).ok_or(INVALID)?;
            let gate = self
                .shared
                .gates
                .lock()
                .unwrap()
                .entry(domain.into())
                .or_default()
                .clone();
            let _lock = gate.lock().unwrap();
            let res = self.request(&url)?;
            match res.status() {
                301 | 302 | 303 | 307 | 308 => {
                    let next = address(res.header("Location").ok_or(Error::Redirect)?, Some(&url))?;
                    if !same_site(&url, &next) && (robots || !self.config.include_external) {
                        return Err(Error::External);
                    }
                    url = next;
                    continue;
                }
                200 => {}
                n => return Err(Error::Http(n)),
            }
            let links = res.all("Link").join(",");
            let limit = if robots { 512 * 1024 } else { 2 * 1024 * 1024 };
            let content_type = res.header("Content-Type").unwrap_or_default().to_owned();
            let mut data = Vec::new();
            res.into_reader()
                .take(limit + 1)
                .read_to_end(&mut data)
                .map_err(io_error)?;
            if data.len() as u64 > limit {
                return Err(Error::Size);
            }
            let body = decode(&data, &content_type)?;
            return Ok(Page { url, links, body });
        }
        Err(Error::Redirect)
    }
    fn request(&mut self, url: &Url) -> Result<ureq::Response, Error> {
        let timeout = Duration::from_secs(self.config.timeout.unwrap_or(7));
        for attempt in 0..=self.config.retries {
            let left = (timeout
                * if self.config.mode == crate::Mode::Deep {
                    12
                } else {
                    4
                })
            .saturating_sub(self.start.elapsed());
            if left.is_zero() {
                return Err(Error::Timeout);
            }
            self.remaining = self.remaining.checked_sub(1).ok_or(Error::Limit)?;
            let request = self.agent.get(url.as_str()).timeout(timeout.min(left));
            #[cfg(test)]
            let result = match self.mock {
                Some(m) => Ok(m(url)),
                None => request.call(),
            };
            #[cfg(not(test))]
            let result = request.call();
            let response = match result {
                Ok(r) | Err(ureq::Error::Status(_, r)) => {
                    if r.status() == 429 || (r.status() >= 400 && r.header("Retry-After").is_some())
                    {
                        self.stopped = true;
                        return Err(Error::Http(r.status()));
                    }
                    if !matches!(r.status(), 502..=504) {
                        return Ok(r);
                    }
                    Err(Error::Http(r.status()))
                }
                Err(ureq::Error::Transport(e)) => {
                    use std::error::Error as _;
                    let timed = e
                        .source()
                        .and_then(|e| e.downcast_ref::<std::io::Error>())
                        .is_some_and(|e| e.kind() == std::io::ErrorKind::TimedOut);
                    Err(if timed {
                        Error::Timeout
                    } else {
                        Error::Transport
                    })
                }
            };
            if attempt == self.config.retries {
                return response;
            }
            std::thread::sleep(Duration::from_millis(250 << attempt));
        }
        unreachable!()
    }
}
fn io_error(e: std::io::Error) -> Error {
    if e.kind() == std::io::ErrorKind::TimedOut {
        Error::Timeout
    } else {
        Error::Transport
    }
}
fn decode(bytes: &[u8], content_type: &str) -> Result<String, Error> {
    use encoding_rs::{Encoding, UTF_8};
    let prefix = String::from_utf8_lossy(&bytes[..bytes.len().min(1024)]).to_ascii_lowercase();
    let header = content_type.to_ascii_lowercase();
    let label = header
        .split_once("charset=")
        .or_else(|| prefix.split_once("charset="))
        .or_else(|| prefix.strip_prefix("<?xml")?.split_once("encoding="))
        .map(|(_, v)| {
            v.trim_start_matches(['\'', '"', ' '])
                .split(['\'', '"', ';', ' ', '>'])
                .next()
                .unwrap_or_default()
        });
    let enc = if let Some((e, _)) = Encoding::for_bom(bytes) {
        e
    } else if let Some(label) = label {
        Encoding::for_label(label.as_bytes()).ok_or(Error::Encoding)?
    } else {
        UTF_8
    };
    let (s, _, bad) = enc.decode(bytes);
    if bad {
        Err(Error::Encoding)
    } else {
        Ok(s.into_owned())
    }
}

#[cfg(test)]
mod transport_tests {
    use super::*;
    #[test]
    fn redirects_respect_rules_and_cache() {
        let shared = Shared::default();
        let cfg = Config::default();
        let mut s = Session::new(&cfg, &shared);
        s.mock = Some(|u| match u.path() {
            "/robots.txt" => {
                ureq::Response::new(200, "OK", "User-agent: *\nDisallow: /hidden").unwrap()
            }
            "/start" => "HTTP/1.1 302 Found\r\nLocation: /hidden\r\n\r\n"
                .parse()
                .unwrap(),
            "/busy" => ureq::Response::new(429, "Busy", "").unwrap(),
            _ => panic!("unexpected {u}"),
        });
        assert!(matches!(
            s.read(address("example.org/start", None).unwrap()),
            Err(Error::Blocked)
        ));
        assert!(matches!(
            s.read(address("example.org/busy", None).unwrap()),
            Err(Error::Http(429))
        ));
        assert_eq!(s.remaining, 11);
        s.stopped = false;
        s.start -= Duration::from_secs(60);
        assert!(matches!(
            s.read(address("example.org/busy", None).unwrap()),
            Err(Error::Timeout)
        ));
    }
    #[test]
    fn normal_parameters_and_encodings() {
        assert!(address("example.org/?author=42&keyword=t", None).is_ok());
        assert!(address("example.org/?access_token=x", None).is_err());
        assert_eq!(
            decode(b"caf\xe9", "text/xml; charset=windows-1252").unwrap(),
            "café"
        );
        assert_eq!(decode(b"\xff", ""), Err(Error::Encoding));
    }
}
