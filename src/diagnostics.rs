use std::sync::LazyLock;

use dom_smoothie::dom_query::{NodeRef, Selection};
use regex::Regex;

use crate::types::PageResult;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiagnosticLevel {
    Error,
    Warn,
    Info,
    Ok,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub level: DiagnosticLevel,
    /// Stable machine-readable code, e.g. "content-loss", "duplicate-title".
    pub code: String,
    /// Page path this concerns, when page-scoped.
    pub page: Option<String>,
    pub message: String,
    pub detail: Option<String>,
}

impl Diagnostic {
    pub fn new(level: DiagnosticLevel, code: &str, message: impl Into<String>) -> Self {
        Self {
            level,
            code: code.to_string(),
            page: None,
            message: message.into(),
            detail: None,
        }
    }

    pub fn with_page(mut self, page: impl Into<String>) -> Self {
        self.page = Some(page.into());
        self
    }

    pub fn with_detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }
}

#[derive(Debug, Default, Clone)]
pub struct Diagnostics {
    items: Vec<Diagnostic>,
}

impl Diagnostics {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add(&mut self, d: Diagnostic) {
        self.items.push(d);
    }

    pub fn all(&self) -> &[Diagnostic] {
        &self.items
    }

    /// Findings that represent something wrong, for --strict.
    pub fn problems(&self) -> Vec<&Diagnostic> {
        self.items
            .iter()
            .filter(|d| matches!(d.level, DiagnosticLevel::Warn | DiagnosticLevel::Error))
            .collect()
    }

    pub fn by_code(&self, code: &str) -> Vec<&Diagnostic> {
        self.items.iter().filter(|d| d.code == code).collect()
    }
}

/// Structural census of a page, used to compare input against output.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ContentMetrics {
    pub text_length: usize,
    pub headings: usize,
    pub tables: usize,
    pub lists: usize,
    pub links: usize,
}

/// Collapse whitespace runs to one space and trim.
pub(crate) fn collapse_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Measure the source DOM. Call after the default boilerplate strip.
pub fn measure_dom(root: &NodeRef) -> ContentMetrics {
    let count = |sel: &str| Selection::from(root.clone()).select(sel).length();
    let text = root.text().to_string();
    ContentMetrics {
        text_length: collapse_ws(&text).chars().count(),
        headings: count("h1, h2, h3, h4, h5, h6"),
        tables: count("table"),
        lists: count("ul, ol"),
        links: count("a[href]"),
    }
}

static MD_HEADING_PREFIX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^#{1,6}\s+").unwrap());
static MD_LINK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"!?\[([^\]]*)\]\([^)]*\)").unwrap());
static MD_UL_PREFIX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^[-*+]\s+").unwrap());
static MD_OL_PREFIX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^\d+\.\s+").unwrap());
static MD_TABLE_DELIM: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*\|(\s*:?-{3,}:?\s*\|)+\s*$").unwrap());
static MD_LIST_ITEM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*([-*+]|\d+\.)\s+").unwrap());
static MD_HEADING_LINE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^#{1,6}\s+").unwrap());
static MD_ANY_LINK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[[^\]]*\]\([^)]*\)").unwrap());

/// Measure generated markdown. Approximate by design — we detect collapse.
pub fn measure_markdown(md: &str) -> ContentMetrics {
    let lines: Vec<&str> = md
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .collect();

    let plain = MD_HEADING_PREFIX.replace_all(md, "");
    let plain = MD_LINK.replace_all(&plain, "$1");
    let plain = MD_UL_PREFIX.replace_all(&plain, "");
    let plain = MD_OL_PREFIX.replace_all(&plain, "");
    let plain = plain.replace(['|', '`', '*', '_', '>'], "");
    let plain = collapse_ws(&plain);

    // A GFM table is identified by its delimiter row.
    let tables = lines
        .iter()
        .filter(|l| MD_TABLE_DELIM.is_match(l))
        .count();

    let mut lists = 0;
    let mut in_list = false;
    for line in &lines {
        if MD_LIST_ITEM.is_match(line) {
            if !in_list {
                lists += 1;
            }
            in_list = true;
            continue;
        }
        // Blank lines and indented continuations stay inside the list.
        if line.trim().is_empty() || line.starts_with(char::is_whitespace) {
            continue;
        }
        in_list = false;
    }

    ContentMetrics {
        text_length: plain.chars().count(),
        headings: lines
            .iter()
            .filter(|l| MD_HEADING_LINE.is_match(l))
            .count(),
        tables,
        lists,
        links: MD_ANY_LINK.find_iter(md).count(),
    }
}

const TEXT_RATIO_THRESHOLD: f64 = 0.5;
const MIN_SOURCE_TEXT: usize = 200;

/// Compare a page's input to its output and record any collapse.
pub fn check_content_loss(
    page: &str,
    source: ContentMetrics,
    output: ContentMetrics,
    diagnostics: &mut Diagnostics,
) {
    let mut losses: Vec<String> = Vec::new();

    let ratio = if source.text_length > 0 {
        output.text_length as f64 / source.text_length as f64
    } else {
        1.0
    };
    let collapsed =
        source.text_length >= MIN_SOURCE_TEXT && ratio < TEXT_RATIO_THRESHOLD;

    if source.headings.saturating_sub(output.headings) >= 2 {
        losses.push(format!(
            "{} headings lost",
            source.headings - output.headings
        ));
    }
    if output.tables < source.tables {
        let lost = source.tables - output.tables;
        losses.push(format!(
            "{lost} table{} lost",
            if lost != 1 { "s" } else { "" }
        ));
    }
    if source.lists.saturating_sub(output.lists) >= 2 {
        losses.push(format!("{} lists lost", source.lists - output.lists));
    }

    if !collapsed && losses.is_empty() {
        return;
    }

    let pct = (ratio * 100.0).round() as i64;
    let head = if collapsed {
        format!(
            "output is {pct}% of source text ({} → {} chars)",
            source.text_length, output.text_length
        )
    } else {
        format!("output is {pct}% of source text")
    };
    let mut parts = vec![head];
    parts.extend(losses);

    diagnostics.add(
        Diagnostic::new(
            DiagnosticLevel::Warn,
            "content-loss",
            format!("{page} — {}", parts.join("; ")),
        )
        .with_page(page),
    );
}

/// Record icons and tables the markdown converter could not represent.
pub fn check_conversion_loss(
    page: &str,
    lost_icons: usize,
    degraded_tables: usize,
    diagnostics: &mut Diagnostics,
) {
    if lost_icons > 0 {
        diagnostics.add(
            Diagnostic::new(
                DiagnosticLevel::Warn,
                "unresolved-icons",
                format!(
                    "{page} — {lost_icons} icon{} could not be read as included/excluded",
                    if lost_icons != 1 { "s" } else { "" }
                ),
            )
            .with_page(page)
            .with_detail(
                "Give each icon an aria-label, title, or alt so its meaning survives conversion.",
            ),
        );
    }
    if degraded_tables > 0 {
        diagnostics.add(
            Diagnostic::new(
                DiagnosticLevel::Warn,
                "degraded-table",
                format!(
                    "{page} — {degraded_tables} table{} flattened (merged or nested cells)",
                    if degraded_tables != 1 { "s" } else { "" }
                ),
            )
            .with_page(page)
            .with_detail(
                "Markdown cannot express merged cells; the text is preserved but the grid is not.",
            ),
        );
    }
}

/// Warn when pages share a title.
pub fn check_duplicate_titles(pages: &[PageResult], diagnostics: &mut Diagnostics) {
    let mut groups: Vec<(String, Vec<usize>)> = Vec::new();
    for (i, page) in pages.iter().enumerate() {
        if let Some((_, group)) = groups.iter_mut().find(|(t, _)| t == &page.title) {
            group.push(i);
        } else {
            groups.push((page.title.clone(), vec![i]));
        }
    }

    for (title, group) in groups {
        if group.len() < 2 {
            continue;
        }
        let mut distinct: Vec<String> = Vec::new();
        for &i in &group {
            if let Some(fb) = pages[i].fallback_title.as_deref() {
                if !fb.is_empty() && fb != title && !distinct.iter().any(|d| d == fb) {
                    distinct.push(fb.to_string());
                }
            }
        }
        let detail = if distinct.len() >= 2 {
            let sample = distinct
                .iter()
                .take(3)
                .map(|t| format!("\"{t}\""))
                .collect::<Vec<_>>()
                .join(", ");
            format!(
                "They likely lack a per-page og:title; falling back to <title> would give: {sample}{}. Re-run with --title-source title to use those.",
                if distinct.len() > 3 { ", …" } else { "" }
            )
        } else {
            "Give each page its own og:title, or re-run with --title-source title.".to_string()
        };
        diagnostics.add(
            Diagnostic::new(
                DiagnosticLevel::Warn,
                "duplicate-title",
                format!("{} pages share the title \"{title}\"", group.len()),
            )
            .with_detail(detail),
        );
    }
}

fn icon(level: DiagnosticLevel) -> &'static str {
    match level {
        DiagnosticLevel::Error => "✗",
        DiagnosticLevel::Warn => "⚠",
        DiagnosticLevel::Info => "•",
        DiagnosticLevel::Ok => "✓",
    }
}

/// Render warnings for the normal run — concise, one line each.
pub fn render_warnings(diagnostics: &Diagnostics) -> Vec<String> {
    diagnostics
        .problems()
        .into_iter()
        .map(|d| format!("{} {}", icon(d.level), d.message))
        .collect()
}

fn level_rank(level: DiagnosticLevel) -> u8 {
    match level {
        DiagnosticLevel::Error => 0,
        DiagnosticLevel::Warn => 1,
        DiagnosticLevel::Info => 2,
        DiagnosticLevel::Ok => 3,
    }
}

/// Render the audit (`--report`).
pub fn render_report(target: &str, diagnostics: &Diagnostics) -> String {
    let mut lines: Vec<String> = vec![String::new(), format!("  {target}"), String::new()];

    let mut items: Vec<&Diagnostic> = diagnostics.all().iter().collect();
    items.sort_by_key(|d| level_rank(d.level));

    if items.is_empty() {
        lines.push("  ✓ nothing to report".to_string());
        lines.push(String::new());
        return lines.join("\n");
    }

    for d in items {
        lines.push(format!("  {} {}", icon(d.level), d.message));
        if let Some(detail) = &d.detail {
            if !detail.is_empty() {
                lines.push(format!("      {detail}"));
            }
        }
    }
    lines.push(String::new());
    lines.join("\n")
}
