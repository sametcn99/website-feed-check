use crate::{Format, Outcome};
use std::{
    collections::HashSet,
    io::{self, Write},
};
use website_feed_check::Status;

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
fn cell(v: &str) -> String {
    if v.trim_start().starts_with(['=', '+', '-', '@']) {
        format!("'{v}")
    } else {
        v.into()
    }
}
pub fn render(results: &[Outcome], fmt: &Format, color: bool) -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    if fmt.json {
        if results.len() == 1 {
            serde_json::to_writer_pretty(&mut out, &results[0])?
        } else {
            serde_json::to_writer_pretty(&mut out, results)?
        }
        writeln!(out)?;
    } else if fmt.jsonl {
        for r in results {
            serde_json::to_writer(&mut out, r)?;
            writeln!(out)?
        }
    } else if fmt.csv {
        let mut csv = csv::Writer::from_writer(&mut out);
        csv.write_record([
            "site",
            "url",
            "format",
            "status",
            "title",
            "entries",
            "reason",
            "partial",
            "latest",
            "duplicates",
            "missing_dates",
            "missing_links",
        ])?;
        for result in results {
            match result {
                Outcome::Failure { input, error, .. } => csv.write_record([
                    input.as_deref().unwrap_or(""),
                    "",
                    "",
                    "error",
                    "",
                    "",
                    error,
                    "true",
                    "",
                    "",
                    "",
                    "",
                ])?,
                Outcome::Success(r) => {
                    if r.feeds.is_empty() {
                        csv.write_record([
                            r.url.as_str(),
                            "",
                            "",
                            if r.partial { "incomplete" } else { "none" },
                            "",
                            "",
                            "",
                            &r.partial.to_string(),
                            "",
                            "",
                            "",
                            "",
                        ])?
                    }
                    for f in &r.feeds {
                        let h = f.health.as_ref();
                        csv.serialize((
                            &r.url,
                            &f.url,
                            &f.format,
                            f.status,
                            cell(f.title.as_deref().unwrap_or("")),
                            f.entries,
                            &f.reason,
                            r.partial,
                            h.and_then(|h| h.latest.as_ref()),
                            h.map(|h| h.duplicates),
                            h.map(|h| h.missing_dates),
                            h.map(|h| h.missing_links),
                        ))?;
                    }
                }
            }
        }
        csv.flush()?;
    } else if fmt.opml || fmt.urls_only {
        let mut seen = HashSet::new();
        if fmt.opml {
            writeln!(
                out,
                r#"<?xml version="1.0" encoding="UTF-8"?>
<opml version="2.0"><head><title>Website Feed Check</title></head><body>"#
            )?
        }
        for r in results {
            if let Outcome::Success(r) = r {
                for f in &r.feeds {
                    if f.status != Status::Verified || !seen.insert(&f.url) {
                        continue;
                    }
                    if fmt.opml {
                        let title = escape(f.title.as_deref().unwrap_or(&f.url));
                        let kind = if f.format.as_deref() == Some("JSON Feed") {
                            "json"
                        } else {
                            "rss"
                        };
                        writeln!(
                            out,
                            r#"  <outline type="{kind}" text="{title}" title="{title}" xmlUrl="{}"/>"#,
                            escape(&f.url)
                        )?
                    } else {
                        writeln!(out, "{}", f.url)?
                    }
                }
            }
        }
        if fmt.opml {
            writeln!(out, "</body></opml>")?
        }
    } else {
        for result in results {
            let r = match result {
                Outcome::Failure { input, error, .. } => {
                    writeln!(
                        out,
                        "{} · {error}",
                        input.as_deref().unwrap_or("Invalid input")
                    )?;
                    continue;
                }
                Outcome::Success(r) => r,
            };
            let (start, end) = if color {
                ("\x1b[1;36m", "\x1b[0m")
            } else {
                ("", "")
            };
            writeln!(
                out,
                "{start}{}{end}\n{} URL{} checked · {} requests · {} verified{}",
                r.url,
                r.checked,
                if r.checked == 1 { "" } else { "s" },
                r.requests,
                r.verified(),
                if r.partial {
                    " · incomplete search"
                } else {
                    ""
                }
            )?;
            for f in &r.feeds {
                writeln!(
                    out,
                    "\n{} · {} · {:?}\n  {}",
                    f.format.as_deref().unwrap_or("Feed link"),
                    f.source,
                    f.status,
                    f.url
                )?;
                if let Some(n) = f.entries {
                    writeln!(
                        out,
                        "  {} ({n} entries)",
                        f.title.as_deref().unwrap_or("Untitled")
                    )?
                }
                if let Some(reason) = &f.reason {
                    writeln!(out, "  {reason}")?
                }
                if let Some(h) = &f.health {
                    writeln!(
                        out,
                        "  Latest {} · oldest {} · mean interval {}\n  Missing dates {} · missing links {} · duplicates {}\n  Language {} · {}",
                        h.latest.as_deref().unwrap_or("unknown"),
                        h.oldest.as_deref().unwrap_or("unknown"),
                        h.average_interval_seconds
                            .map(|n| format!("{:.1} days", n as f64 / 86400.))
                            .unwrap_or("unknown".into()),
                        h.missing_dates,
                        h.missing_links,
                        h.duplicates,
                        h.language.as_deref().unwrap_or("unknown"),
                        h.content
                    )?;
                    if h.podcast {
                        writeln!(
                            out,
                            "  Podcast · explicit {}",
                            h.explicit.as_deref().unwrap_or("unknown")
                        )?
                    }
                    if f.reason.is_none() {
                        for warning in &h.warnings {
                            writeln!(out, "  ! {warning}")?
                        }
                    }
                }
                for e in &f.preview {
                    writeln!(
                        out,
                        "  - {} · {}\n    {}",
                        e.title.as_deref().unwrap_or("Untitled"),
                        e.date.as_deref().unwrap_or("undated"),
                        e.url.as_deref().unwrap_or("no link")
                    )?
                }
            }
            for warning in &r.warnings {
                writeln!(out, "Warning: {warning}")?
            }
            if !r.partial && r.verified() == 0 {
                writeln!(out, "No verified feed found.")?
            }
        }
    }
    Ok(out)
}
