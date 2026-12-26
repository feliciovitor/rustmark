use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock};

use dom_smoothie::dom_query::{Document, NodeRef, Selection};
use htmd::element_handler::{Element, HandlerResult, Handlers};
use htmd::HtmlToMarkdown;
use regex::Regex;

use crate::diagnostics::collapse_ws;

/// Markers used for resolved icon-only content.
pub const YES: &str = "✓";
pub const NO: &str = "—";

/// Counters for content the converter could not represent faithfully.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MarkdownLoss {
    /// Icon-only elements that could not be resolved to a yes/no marker.
    pub lost_icons: usize,
    /// Tables emitted as flattened text rather than a markdown table.
    pub degraded_tables: usize,
}

pub fn empty_loss() -> MarkdownLoss {
    MarkdownLoss::default()
}

static YES_PATTERN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)check|tick|\byes\b|included|success|available|enabled|circle-plus").unwrap()
});
static NO_PATTERN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)cross|times|xmark|x-circle|excluded|minus|unavailable|disabled|\bnot\b|\bno\b")
        .unwrap()
});
static LANG_PATTERN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"language-([A-Za-z0-9_]+)").unwrap());

const ICON_TAGS: [&str; 4] = ["SVG", "I", "SPAN", "IMG"];

fn trimmed_attr(el: &NodeRef, name: &str) -> String {
    el.attr(name)
        .map(|v| v.trim().to_string())
        .unwrap_or_default()
}

fn tag_upper(el: &NodeRef) -> String {
    el.node_name()
        .map(|n| n.to_uppercase())
        .unwrap_or_default()
}

fn first_descendant<'a>(el: &NodeRef<'a>, selector: &str) -> Option<NodeRef<'a>> {
    Selection::from(el.clone())
        .select(selector)
        .nodes()
        .first()
        .cloned()
}

fn contains(root: &NodeRef, el: &NodeRef) -> bool {
    let mut cur = Some(el.clone());
    while let Some(node) = cur {
        if std::ptr::eq(node.tree, root.tree) && node.id == root.id {
            return true;
        }
        cur = node.parent();
    }
    false
}

/// Resolve an icon-only element to a yes/no marker.
pub fn resolve_icon(el: &NodeRef) -> Option<&'static str> {
    let mut labels: Vec<String> = Vec::new();
    let name = tag_upper(el);

    if name == "IMG" {
        // A non-empty alt is real content and already round-trips as an image.
        if !trimmed_attr(el, "alt").is_empty() {
            return None;
        }
        labels.push(trimmed_attr(el, "src"));
        labels.push(trimmed_attr(el, "data-icon"));
        labels.push(trimmed_attr(el, "class"));
    } else {
        labels.push(trimmed_attr(el, "aria-label"));
        labels.push(trimmed_attr(el, "title"));
        labels.push(trimmed_attr(el, "data-icon"));

        // <svg><title>Included</title></svg> and <svg><use href="#check"/></svg>
        if let Some(title_el) = first_descendant(el, "title") {
            let text = title_el.text().trim().to_string();
            if !text.is_empty() {
                labels.push(text);
            }
        }
        if let Some(use_el) = first_descendant(el, "use") {
            let href = trimmed_attr(&use_el, "href");
            labels.push(if !href.is_empty() {
                href
            } else {
                trimmed_attr(&use_el, "xlink:href")
            });
        }

        labels.push(trimmed_attr(el, "class"));
        labels.push(trimmed_attr(el, "data-testid"));
    }

    for label in labels {
        if label.is_empty() {
            continue;
        }
        // "no" is checked first so "icon-check icon-check--excluded" reads excluded.
        if NO_PATTERN.is_match(&label) {
            return Some(NO);
        }
        if YES_PATTERN.is_match(&label) {
            return Some(YES);
        }
    }
    None
}

/// Text an element actually renders. Inside SVG, only <text>/<tspan> is drawn.
fn visible_text(el: &NodeRef) -> String {
    if tag_upper(el) != "SVG" {
        return el.text().trim().to_string();
    }
    Selection::from(el.clone())
        .select("text, tspan")
        .nodes()
        .iter()
        .map(|t| t.text().trim().to_string())
        .collect::<String>()
        .trim()
        .to_string()
}

fn is_icon_only(el: &NodeRef) -> bool {
    let name = tag_upper(el);
    if !ICON_TAGS.contains(&name.as_str()) {
        return false;
    }
    if name == "IMG" && !trimmed_attr(el, "alt").is_empty() {
        return false;
    }
    visible_text(el).is_empty()
}

/// Replace icon-only elements with a resolved ✓ / — text node, in place.
/// Returns the number of icons that carried no resolvable signal.
pub fn resolve_icons(root: &NodeRef) -> usize {
    let mut lost = 0;
    let candidates: Vec<NodeRef> = Selection::from(root.clone())
        .select("svg, i, span, img")
        .nodes()
        .to_vec();

    for el in candidates {
        // An icon nested inside another icon-only element was detached when that
        // one was replaced; skip it rather than counting the same icon twice.
        if !contains(root, &el) {
            continue;
        }
        if !is_icon_only(&el) {
            continue;
        }

        if let Some(marker) = resolve_icon(&el) {
            // Trailing space keeps "✓ Custom domain" readable next to a label.
            el.replace_with_html(format!("{marker} "));
            continue;
        }

        // Decoration hidden from assistive tech is not a loss.
        if trimmed_attr(&el, "aria-hidden") == "true" {
            continue;
        }
        // A span with no attributes at all is a layout wrapper, not an icon.
        if tag_upper(&el) == "SPAN" && el.attrs().is_empty() {
            continue;
        }
        lost += 1;
    }

    lost
}

/// Collapse content onto one line, without escaping table delimiters.
fn one_line(md: &str) -> String {
    collapse_ws(md)
}

/// Collapse cell content onto one line and escape markdown table delimiters.
fn cell_text(md: &str) -> String {
    let escaped = md.replace('|', "\\|");
    collapse_ws(&escaped)
}

/// Handle for reading the conversion loss counters after converting.
#[derive(Debug, Default)]
pub struct LossCounter {
    lost_icons: AtomicUsize,
    degraded_tables: AtomicUsize,
}

impl LossCounter {
    pub fn snapshot(&self) -> MarkdownLoss {
        MarkdownLoss {
            lost_icons: self.lost_icons.load(Ordering::SeqCst),
            degraded_tables: self.degraded_tables.load(Ordering::SeqCst),
        }
    }
}

/// Build a Turndown-equivalent converter plus the loss counters its rules write into.
pub fn create_turndown() -> (HtmlToMarkdown, Arc<LossCounter>) {
    let loss = Arc::new(LossCounter::default());

    let mut options = htmd::options::Options::default();
    options.bullet_list_marker = htmd::options::BulletListMarker::Dash;

    let cell_converter = Arc::new(
        HtmlToMarkdown::builder()
            .options(options.clone())
            .build(),
    );

    let table_loss = Arc::clone(&loss);
    let service = HtmlToMarkdown::builder()
        .options(options)
        .add_handler(vec!["pre"], pre_code_handler)
        .add_handler(vec!["img"], img_cleanup_handler)
        .add_handler(
            vec!["table"],
            move |handlers: &dyn Handlers, element: &Element| {
                match render_table_html(&element.node.html(), &cell_converter) {
                    Some(rendered) => Some(HandlerResult::from(format!("\n\n{rendered}\n\n"))),
                    None => {
                        table_loss.degraded_tables.fetch_add(1, Ordering::SeqCst);
                        Some(handlers.walk_children(element.node, element.context))
                    }
                }
            },
        )
        .build();

    (service, loss)
}

fn node_text(node: &htmd::node::Node<'_>) -> String {
    if let Some(t) = node.text() {
        return t.to_string();
    }
    let mut out = String::new();
    for child in node.children().iter() {
        out.push_str(&node_text(&child));
    }
    out
}

fn pre_code_handler(handlers: &dyn Handlers, element: &Element) -> Option<HandlerResult> {
    if let Some(code) = element
        .node
        .find(|n| n.tag_name() == Some("code"))
    {
        let class = code.attr("class").map(|v| v.to_string()).unwrap_or_default();
        let lang = LANG_PATTERN
            .captures(&class)
            .map(|c| c[1].to_string())
            .unwrap_or_default();
        let text = node_text(&code);
        return Some(
            format!("\n```{lang}\n{}\n```\n", text.trim()).into(),
        );
    }
    handlers.fallback(element)
}

fn img_cleanup_handler(_handlers: &dyn Handlers, element: &Element) -> Option<HandlerResult> {
    let alt = element.node.attr("alt");
    let src = element.node.attr("src");
    let alt = alt.as_deref().unwrap_or("");
    if alt.is_empty() {
        return Some(String::new().into());
    }
    let src = src.as_deref().unwrap_or("");
    Some(format!("![{alt}]({src})").into())
}

fn parse_int(s: &str) -> Option<i64> {
    let t = s.trim_start();
    let (sign, rest) = match t.as_bytes().first() {
        Some(b'-') => (-1i64, &t[1..]),
        Some(b'+') => (1i64, &t[1..]),
        _ => (1i64, t),
    };
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return None;
    }
    digits.parse::<i64>().ok().map(|n| sign * n)
}

/// Render a `<table>` as a GFM table, or None when its shape cannot be
/// represented (merged cells, nesting) and flattening is the honest fallback.
fn render_table_html(outer_html: &str, cell_converter: &HtmlToMarkdown) -> Option<String> {
    let doc = Document::from(outer_html);
    let body = doc.body()?;
    let table = Selection::from(body)
        .select("table")
        .nodes()
        .first()?
        .clone();

    if !first_descendant(&table, "table").is_none() {
        return None;
    }

    let rows: Vec<NodeRef> = Selection::from(table.clone()).select("tr").nodes().to_vec();
    if rows.is_empty() {
        return None;
    }

    let caption_text = first_descendant(&table, "caption")
        .map(|caption| {
            let md = cell_converter
                .convert(caption.inner_html().to_string())
                .unwrap_or_default();
            one_line(&md)
        })
        .unwrap_or_default();

    let mut grid: Vec<Vec<String>> = Vec::new();
    let mut all_header_cells: Vec<bool> = Vec::new();

    for row in rows {
        let cells: Vec<NodeRef> = Selection::from(row).select("th, td").nodes().to_vec();
        if cells.is_empty() {
            continue;
        }
        for cell in &cells {
            let span = cell
                .attr("colspan")
                .map(|v| v.to_string())
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    cell.attr("rowspan")
                        .map(|v| v.to_string())
                        .filter(|s| !s.is_empty())
                });
            if let Some(span) = span {
                if parse_int(&span).map(|n| n > 1).unwrap_or(false) {
                    return None;
                }
            }
        }
        all_header_cells.push(cells.iter().all(|c| tag_upper(c) == "TH"));
        grid.push(
            cells
                .iter()
                .map(|c| {
                    let md = cell_converter
                        .convert(c.inner_html().to_string())
                        .unwrap_or_default();
                    cell_text(&md)
                })
                .collect(),
        );
    }

    if grid.is_empty() {
        return None;
    }

    let width = grid.iter().map(|r| r.len()).max().unwrap_or(0);
    if width == 0 {
        return None;
    }
    for row in &mut grid {
        while row.len() < width {
            row.push(String::new());
        }
    }

    // GFM requires a header row. Use the table's own if it genuinely leads with
    // one, otherwise synthesize an empty one so the body survives intact.
    let has_thead = first_descendant(&table, "thead th, thead td").is_some();
    let has_header = has_thead || all_header_cells.first() == Some(&true);
    let header: Vec<String> = if has_header {
        grid.remove(0)
    } else {
        vec![String::new(); width]
    };
    if grid.is_empty() {
        return None;
    }

    let separator = vec!["---"; width].join(" | ");
    let mut rendered = format!("| {} |\n| {separator} |", header.join(" | "));
    for row in &grid {
        rendered.push('\n');
        rendered.push_str(&format!("| {} |", row.join(" | ")));
    }

    Some(if caption_text.is_empty() {
        rendered
    } else {
        format!("{caption_text}\n\n{rendered}")
    })
}
