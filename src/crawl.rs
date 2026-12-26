use std::collections::{HashSet, VecDeque};
use std::fmt;
use std::sync::LazyLock;
use std::time::Duration;

use dom_smoothie::dom_query::Document;
use regex::Regex;
use url::Url;

use crate::diagnostics::{Diagnostic, DiagnosticLevel, Diagnostics};
use crate::glob::matches_any_glob;
use crate::types::{Config, SitemapOrigin};
use crate::BoxError;

const DEFAULT_CONCURRENCY: usize = 5;
const DEFAULT_MAX_DEPTH: usize = 3;
const DEFAULT_UA: &str = concat!("Rustmark/", env!("CARGO_PKG_VERSION"));

#[derive(Debug, Clone)]
pub struct CrawlResult {
    pub url: String,
    pub html: String,
}

/// Thrown when a sitemap points off-origin and sitemapOrigin is "strict".
#[derive(Debug, Clone)]
pub struct ForeignSitemapError {
    message: String,
}

impl ForeignSitemapError {
    pub fn new(crawl_origin: &str, foreign: &[String]) -> Self {
        let sample = foreign
            .iter()
            .take(3)
            .cloned()
            .collect::<Vec<_>>()
            .join(", ");
        let more = if foreign.len() > 3 {
            format!(" (and {} more)", foreign.len() - 3)
        } else {
            String::new()
        };
        let message = format!(
            "Sitemap lists URLs on a different origin than the one being crawled.\n  Crawling: {crawl_origin}\n  Sitemap lists: {sample}{more}\n\n  Static site generators emit absolute production URLs, so crawling a local\n  server would mirror production instead of the build in front of you.\n  Use --sitemap-origin rewrite (the default) to point them at {crawl_origin},\n  or --no-sitemap to crawl by following links."
        );
        Self { message }
    }
}

impl fmt::Display for ForeignSitemapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ForeignSitemapError {}

static SITEMAP_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)<sitemap>\s*<loc>([^<]+)</loc>").unwrap());
static URL_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)<url>\s*<loc>([^<]+)</loc>").unwrap());
static ASSET_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\.(jpg|jpeg|png|gif|svg|webp|pdf|zip|css|js|ico|woff|woff2|ttf|eot|mp3|mp4|avi)$")
        .unwrap()
});

/// Fetch a single URL.
fn fetch_page(url: &str) -> Result<String, String> {
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(15))
        .user_agent(DEFAULT_UA)
        .redirects(10)
        .build();
    match agent.get(url).call() {
        Ok(resp) => {
            let ct = resp.header("content-type").unwrap_or("").to_string();
            if !ct.contains("text/html")
                && !ct.contains("text/xml")
                && !ct.contains("application/xml")
                && !ct.contains("application/xhtml")
            {
                return Err(format!("Not HTML: {ct} for {url}"));
            }
            resp.into_string().map_err(|e| e.to_string())
        }
        Err(ureq::Error::Status(code, _)) => Err(format!("HTTP {code} for {url}")),
        Err(e) => Err(e.to_string()),
    }
}

fn origin_of(url: &str) -> Option<String> {
    Url::parse(url)
        .ok()
        .map(|u| u.origin().ascii_serialization())
}

/// True when a URL sits on a different origin than the crawl.
fn is_foreign(url: &str, crawl_origin: &str) -> bool {
    match (
        Url::parse(url).ok().map(|u| u.origin()),
        Url::parse(crawl_origin).ok().map(|u| u.origin()),
    ) {
        (Some(a), Some(b)) => a != b,
        _ => false,
    }
}

/// Move a URL onto the crawl origin, preserving path, query and hash.
pub fn rewrite_origin(url: &str, origin: &str) -> Option<String> {
    let mut parsed = Url::parse(url).ok()?;
    let base = Url::parse(origin).ok()?;
    if parsed.origin() == base.origin() {
        return Some(parsed.to_string());
    }
    parsed.set_scheme(base.scheme()).ok()?;
    parsed.set_host(base.host_str()).ok()?;
    parsed.set_port(base.port()).ok()?;
    Some(parsed.to_string())
}

fn collect_locs(re: &Regex, xml: &str) -> Vec<String> {
    re.captures_iter(xml)
        .map(|c| c[1].trim().to_string())
        .collect()
}

/// Parse sitemap.xml and return list of URLs, as listed.
fn parse_sitemap(
    base_url: &str,
    mode: SitemapOrigin,
    mut diagnostics: Option<&mut Diagnostics>,
) -> Result<Vec<String>, BoxError> {
    let mut urls: Vec<String> = Vec::new();
    let base = Url::parse(base_url)?;
    let sitemap_urls = [
        base.join("/sitemap.xml")?.to_string(),
        base.join("/sitemap_index.xml")?.to_string(),
    ];

    for sitemap_url in sitemap_urls {
        let Ok(xml) = fetch_page(&sitemap_url) else {
            continue;
        };
        let child_sitemaps = collect_locs(&SITEMAP_RE, &xml);

        if !child_sitemaps.is_empty() {
            let foreign_children: Vec<String> = child_sitemaps
                .iter()
                .filter(|u| is_foreign(u, base_url))
                .cloned()
                .collect();
            if !foreign_children.is_empty() {
                let origin = origin_of(base_url).unwrap_or_default();
                if mode == SitemapOrigin::Strict {
                    return Err(Box::new(ForeignSitemapError::new(
                        &origin,
                        &foreign_children,
                    )));
                }
                if mode != SitemapOrigin::Follow {
                    if let Some(d) = diagnostics.as_deref_mut() {
                        let plural = if foreign_children.len() != 1 { "s" } else { "" };
                        d.add(
                            Diagnostic::new(
                                DiagnosticLevel::Info,
                                "sitemap-rewritten",
                                format!(
                                    "Rewrote {} child sitemap reference{plural} onto {origin}",
                                    foreign_children.len()
                                ),
                            )
                            .with_detail("The sitemap index lists absolute production URLs."),
                        );
                    }
                }
            }

            for child_url in child_sitemaps {
                let target = if mode == SitemapOrigin::Follow {
                    child_url.clone()
                } else {
                    rewrite_origin(&child_url, base_url).unwrap_or(child_url.clone())
                };
                if let Ok(child_xml) = fetch_page(&target) {
                    urls.extend(collect_locs(&URL_RE, &child_xml));
                }
            }
        } else {
            urls.extend(collect_locs(&URL_RE, &xml));
        }

        if !urls.is_empty() {
            break;
        }
    }

    Ok(urls)
}

/// Reconcile sitemap URLs with the origin actually being crawled.
pub fn reconcile_sitemap_urls(
    urls: Vec<String>,
    crawl_origin: &str,
    mode: SitemapOrigin,
    mut diagnostics: Option<&mut Diagnostics>,
) -> Result<Vec<String>, BoxError> {
    if urls.is_empty() {
        return Ok(urls);
    }

    let base = Url::parse(crawl_origin)?;
    let base_origin = base.origin().ascii_serialization();
    let foreign: Vec<String> = urls
        .iter()
        .filter(|u| match Url::parse(u) {
            Ok(parsed) => parsed.origin() != base.origin(),
            Err(_) => false,
        })
        .cloned()
        .collect();

    if foreign.is_empty() {
        return Ok(urls);
    }

    if mode == SitemapOrigin::Follow {
        if let Some(d) = diagnostics.as_deref_mut() {
            let foreign_origin = origin_of(&foreign[0]).unwrap_or_default();
            d.add(
                Diagnostic::new(
                    DiagnosticLevel::Warn,
                    "sitemap-foreign-origin",
                    format!(
                        "{} sitemap URLs point at another origin and are being followed as listed",
                        foreign.len()
                    ),
                )
                .with_detail(format!(
                    "Output will describe {foreign_origin}, not {base_origin}."
                )),
            );
        }
        return Ok(urls);
    }

    if mode == SitemapOrigin::Strict {
        return Err(Box::new(ForeignSitemapError::new(
            &base_origin,
            &foreign,
        )));
    }

    // Default: rewrite onto the crawl origin.
    if let Some(d) = diagnostics.as_deref_mut() {
        let foreign_origin = origin_of(&foreign[0]).unwrap_or_default();
        let plural = if foreign.len() != 1 { "s" } else { "" };
        d.add(
            Diagnostic::new(
                DiagnosticLevel::Info,
                "sitemap-rewritten",
                format!(
                    "Rewrote {} sitemap URL{plural} from {foreign_origin} to {base_origin}",
                    foreign.len()
                ),
            )
            .with_detail(
                "The sitemap lists absolute production URLs. Use --sitemap-origin strict to refuse instead.",
            ),
        );
    }

    Ok(urls
        .into_iter()
        .map(|u| rewrite_origin(&u, crawl_origin).unwrap_or(u))
        .collect())
}

/// Extract links from HTML page.
fn extract_links(html: &str, base_url: &str) -> Vec<String> {
    let Ok(base) = Url::parse(base_url) else {
        return Vec::new();
    };
    let doc = Document::from(html);
    let mut links: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    let Some(anchors) = doc.try_select("a[href]") else {
        return links;
    };
    for a in anchors.nodes() {
        let Some(href) = a.attr("href") else {
            continue;
        };
        if href.is_empty() {
            continue;
        }
        let Ok(resolved) = base.join(&href) else {
            continue;
        };
        // Same origin only, no fragments, no query params for dedup
        if resolved.origin() != base.origin() {
            continue;
        }
        if ASSET_RE.is_match(resolved.path()) {
            continue;
        }
        let mut resolved = resolved;
        resolved.set_fragment(None);
        let href = resolved.to_string();
        if seen.insert(href.clone()) {
            links.push(href);
        }
    }
    links
}

fn normalize(u: &str) -> String {
    match Url::parse(u) {
        Ok(mut url) => {
            url.set_fragment(None);
            let pathname = url.path().to_string();
            if pathname != "/" && pathname.ends_with('/') {
                url.set_path(&pathname[..pathname.len() - 1]);
            }
            url.to_string()
        }
        Err(_) => u.to_string(),
    }
}

/// Crawl a website starting from a URL.
pub fn crawl_site(
    config: &Config,
    mut diagnostics: Option<&mut Diagnostics>,
) -> Result<Vec<CrawlResult>, BoxError> {
    let base_url = config.url.clone().unwrap_or_default();
    let parsed_base = Url::parse(&base_url)?;
    let crawl_origin = parsed_base.origin().ascii_serialization();
    let max_depth = config.max_depth.unwrap_or(DEFAULT_MAX_DEPTH);
    let concurrency = config.concurrency.unwrap_or(DEFAULT_CONCURRENCY).max(1);
    let mut results: Vec<CrawlResult> = Vec::new();
    let mut visited: HashSet<String> = HashSet::new();

    // Try sitemap first
    let sitemap_mode = config.sitemap_origin.unwrap_or(SitemapOrigin::Rewrite);
    let seed_urls: Vec<String> = if config.sitemap != Some(false) {
        let urls = parse_sitemap(&base_url, sitemap_mode, diagnostics.as_deref_mut())?;
        reconcile_sitemap_urls(urls, &base_url, sitemap_mode, diagnostics.as_deref_mut())?
    } else {
        Vec::new()
    };

    let has_seeds = !seed_urls.is_empty();
    let mut queue: VecDeque<(String, usize)> = if has_seeds {
        seed_urls.into_iter().map(|u| (u, 0)).collect()
    } else {
        VecDeque::from([(base_url.clone(), 0)])
    };

    let mut failures: Vec<String> = Vec::new();

    while !queue.is_empty() {
        let take = concurrency.min(queue.len());
        let mut batch: Vec<(String, usize)> = Vec::new();
        for _ in 0..take {
            if let Some(item) = queue.pop_front() {
                batch.push(item);
            }
        }

        struct Task {
            normalized: String,
            depth: usize,
        }
        let mut tasks: Vec<Task> = Vec::new();
        for (url, depth) in batch {
            let normalized = normalize(&url);
            if visited.contains(&normalized) {
                continue;
            }
            visited.insert(normalized.clone());

            let Ok(nurl) = Url::parse(&normalized) else {
                continue;
            };
            // Belt and braces: nothing off-origin is fetched unless "follow".
            if sitemap_mode != SitemapOrigin::Follow
                && nurl.origin().ascii_serialization() != crawl_origin
            {
                continue;
            }
            let pathname = nurl.path().to_string();

            if let Some(include) = &config.include {
                if !include.is_empty() && !matches_any_glob(&pathname, include) {
                    continue;
                }
            }
            if let Some(exclude) = &config.exclude {
                if !exclude.is_empty() && matches_any_glob(&pathname, exclude) {
                    continue;
                }
            }
            tasks.push(Task {
                normalized: normalized.clone(),
                depth,
            });
            // Reuse `url` only via normalized; original unused afterwards.
            let _ = url;
        }

        let outcomes: Vec<(Task, Result<String, String>)> = std::thread::scope(|scope| {
            let handles: Vec<_> = tasks
                .into_iter()
                .map(|task| {
                    scope.spawn(move || {
                        let result = fetch_page(&task.normalized);
                        (task, result)
                    })
                })
                .collect();
            handles
                .into_iter()
                .map(|h| h.join().expect("crawler thread panicked"))
                .collect()
        });

        for (task, result) in outcomes {
            match result {
                Ok(html) => {
                    results.push(CrawlResult {
                        url: task.normalized.clone(),
                        html: html.clone(),
                    });
                    // Extract and queue links if within depth limit and no sitemap
                    if task.depth < max_depth && !has_seeds {
                        for link in extract_links(&html, &task.normalized) {
                            if !visited.contains(&normalize(&link)) {
                                queue.push_back((link, task.depth + 1));
                            }
                        }
                    }
                }
                Err(msg) => failures.push(format!("{} — {}", task.normalized, msg)),
            }
        }
    }

    if !failures.is_empty() {
        if let Some(d) = diagnostics.as_deref_mut() {
            let plural = if failures.len() != 1 { "s" } else { "" };
            d.add(
                Diagnostic::new(
                    DiagnosticLevel::Warn,
                    "fetch-failed",
                    format!("{} page{plural} could not be fetched", failures.len()),
                )
                .with_detail(failures.iter().take(5).cloned().collect::<Vec<_>>().join("; ")),
            );
        }
    }

    Ok(results)
}
