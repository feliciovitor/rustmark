use dom_smoothie::dom_query::{Document, NodeRef};
use dom_smoothie::{Config as ReadabilityConfig, Readability};
use url::Url;

use crate::diagnostics::{collapse_ws, measure_dom, measure_markdown, ContentMetrics};
use crate::markdown::{create_turndown, resolve_icons};
use crate::types::{Config, PageResult, TitleSource};

/// Boilerplate stripped before Readability runs.
const DEFAULT_STRIP: [&str; 18] = [
    "nav",
    "footer",
    "header",
    "[role='navigation']",
    "[role='banner']",
    "[role='contentinfo']",
    ".cookie-banner",
    ".cookie-consent",
    "#cookie-banner",
    ".ad",
    ".ads",
    ".advertisement",
    "script",
    "style",
    "noscript",
    "iframe",
    ".sidebar",
    "aside",
];

/// Invisible marker carrying "the user wants this gone" through Readability.
const STRIP_MARK: &str = "\u{2062}\u{2062}STM\u{2062}\u{2062}";

/// Elements that cannot hold children, so cannot carry a text mark.
const VOID_ELEMENTS: [&str; 14] = [
    "AREA", "BASE", "BR", "COL", "EMBED", "HR", "IMG", "INPUT", "LINK", "META", "PARAM", "SOURCE",
    "TRACK", "WBR",
];

fn tag_upper(node: &NodeRef) -> String {
    node.node_name()
        .map(|n| n.to_uppercase())
        .unwrap_or_default()
}

fn same_node(a: &NodeRef, b: &NodeRef) -> bool {
    std::ptr::eq(a.tree, b.tree) && a.id == b.id
}

fn remove_all_doc(doc: &Document, selectors: &[String]) -> usize {
    let mut removed = 0;
    for sel in selectors {
        if let Some(selection) = doc.try_select(sel) {
            for el in selection.nodes().to_vec() {
                el.remove_from_parent();
                removed += 1;
            }
        }
    }
    removed
}

/// Everything extraction learned about a page, beyond the page itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExtractionReport {
    pub source: ContentMetrics,
    pub output: ContentMetrics,
    pub lost_icons: usize,
    pub degraded_tables: usize,
}

#[derive(Debug, Clone)]
pub struct ExtractOutcome {
    pub page: PageResult,
    pub report: ExtractionReport,
}

/// Extract readable content from HTML and convert to markdown.
pub fn extract_page(url: &str, html: &str, config: &Config) -> Option<ExtractOutcome> {
    let doc = Document::from(html);

    // The <title> element, read before Readability consumes the document.
    let document_title = doc
        .try_select("title")
        .and_then(|s| s.nodes().first().cloned())
        .map(|n| n.text().trim().to_string())
        .unwrap_or_default();

    let meta_desc = doc
        .try_select("meta")
        .and_then(|s| {
            s.nodes()
                .iter()
                .find(|n| n.attr("name").map(|v| v.as_ref() == "description").unwrap_or(false))
                .and_then(|n| n.attr("content"))
                .map(|v| v.trim().to_string())
        })
        .filter(|s| !s.is_empty());

    let default_strip: Vec<String> = DEFAULT_STRIP.iter().map(|s| s.to_string()).collect();
    remove_all_doc(&doc, &default_strip);

    let user_selectors: Vec<String> = config.strip_selectors.clone().unwrap_or_default();
    let strip_source = config.strip_source.unwrap_or(false);

    // Historic behaviour: user selectors removed from the source DOM.
    if strip_source && !user_selectors.is_empty() {
        remove_all_doc(&doc, &user_selectors);
    }

    // Measured after boilerplate removal, with user-stripped content discounted.
    let measure_doc = doc.clone();
    if !strip_source && !user_selectors.is_empty() {
        remove_all_doc(&measure_doc, &user_selectors);
    }
    let source = measure_doc
        .body()
        .map(|body| measure_dom(&body))
        .unwrap_or_default();

    // Mark rather than remove so Readability's scoring is not perturbed.
    let mut marked = 0;
    if !strip_source && !user_selectors.is_empty() {
        for sel in &user_selectors {
            let Some(selection) = doc.try_select(sel) else {
                continue;
            };
            for el in selection.nodes().to_vec() {
                if VOID_ELEMENTS.contains(&tag_upper(&el).as_str()) {
                    el.remove_from_parent();
                    continue;
                }
                el.prepend_html(STRIP_MARK);
                marked += 1;
            }
        }
    }

    let readability = Readability::with_document(
        doc,
        Some(url),
        Some(ReadabilityConfig {
            char_threshold: 50,
            keep_classes: true,
            ..Default::default()
        }),
    )
    .ok()?;

    let extracted = readability.extract().ok()?;
    if extracted.root().text().trim().is_empty() {
        return None;
    }
    let content_html = extracted.root().inner_html().to_string();

    // Re-parse the extracted article so user strip selectors, icon resolution
    // and measurement all operate on the same DOM.
    let article_doc = Document::from(format!("<body>{content_html}</body>"));
    let article_body = article_doc.body()?;

    if marked > 0 {
        remove_marked(&article_body);
    }

    // Derive the fallback description from the cleaned article, before icon
    // resolution so ✓/— markers don't end up in prose.
    let excerpt = excerpt_from(&article_body.text().to_string());

    let lost_icons = resolve_icons(&article_body);

    let (service, loss) = create_turndown();
    let inner_html = article_body.inner_html().to_string();
    let markdown = service.convert(inner_html).ok()?.trim().to_string();
    if markdown.is_empty() || markdown.chars().count() < 20 {
        return None;
    }
    let loss = loss.snapshot();

    let output = measure_markdown(&markdown);

    // Build path from URL
    let parsed = Url::parse(url).ok()?;
    let pathname = parsed.path().to_string();
    let mut path = pathname.clone();
    if path == "/" {
        path = "/index".to_string();
    }
    if path.ends_with('/') {
        path.pop();
    }
    // Strip .html/.htm extension — we'll add .html.md in output
    if let Some(stripped) = path.strip_suffix(".html") {
        path = stripped.to_string();
    } else if let Some(stripped) = path.strip_suffix(".htm") {
        path = stripped.to_string();
    }

    let readability_title = extracted.metadata.title.trim().to_string();
    let title = choose_title(&readability_title, &document_title, config, &pathname);

    let description = meta_desc.or(excerpt);

    Some(ExtractOutcome {
        page: PageResult {
            url: url.to_string(),
            path,
            title: title.clone(),
            markdown: format!("# {title}\n\n{markdown}"),
            description,
            section: None,
            fallback_title: if document_title.is_empty() {
                None
            } else {
                Some(document_title)
            },
        },
        report: ExtractionReport {
            source,
            output,
            lost_icons: lost_icons + loss.lost_icons,
            degraded_tables: loss.degraded_tables,
        },
    })
}

/// Longest description we will synthesise from article text.
const EXCERPT_LIMIT: usize = 200;

/// A one-line summary drawn from the cleaned article body.
fn excerpt_from(text: &str) -> Option<String> {
    let clean = collapse_ws(text);
    if clean.is_empty() {
        return None;
    }
    if clean.chars().count() <= EXCERPT_LIMIT {
        return Some(clean);
    }

    let byte_idx = clean
        .char_indices()
        .nth(EXCERPT_LIMIT)
        .map(|(i, _)| i)
        .unwrap_or(clean.len());
    let window = &clean[..byte_idx];

    // Prefer cutting at a sentence end so the description reads as a sentence.
    let stop = [". ", "! ", "? "]
        .iter()
        .filter_map(|p| window.rfind(p))
        .max();
    if let Some(stop_byte) = stop {
        let stop_pos = window[..stop_byte].chars().count();
        if stop_pos > EXCERPT_LIMIT / 2 {
            return Some(clean[..stop_byte + 1].trim().to_string());
        }
    }
    Some(format!("{}…", window.trim_end()))
}

/// Remove every element carrying a strip mark, then clear stray marks.
fn remove_marked(root: &NodeRef) {
    let text_nodes: Vec<NodeRef> = root.descendants_it().filter(|n| n.is_text()).collect();
    let mut marks: Vec<NodeRef> = Vec::new();
    for node in &text_nodes {
        if node.text().contains(STRIP_MARK) {
            marks.push(node.clone());
        }
    }

    for mark in marks {
        let parent = mark.parent();
        match parent {
            Some(parent) if !same_node(&parent, root) => parent.remove_from_parent(),
            _ => {
                let cleaned = mark.text().replace(STRIP_MARK, "");
                mark.set_text(cleaned.as_str());
            }
        }
    }

    // Any mark that outlived its element (Readability may hoist text) is
    // invisible but would still reach the markdown.
    let remaining: Vec<NodeRef> = root.descendants_it().filter(|n| n.is_text()).collect();
    for node in remaining {
        let text = node.text();
        if text.contains(STRIP_MARK) {
            let cleaned = text.replace(STRIP_MARK, "");
            node.set_text(cleaned.as_str());
        }
    }
}

/// Pick a page title.
fn choose_title(
    readability_title: &str,
    document_title: &str,
    config: &Config,
    pathname: &str,
) -> String {
    let source = config.title_source.unwrap_or(TitleSource::Auto);
    if source == TitleSource::Title && !document_title.is_empty() {
        return document_title.to_string();
    }
    if !readability_title.is_empty() {
        readability_title.to_string()
    } else if !document_title.is_empty() {
        document_title.to_string()
    } else {
        pathname.to_string()
    }
}

fn strip_html_ext(s: &str) -> String {
    if let Some(stripped) = s.strip_suffix(".html") {
        stripped.to_string()
    } else if let Some(stripped) = s.strip_suffix(".htm") {
        stripped.to_string()
    } else {
        s.to_string()
    }
}

/// Extract from a local HTML file.
pub fn extract_local_file(
    file_path: &str,
    html: &str,
    base_path: &str,
    config: &Config,
) -> Option<ExtractOutcome> {
    // Create a fake URL for consistent URL-based extraction.
    let relative_path = file_path.replacen(base_path, "", 1).replace('\\', "/");
    let fake_url = format!("http://localhost{relative_path}");

    let mut outcome = extract_page(&fake_url, html, config)?;

    // Fix the path to be relative.
    let stripped = strip_html_ext(&relative_path);
    let path = match stripped.strip_suffix("/index") {
        Some(prefix) => format!("{prefix}/"),
        None => stripped,
    };
    outcome.page.path = path;
    outcome.page.url = relative_path;

    Some(outcome)
}
