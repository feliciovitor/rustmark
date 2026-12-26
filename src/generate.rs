use url::Url;

use crate::diagnostics::collapse_ws;
use crate::glob::matches_any_glob;
use crate::types::{Config, ExternalEntry, PageResult, SectionSpec};

/// The mirror path for a page, e.g. /pricing -> /pricing.html.md
pub fn mirror_path(page: &PageResult) -> String {
    if page.path == "/" || page.path == "/index" {
        "/index.html.md".to_string()
    } else {
        format!("{}.html.md", page.path)
    }
}

/// Make an emitted URL absolute against baseUrl.
pub fn to_emitted_url(path_or_url: &str, base_url: Option<&str>) -> String {
    let Some(base_url) = base_url.filter(|b| !b.is_empty()) else {
        return path_or_url.to_string();
    };
    match Url::parse(base_url).and_then(|b| b.join(path_or_url)) {
        Ok(u) => u.to_string(),
        Err(_) => path_or_url.to_string(),
    }
}

/// The published address of a crawled page.
pub fn source_url(page: &PageResult, base_url: Option<&str>) -> String {
    let Some(base_url) = base_url.filter(|b| !b.is_empty()) else {
        return page.url.clone();
    };
    let Ok(base) = Url::parse(base_url) else {
        return page.url.clone();
    };
    let Ok(parsed) = base.join(&page.url) else {
        return page.url.clone();
    };
    let mut tail = parsed.path().to_string();
    if let Some(q) = parsed.query() {
        if !q.is_empty() {
            tail.push('?');
            tail.push_str(q);
        }
    }
    if let Some(f) = parsed.fragment() {
        if !f.is_empty() {
            tail.push('#');
            tail.push_str(f);
        }
    }
    match base.join(&tail) {
        Ok(u) => u.to_string(),
        Err(_) => page.url.clone(),
    }
}

fn globs_of(spec: &SectionSpec) -> &[String] {
    match spec {
        SectionSpec::Globs(globs) => globs,
        SectionSpec::External(_) => &[],
    }
}

/// Assign pages to sections based on config or auto-detect from URL structure.
fn assign_sections(pages: &[PageResult], config: &Config) -> Vec<PageResult> {
    if let Some(entries) = &config.sections {
        return pages
            .iter()
            .map(|page| {
                let mut page = page.clone();
                for (name, spec) in entries {
                    if matches_any_glob(&page.path, globs_of(spec)) {
                        page.section = Some(name.clone());
                        break;
                    }
                }
                page
            })
            .collect();
    }

    // Auto-detect sections from first path segment
    pages
        .iter()
        .map(|page| {
            let mut page = page.clone();
            let segments: Vec<&str> = page.path.split('/').filter(|s| !s.is_empty()).collect();
            if segments.len() >= 2 {
                let first = segments[0];
                let mut chars = first.chars();
                let section = match chars.next() {
                    Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
                    None => String::new(),
                };
                page.section = Some(section);
            }
            page
        })
        .collect()
}

/// Collapse to one line — a stray newline would end the list item early.
fn one_line(text: &str) -> String {
    collapse_ws(text)
}

/// Escape brackets so a title like "Guide [v2]" cannot break the link.
fn link_text(text: &str) -> String {
    one_line(text).replace('[', "\\[").replace(']', "\\]")
}

fn render_page_line(page: &PageResult, base_url: Option<&str>) -> String {
    let href = to_emitted_url(&mirror_path(page), base_url);
    let desc = match page.description.as_deref().filter(|d| !d.is_empty()) {
        Some(d) => format!(": {}", one_line(d)),
        None => String::new(),
    };
    format!("- [{}]({href}){desc}\n", link_text(&page.title))
}

fn render_entry_line(entry: &ExternalEntry, base_url: Option<&str>) -> String {
    let href = to_emitted_url(&entry.url, base_url);
    let desc = match entry.description.as_deref().filter(|d| !d.is_empty()) {
        Some(d) => format!(": {}", one_line(d)),
        None => String::new(),
    };
    format!("- [{}]({href}){desc}\n", link_text(&entry.title))
}

/// Generate /llms.txt content per llmstxt.org spec.
pub fn generate_llms_txt(pages: &[PageResult], config: &Config) -> String {
    let title = config
        .title
        .as_deref()
        .filter(|t| !t.is_empty())
        .unwrap_or("Website");
    let desc = config
        .description
        .as_deref()
        .filter(|d| !d.is_empty())
        .or_else(|| {
            pages
                .first()
                .and_then(|p| p.description.as_deref())
                .filter(|d| !d.is_empty())
        })
        .unwrap_or("Documentation and content");
    let base_url = config.base_url.as_deref();

    let pages_with_sections = assign_sections(pages, config);

    let mut output = format!("# {title}\n\n> {desc}\n\n");

    if let Some(notes) = &config.notes {
        if !notes.is_empty() {
            for note in notes {
                output.push_str(note);
                output.push('\n');
            }
            output.push('\n');
        }
    }

    // Group by section
    let mut sections: Vec<(String, Vec<PageResult>)> = Vec::new();
    let mut unsectioned: Vec<PageResult> = Vec::new();

    for page in pages_with_sections {
        if let Some(section) = page.section.clone() {
            if let Some((_, group)) = sections.iter_mut().find(|(name, _)| name == &section) {
                group.push(page);
            } else {
                sections.push((section, vec![page]));
            }
        } else {
            unsectioned.push(page);
        }
    }

    // Write unsectioned pages first
    for page in &unsectioned {
        output.push_str(&render_page_line(page, base_url));
    }

    if !unsectioned.is_empty() && !sections.is_empty() {
        output.push('\n');
    }

    // Sections declared in config keep their declared order, and a section of
    // literal entries is emitted even though no crawled page matched it.
    let declared: Vec<String> = config
        .sections
        .as_ref()
        .map(|s| s.iter().map(|(name, _)| name.clone()).collect())
        .unwrap_or_default();
    let mut ordered: Vec<String> = declared.clone();
    for (name, _) in &sections {
        if !declared.contains(name) {
            ordered.push(name.clone());
        }
    }

    for name in ordered {
        let spec = config
            .sections
            .as_ref()
            .and_then(|entries| entries.iter().find(|(n, _)| n == &name))
            .map(|(_, spec)| spec);
        let section_pages: &[PageResult] = sections
            .iter()
            .find(|(n, _)| n == &name)
            .map(|(_, pages)| pages.as_slice())
            .unwrap_or(&[]);
        let external: &[ExternalEntry] = match spec {
            Some(SectionSpec::External(entries)) => entries.as_slice(),
            _ => &[],
        };

        if section_pages.is_empty() && external.is_empty() {
            continue;
        }

        output.push_str(&format!("## {name}\n\n"));
        for page in section_pages {
            output.push_str(&render_page_line(page, base_url));
        }
        for entry in external {
            output.push_str(&render_entry_line(entry, base_url));
        }
        output.push('\n');
    }

    format!("{}\n", output.trim_end())
}

/// Generate /llms-ctx.txt — all content inline for single-prompt ingestion.
pub fn generate_llms_ctx(pages: &[PageResult], config: &Config) -> String {
    let title = config
        .title
        .as_deref()
        .filter(|t| !t.is_empty())
        .unwrap_or("Website");
    let desc = config
        .description
        .as_deref()
        .filter(|d| !d.is_empty())
        .unwrap_or("Full content for AI agent consumption");
    let base_url = config.base_url.as_deref();

    let mut output = format!("# {title}\n\n> {desc}\n\n---\n\n");

    for page in pages {
        // Prefer the published location over the crawl origin.
        let source = source_url(page, base_url);
        output.push_str(&format!(
            "## {}\n\nSource: {source}\n\n{}\n\n---\n\n",
            page.title, page.markdown
        ));
    }

    format!("{}\n", output.trim_end())
}
