use crate::{Config, network::Page};
use chrono::{DateTime, Utc};
use roxmltree::Node;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use url::Url;

#[derive(Default, Debug, Serialize, Deserialize)]
pub struct Entry {
    pub title: Option<String>,
    pub url: Option<String>,
    pub date: Option<String>,
}
#[derive(Default, Debug, Serialize, Deserialize)]
pub struct Health {
    pub latest: Option<String>,
    pub oldest: Option<String>,
    pub average_interval_seconds: Option<i64>,
    pub missing_dates: usize,
    pub future_dates: usize,
    pub missing_links: usize,
    pub duplicates: usize,
    pub language: Option<String>,
    pub content: String,
    pub podcast: bool,
    pub explicit: Option<String>,
    pub warnings: Vec<String>,
}
#[derive(Default, Debug)]
pub(crate) struct Parsed {
    pub format: String,
    pub title: Option<String>,
    pub count: usize,
    pub health: Health,
    pub preview: Vec<Entry>,
}
fn clean(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control() && !matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
        .take(200)
        .collect::<String>()
        .trim()
        .into()
}
fn text(v: Option<&str>) -> Option<String> {
    v.map(clean).filter(|s| !s.is_empty())
}
fn date(s: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(s)
        .or_else(|_| DateTime::parse_from_rfc2822(s))
        .ok()
        .map(|d| d.to_utc())
}
fn link(base: &Url, v: Option<&str>) -> Option<String> {
    let u = base.join(v.filter(|s| !s.trim().is_empty())?.trim()).ok()?;
    if !matches!(u.scheme(), "http" | "https") || !u.username().is_empty() || u.password().is_some()
    {
        return None;
    }
    Some(u.to_string())
}
#[derive(Default)]
struct Analyzer {
    feed: Parsed,
    ids: HashSet<String>,
    urls: HashSet<String>,
    dates: Vec<DateTime<Utc>>,
    full: usize,
    summaries: usize,
}
impl Analyzer {
    fn add(&mut self, item: Entry, id: Option<String>, full: bool, summary: bool, config: &Config) {
        let h = &mut self.feed.health;
        let duplicate_id = id.is_some_and(|s| !self.ids.insert(s));
        let duplicate_url = item
            .url
            .as_ref()
            .is_some_and(|url| !self.urls.insert(url.clone()));
        if duplicate_id || duplicate_url {
            h.duplicates += 1
        }
        if item.url.is_none() {
            h.missing_links += 1
        }
        if let Some(t) = item.date.as_deref().and_then(date) {
            self.dates.push(t)
        } else {
            h.missing_dates += 1
        }
        self.full += usize::from(full);
        self.summaries += usize::from(summary);
        self.feed.count += 1;
        if self.feed.preview.len() < config.entries {
            self.feed.preview.push(item)
        }
    }
    fn finish(mut self) -> Parsed {
        let h = &mut self.feed.health;
        let now = DateTime::<Utc>::from(std::time::SystemTime::now());
        self.dates.retain(|d| {
            if *d > now {
                h.future_dates += 1;
                false
            } else {
                true
            }
        });
        self.dates.sort_unstable();
        if let (Some(first), Some(last)) = (self.dates.first(), self.dates.last()) {
            h.latest = Some(last.to_rfc3339());
            h.oldest = Some(first.to_rfc3339());
            if self.dates.len() > 1 {
                h.average_interval_seconds =
                    Some((*last - *first).num_seconds() / (self.dates.len() as i64 - 1))
            }
        }
        h.content = match (self.full, self.summaries) {
            (0, 0) => "unknown",
            (0, _) => "summary",
            (n, _) if n == self.feed.count => "content",
            _ => "mixed",
        }
        .into();
        for (bad, msg) in [
            (self.feed.title.is_none(), "Missing feed title"),
            (self.feed.count == 0, "Empty feed"),
            (h.future_dates > 0, "Future dates excluded from statistics"),
            (h.missing_dates > 0, "Missing or invalid dates"),
            (h.missing_links > 0, "Missing article links"),
            (h.duplicates > 0, "Duplicate IDs or URLs"),
        ] {
            if bad {
                h.warnings.push(msg.into())
            }
        }
        self.feed
    }
}
fn child<'a, 'b>(n: Node<'a, 'b>, name: &str) -> Option<Node<'a, 'b>> {
    n.children().find(|c| {
        c.is_element()
            && c.tag_name().name() == name
            && c.tag_name().namespace() == n.tag_name().namespace()
    })
}
fn field(n: Node, name: &str) -> Option<String> {
    text(child(n, name)?.text())
}
pub(crate) fn parse(page: &Page, cfg: &Config) -> Option<Parsed> {
    let mut a = Analyzer::default();
    if page.body.trim_start().starts_with('{') {
        let j: serde_json::Value = serde_json::from_str(&page.body).ok()?;
        let version = j["version"].as_str()?;
        if !matches!(
            version,
            "https://jsonfeed.org/version/1" | "https://jsonfeed.org/version/1.1"
        ) {
            return None;
        }
        a.feed.format = "JSON Feed".into();
        a.feed.title = text(j["title"].as_str());
        a.feed.health.language = text(j["language"].as_str());
        for v in j["items"].as_array()? {
            if !v.is_object() {
                return None;
            }
            let item = Entry {
                title: text(v["title"].as_str()),
                url: link(&page.url, v["url"].as_str().or(v["external_url"].as_str())),
                date: text(v["date_published"].as_str().or(v["date_modified"].as_str())),
            };
            a.add(
                item,
                text(v["id"].as_str()),
                v["content_html"].is_string() || v["content_text"].is_string(),
                v["summary"].is_string(),
                cfg,
            );
        }
        return Some(a.finish());
    }
    let doc = roxmltree::Document::parse_with_options(
        &page.body,
        roxmltree::ParsingOptions {
            nodes_limit: 100_000,
            ..Default::default()
        },
    )
    .ok()?;
    let root = doc.root_element();
    let atom = "http://www.w3.org/2005/Atom";
    let rss = "http://purl.org/rss/1.0/";
    let (format, channel, parent, ns, name) =
        if root.has_tag_name("rss") && root.tag_name().namespace().is_none() {
            let c = child(root, "channel")?;
            ("RSS", c, c, None, "item")
        } else if root.has_tag_name((atom, "feed")) {
            ("Atom", root, root, Some(atom), "entry")
        } else if root.has_tag_name(("http://www.w3.org/1999/02/22-rdf-syntax-ns#", "RDF")) {
            (
                "RSS 1.0",
                root.children().find(|n| n.has_tag_name((rss, "channel")))?,
                root,
                Some(rss),
                "item",
            )
        } else {
            return None;
        };
    a.feed.format = format.into();
    a.feed.title = field(channel, "title");
    a.feed.health.language = field(channel, "language")
        .or_else(|| text(root.attribute(("http://www.w3.org/XML/1998/namespace", "lang"))));
    for n in channel.children().filter(|n| n.is_element()) {
        if n.tag_name()
            .namespace()
            .is_some_and(|s| s.contains("itunes.com") || s.contains("podcastindex.org"))
        {
            a.feed.health.podcast = true;
            if n.tag_name().name() == "explicit" {
                a.feed.health.explicit = text(n.text())
            }
        }
    }
    for n in parent
        .children()
        .filter(|n| n.has_tag_name(name) && n.tag_name().namespace() == ns)
    {
        let href = if ns == Some(atom) {
            n.children()
                .find(|c| {
                    c.has_tag_name((atom, "link"))
                        && c.attribute("rel").unwrap_or("alternate") == "alternate"
                })
                .and_then(|c| c.attribute("href"))
        } else {
            child(n, "link").and_then(|c| c.text())
        };
        let item = Entry {
            title: field(n, "title"),
            url: link(&page.url, href.filter(|s| !s.trim().is_empty())),
            date: field(n, "pubDate")
                .or_else(|| field(n, "published"))
                .or_else(|| field(n, "updated"))
                .or_else(|| {
                    text(
                        n.children()
                            .find(|c| c.has_tag_name(("http://purl.org/dc/elements/1.1/", "date")))?
                            .text(),
                    )
                }),
        };
        let full = child(n, "content").is_some()
            || n.children()
                .any(|c| c.has_tag_name(("http://purl.org/rss/1.0/modules/content/", "encoded")));
        a.add(
            item,
            field(n, "guid").or_else(|| field(n, "id")),
            full,
            child(n, "description").is_some() || child(n, "summary").is_some(),
            cfg,
        )
    }
    Some(a.finish())
}
