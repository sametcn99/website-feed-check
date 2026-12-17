use crate::{
    Config, Entry, Error, Health, Mode,
    feed::parse,
    network::{Page, address, same_site},
};
use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use url::Url;

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone, Copy)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Verified,
    Invalid,
    Unavailable,
    Blocked,
    Skipped,
    Unhealthy,
}
#[derive(Debug, Serialize, Deserialize)]
pub struct Feed {
    pub url: String,
    pub source: String,
    pub status: Status,
    pub format: Option<String>,
    pub title: Option<String>,
    pub entries: Option<usize>,
    pub reason: Option<String>,
    pub error: Option<Error>,
    pub health: Option<Health>,
    pub preview: Vec<Entry>,
}
#[derive(Debug, Serialize, Deserialize)]
pub struct Report {
    pub schema_version: u8,
    pub url: String,
    pub checked: usize,
    pub requests: u16,
    pub partial: bool,
    pub feeds: Vec<Feed>,
    pub warnings: Vec<String>,
    pub attempts: Vec<String>,
}
impl Report {
    pub fn verified(&self) -> usize {
        self.feeds
            .iter()
            .filter(|f| f.status == Status::Verified)
            .count()
    }
    fn record(&mut self, page: &Page, source: &str, cfg: &Config) -> bool {
        let Some(data) = parse(page, cfg) else {
            return false;
        };
        let bad = cfg.strict && !data.health.warnings.is_empty();
        self.feeds.push(Feed {
            url: page.url.to_string(),
            source: source.into(),
            status: if bad {
                Status::Unhealthy
            } else {
                Status::Verified
            },
            format: Some(data.format),
            title: data.title,
            entries: Some(data.count),
            reason: bad.then(|| data.health.warnings.join(", ")),
            error: None,
            health: (cfg.health || cfg.strict).then_some(data.health),
            preview: data.preview,
        });
        true
    }
    fn failure(&mut self, url: &Url, source: &str, e: Error) {
        let status = match e {
            Error::Blocked => Status::Blocked,
            Error::External => Status::Skipped,
            Error::InvalidFeed => Status::Invalid,
            _ => Status::Unavailable,
        };
        self.partial |= status != Status::Invalid;
        self.feeds.push(Feed {
            url: url.to_string(),
            source: source.into(),
            status,
            format: None,
            title: None,
            entries: None,
            reason: Some(e.to_string()),
            error: Some(e),
            health: None,
            preview: vec![],
        })
    }
}
fn candidates(page: &Page) -> Vec<Url> {
    let doc = Html::parse_document(&page.body);
    let base = doc
        .select(&Selector::parse("base[href]").unwrap())
        .next()
        .and_then(|n| address(n.attr("href")?, Some(&page.url)).ok())
        .unwrap_or_else(|| page.url.clone());
    let mut links = Vec::new();
    let mut add = |raw: &str, hint: &str, base: &Url| {
        if links.len() >= 7 {
            return;
        }
        let Ok(u) = address(raw, Some(base)) else {
            return;
        };
        if u == page.url || links.contains(&u) {
            return;
        }
        let path = u.path().trim_end_matches('/').to_ascii_lowercase();
        let hint = hint.trim().to_ascii_lowercase();
        if path.contains("comments") || hint.contains("comments") {
            return;
        }
        if ["rss+xml", "atom+xml", "rdf+xml", "feed+json"]
            .iter()
            .any(|t| hint.contains(t))
            || hint
                .split(|c: char| !c.is_alphanumeric())
                .any(|w| matches!(w, "rss" | "rss2" | "atom"))
            || [
                "/feed.json",
                "/feed",
                "/rss",
                "/rss2",
                "/atom",
                "/index.xml",
                "feed.xml",
                "rss.xml",
                "atom.xml",
                ".atom",
                ".rss",
            ]
            .iter()
            .any(|p| path.ends_with(p))
            || u.query_pairs()
                .any(|(k, v)| k == "feed" && matches!(v.as_ref(), "rss" | "rss2" | "atom"))
        {
            links.push(u)
        }
    };
    for part in page.links.split(',') {
        if let Some((href, params)) = part
            .trim()
            .strip_prefix('<')
            .and_then(|p| p.split_once('>'))
            && params.to_ascii_lowercase().contains("alternate")
        {
            add(href, params, &page.url)
        }
    }
    for selector in ["link[rel~=alternate i][href]", "a[href]"] {
        for node in doc.select(&Selector::parse(selector).unwrap()) {
            let mut hint = String::new();
            for key in ["type", "title", "aria-label"] {
                hint.push_str(node.attr(key).unwrap_or(""));
                hint.push(' ')
            }
            hint.extend(node.text().flat_map(str::chars).take(128));
            add(node.attr("href").unwrap(), &hint, &base);
        }
    }
    links
}

fn paths(url: &Url, deep: bool) -> Vec<Url> {
    let mut root = url.join("/").unwrap();
    let mut base = url.clone();
    base.set_query(None);
    if !base.path().ends_with('/') {
        base.path_segments_mut().unwrap().push("");
    }
    let mut bases = vec![base.clone()];
    for _ in 0..3 {
        if base == root {
            break;
        }
        base = base.join("../").unwrap();
        bases.push(base.clone());
    }
    if !bases.contains(&root) {
        bases.push(root.clone())
    }
    let mut urls = vec![];
    // Reserve enough budget for the site root even for deeply nested articles.
    if bases.len() > 2 {
        bases.rotate_right(1);
    }
    for parts in [
        ["feed", "rss.xml", "atom.xml", "feed.xml"],
        ["rss", "index.xml", "feed.json", "atom"],
    ] {
        for b in &bases {
            for path in parts {
                urls.push(b.join(path).unwrap())
            }
        }
    }
    if deep {
        for path in [
            "feed/",
            "rss/",
            "?feed=rss2",
            "rss2.xml",
            "feed/atom",
            "feed/rss2",
            "feed.atom",
            "feed.rss",
            "feeds/posts/default",
            "index.atom",
        ] {
            urls.push(root.join(path).unwrap())
        }
        for section in ["blog", "news", "articles", "posts", "engineering"] {
            root.set_path(&format!("/{section}/"));
            for path in ["feed", "rss.xml", "atom.xml", "index.xml", "feed.xml"] {
                urls.push(root.join(path).unwrap())
            }
        }
    }
    urls
}

pub(crate) fn discover(
    input: Url,
    cfg: &Config,
    mut read: impl FnMut(Url) -> Result<Page, Error>,
) -> Result<Report, Error> {
    let page = read(input.clone())?;
    let mut r = Report {
        schema_version: 1,
        url: page.url.to_string(),
        checked: 1,
        requests: 0,
        partial: false,
        feeds: vec![],
        warnings: vec![],
        attempts: vec![input.to_string()],
    };
    if r.record(&page, "direct", cfg) {
        return Ok(r);
    }
    let start = page.body.trim_start_matches('\u{feff}').trim_start();
    if ["<rss", "<feed", "<rdf:RDF", "{"]
        .iter()
        .any(|s| start.starts_with(s))
        || start.starts_with("<?xml") && !start.contains("<html")
    {
        return Err(Error::InvalidFeed);
    }
    let mut seen = HashSet::from([input, page.url.clone()]);
    let mut queue = std::collections::VecDeque::from([(page, "page")]);
    let mut fallback = false;
    let root = queue[0].0.url.clone();
    let mut pending = std::collections::VecDeque::new();
    if cfg.mode == Mode::Deep {
        for path in ["/blog/", "/news/", "/articles/", "/posts/", "/engineering/"] {
            pending.push_back((root.join(path).unwrap(), "section"))
        }
    }
    loop {
        if let Some((doc, source)) = queue.pop_front() {
            let links = candidates(&doc);
            if links.len() > 6 {
                r.partial = true;
                r.warnings
                    .push(format!("Limited to six links on {}", doc.url))
            }
            for url in links.into_iter().take(6).rev() {
                pending.push_front((
                    url,
                    if source == "page" {
                        "advertised"
                    } else {
                        "section-link"
                    },
                ))
            }
        }
        if pending.is_empty()
            && !fallback
            && cfg.mode != Mode::Quick
            && (r.verified() == 0 || cfg.mode == Mode::Deep)
        {
            fallback = true;
            pending.extend(
                paths(&root, cfg.mode == Mode::Deep)
                    .into_iter()
                    .map(|u| (u, "common-path")),
            );
        }
        let Some((url, source)) = pending.pop_front() else {
            break;
        };
        if !seen.insert(url.clone()) {
            continue;
        }
        let guessed = matches!(source, "common-path" | "section");
        if !same_site(&root, &url) && !cfg.include_external {
            r.failure(&url, source, Error::External);
            continue;
        }
        r.attempts.push(url.to_string());
        r.checked += 1;
        match read(url.clone()) {
            Ok(doc) => {
                if url != doc.url && !seen.insert(doc.url.clone()) {
                    continue;
                }
                if r.record(&doc, source, cfg) {
                    if guessed && cfg.mode != Mode::Deep && r.verified() > 0 {
                        break;
                    }
                } else if source == "section" {
                    queue.push_back((doc, source))
                } else if !guessed {
                    r.failure(&url, source, Error::InvalidFeed)
                }
            }
            Err(Error::Http(404 | 410)) if guessed => {}
            Err(e) => {
                if guessed {
                    r.partial = true;
                    r.warnings.push(format!("{url} — {e}"))
                } else {
                    r.failure(&url, source, e)
                }
                if matches!(e, Error::Limit | Error::Timeout | Error::Http(429)) {
                    break;
                }
            }
        }
    }
    Ok(r)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn page(url: Url, text: &str) -> Page {
        Page {
            url,
            body: text.into(),
            links: String::new(),
        }
    }
    fn root() -> Url {
        address("example.org", None).unwrap()
    }
    const RSS: &str = "<rss><channel><title>A &amp; B</title><item/></channel></rss>";
    #[test]
    fn checks_direct_feeds() {
        for (xml, format) in [
            (RSS, "RSS"),
            (
                r#"<feed xmlns="http://www.w3.org/2005/Atom"><entry/></feed>"#,
                "Atom",
            ),
            (
                r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns="http://purl.org/rss/1.0/"><channel/><item/></rdf:RDF>"#,
                "RSS 1.0",
            ),
        ] {
            let r = discover(root(), &Config::default(), |u| Ok(page(u, xml))).unwrap();
            assert_eq!(r.checked, 1);
            assert_eq!(r.feeds[0].format.as_deref(), Some(format));
            assert_eq!(r.feeds[0].entries, Some(1));
        }
    }
    #[test]
    fn excludes_invalid_xml() {
        for xml in [
            "<rss/>",
            "<feed/>",
            "<rss><channel>",
            "<rss><channel/></rss><x/>",
        ] {
            assert!(discover(root(), &Config::default(), |u| Ok(page(u, xml))).is_err());
        }
    }
    #[test]
    fn advertised_links() {
        let r=discover(root(),&Config::default(),|u|match u.path(){
 "/"=>{let mut p=page(u,r#"<base href="/posts/"><link rel="alternate" type="application/rss+xml" href="all"><a href="all#x">RSS</a><a href="https://other.org/feed">RSS</a><a href="/bad">Atom</a>"#);
 p.links="</other>; rel=alternate; type=application/atom+xml".into();Ok(p)}
 "/posts/all"=>Ok(page(u,RSS)),
 "/bad"=>Ok(page(u,"<html/>")),
 "/other"=>Err(Error::Blocked),
 _=>panic!("unexpected {u}")
 }).unwrap();
        assert!(r.partial);
        assert_eq!(r.checked, 4);
        assert_eq!(r.feeds[0].status, Status::Blocked);
        assert_eq!(r.feeds[1].title.as_deref(), Some("A & B"));
        assert_eq!(r.feeds[2].status, Status::Skipped);
        assert_eq!(r.feeds[3].status, Status::Invalid);
    }
    #[test]
    fn probes_common_paths() {
        let r = discover(
            address("example.org/blog", None).unwrap(),
            &Config::default(),
            |u| match u.path() {
                "/blog" => Ok(page(u, "<html/>")),
                "/blog/feed" => Err(Error::Http(404)),
                "/blog/rss.xml" => Ok(page(u, RSS)),
                _ => panic!("unexpected {u}"),
            },
        )
        .unwrap();
        assert_eq!(r.checked, 3);
        assert!(!r.partial);
        assert_eq!(r.feeds[0].source, "common-path");
    }
}

#[cfg(test)]
mod scenarios {
    use super::*;
    fn run(
        input: &str,
        config: Config,
        fixture: impl Fn(&Url) -> Result<&'static str, Error>,
    ) -> Report {
        discover(address(input, None).unwrap(), &config, |url| {
            Ok(Page {
                body: fixture(&url)?.into(),
                url,
                links: String::new(),
            })
        })
        .unwrap()
    }
    const JSON: &str = r#"{"version":"https://jsonfeed.org/version/1.1","title":"New feed","items":[{"id":"1","url":"https://example.org/a","date_published":"2024-01-03T00:00:00Z"},{"id":"1","url":"https://example.org/a","date_published":"2024-01-01T00:00:00Z"},{"id":"3","date_modified":"2100-01-01T00:00:00Z"}]}"#;
    #[test]
    fn json_health_and_strict() {
        let r = run(
            "example.org",
            Config {
                strict: true,
                entries: 2,
                ..Config::default()
            },
            |_| Ok(JSON),
        );
        let f = &r.feeds[0];
        let h = f.health.as_ref().unwrap();
        assert_eq!(f.status, Status::Unhealthy);
        assert_eq!(f.preview.len(), 2);
        assert_eq!((h.duplicates, h.missing_links, h.future_dates), (1, 1, 1));
        assert_eq!(h.average_interval_seconds, Some(172800));
    }
    #[test]
    fn broken_link_and_article_fall_back_to_root() {
        let r = run("example.org/blog/article", Config::default(), |u| {
            match u.path() {
                "/blog/article" => {
                    Ok(r#"<?xml version="1.0"?><html><a href="/old">RSS</a></html>"#)
                }
                "/old" => Ok("obsolete"),
                "/feed" => Ok(JSON),
                _ => Err(Error::Http(404)),
            }
        });
        assert_eq!(r.verified(), 1);
        assert_eq!(r.feeds[0].status, Status::Invalid);
    }
    #[test]
    fn external_is_opt_in() {
        for include_external in [false, true] {
            let r = run(
                "example.org",
                Config {
                    include_external,
                    mode: Mode::Quick,
                    ..Config::default()
                },
                |u| match u.domain() {
                    Some("example.org") => Ok(
                        r#"<link rel="alternate" type="application/feed+json" href="https://other.org/posts">"#,
                    ),
                    Some("other.org") if include_external => Ok(JSON),
                    _ => panic!(),
                },
            );
            assert_eq!(r.partial, !include_external);
            assert_eq!(r.verified(), usize::from(include_external));
        }
    }
    #[test]
    fn deep_sections_and_budget() {
        let r = run(
            "example.org",
            Config {
                mode: Mode::Deep,
                ..Config::default()
            },
            |u| match u.path() {
                "/" => Ok("<html/>"),
                "/blog/" => Ok(r#"<a href="recent">RSS</a>"#),
                "/blog/recent" => Ok(JSON),
                _ => Err(Error::Limit),
            },
        );
        assert_eq!(r.verified(), 1);
        assert!(r.partial)
    }
    #[test]
    fn empty_channel_and_podcast() {
        let r = run(
            "example.org",
            Config {
                strict: true,
                ..Config::default()
            },
            |_| {
                Ok(
                    r#"<rss xmlns:itunes="http://www.itunes.com/dtds/podcast-1.0.dtd"><channel><itunes:explicit>yes</itunes:explicit></channel></rss>"#,
                )
            },
        );
        let h = r.feeds[0].health.as_ref().unwrap();
        assert!(h.podcast);
        assert_eq!(h.explicit.as_deref(), Some("yes"));
        assert_eq!(r.verified(), 0)
    }
}
