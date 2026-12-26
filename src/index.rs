use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use url::Url;

use crate::crawl::crawl_site;
use crate::diagnostics::{
    check_content_loss, check_conversion_loss, check_duplicate_titles, Diagnostic, DiagnosticLevel,
    Diagnostics,
};
use crate::extract::{extract_local_file, extract_page, ExtractionReport};
use crate::generate::{generate_llms_ctx, generate_llms_txt, mirror_path};
use crate::types::{Config, GenerateResult, PageResult, TitleSource};
use crate::BoxError;

/// Walk a directory recursively for HTML files.
fn walk_dir(dir: &Path) -> Vec<String> {
    let mut files = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return files;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let full = dir.join(&name);
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            let name_str = name.to_string_lossy();
            if name_str == "node_modules" || name_str == ".git" {
                continue;
            }
            files.extend(walk_dir(&full));
        } else {
            let ext = full.extension().and_then(|e| e.to_str()).unwrap_or("");
            if ext == "html" || ext == "htm" {
                files.push(full.to_string_lossy().into_owned());
            }
        }
    }
    files
}

/// Resolve a path against cwd lexically.
pub(crate) fn resolve_path(cwd: &Path, input: &str) -> PathBuf {
    let raw = Path::new(input);
    let joined = if raw.is_absolute() {
        raw.to_path_buf()
    } else {
        cwd.join(raw)
    };
    let mut out = PathBuf::new();
    for comp in joined.components() {
        match comp {
            Component::Prefix(p) => out.push(p.as_os_str()),
            Component::RootDir => out.push(comp.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push(comp.as_os_str());
                }
            }
            Component::Normal(part) => out.push(part),
        }
    }
    out
}

/// Base that extractLocalFile resolves directory builds against.
const LOCAL_BASE: &str = "http://localhost";

/// Matches a markdown link or image destination: the `](dest)` part.
static LINK_DESTINATION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(!?\[[^\]]*\]\()([^)\s]+)([^)]*\))").unwrap());

/// The absolute URL a page's content was resolved against during extraction.
fn page_source_url(page: &PageResult, config: &Config) -> String {
    if config.url.as_deref().map(|u| !u.is_empty()).unwrap_or(false) {
        return page.url.clone();
    }
    // Directory builds carry a relative path; extraction used LOCAL_BASE.
    match Url::parse(LOCAL_BASE).and_then(|base| base.join(&page.url)) {
        Ok(u) => u.to_string(),
        Err(_) => LOCAL_BASE.to_string(),
    }
}

fn url_tail(u: &Url) -> String {
    let mut tail = u.path().to_string();
    if let Some(q) = u.query() {
        if !q.is_empty() {
            tail.push('?');
            tail.push_str(q);
        }
    }
    if let Some(f) = u.fragment() {
        if !f.is_empty() {
            tail.push('#');
            tail.push_str(f);
        }
    }
    tail
}

/// Point every same-site link in a mirror at the publish origin.
fn rewrite_links(markdown: &str, source_url: &str, base_url: &str) -> String {
    let Ok(source) = Url::parse(source_url) else {
        return markdown.to_string();
    };
    let Ok(base) = Url::parse(base_url) else {
        return markdown.to_string();
    };
    LINK_DESTINATION
        .replace_all(markdown, |caps: &regex::Captures| -> String {
            let whole = caps.get(0).map(|m| m.as_str()).unwrap_or("");
            let open = caps.get(1).map(|m| m.as_str()).unwrap_or("");
            let dest = caps.get(2).map(|m| m.as_str()).unwrap_or("");
            let close = caps.get(3).map(|m| m.as_str()).unwrap_or("");
            // An in-page anchor reads better left relative.
            if dest.starts_with('#') {
                return whole.to_string();
            }
            let Ok(absolute) = source.join(dest) else {
                return whole.to_string();
            };
            // mailto:, tel: and genuinely external links keep their destination.
            if absolute.origin() != source.origin() {
                return whole.to_string();
            }
            let tail = url_tail(&absolute);
            match base.join(&tail) {
                Ok(rebased) => format!("{open}{rebased}{close}"),
                Err(_) => whole.to_string(),
            }
        })
        .into_owned()
}

/// Resolve titles across the whole site.
fn resolve_titles(pages: &mut [PageResult], diagnostics: &mut Diagnostics) {
    let mut groups: Vec<(String, Vec<usize>)> = Vec::new();
    for (i, page) in pages.iter().enumerate() {
        if let Some((_, group)) = groups.iter_mut().find(|(t, _)| t == &page.title) {
            group.push(i);
        } else {
            groups.push((page.title.clone(), vec![i]));
        }
    }

    let mut repaired = 0usize;
    for (title, group) in groups {
        if group.len() < 2 {
            continue;
        }
        let fallbacks: Vec<String> = group
            .iter()
            .filter_map(|&i| {
                pages[i]
                    .fallback_title
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
            })
            .collect();
        let distinct: HashSet<&String> = fallbacks.iter().collect();
        let all_distinct = fallbacks.len() == group.len() && distinct.len() == group.len();
        if !all_distinct {
            continue;
        }

        for &i in &group {
            let next = pages[i]
                .fallback_title
                .as_deref()
                .expect("fallback title checked above")
                .trim()
                .to_string();
            // The mirror's H1 was written from the old title.
            pages[i].markdown = pages[i]
                .markdown
                .replacen(&format!("# {title}"), &format!("# {next}"), 1);
            pages[i].title = next;
            repaired += 1;
        }
    }

    if repaired > 0 {
        diagnostics.add(
            Diagnostic::new(
                DiagnosticLevel::Info,
                "title-fallback",
                format!("{repaired} pages shared one og:title; used each page's <title> instead"),
            )
            .with_detail(
                "Add a per-page og:title to control this, or pass --title-source og to keep the shared one.",
            ),
        );
    }

    // Anything still duplicated could not be repaired — report it.
    check_duplicate_titles(pages, diagnostics);
}

fn locale_compare(a: &str, b: &str) -> Ordering {
    a.to_lowercase()
        .cmp(&b.to_lowercase())
        .then_with(|| a.cmp(b))
}

/// Main function — crawl/read + extract + generate.
pub fn agent_ready(config: &Config) -> Result<GenerateResult, BoxError> {
    // Default output dir: use URL hostname if available, otherwise generic
    let mut default_out = "./rustmark-output".to_string();
    if let Some(url) = config.url.as_deref().filter(|u| !u.is_empty()) {
        if let Ok(parsed) = Url::parse(url) {
            let hostname = parsed.host_str().unwrap_or("");
            let host = hostname.strip_prefix("www.").unwrap_or(hostname);
            default_out = format!("./{host}-md");
        }
    }

    let cwd = env::current_dir()?;
    let out_dir_input = config
        .out_dir
        .as_deref()
        .filter(|s| !s.is_empty())
        .unwrap_or(&default_out);
    let out_dir_path = resolve_path(&cwd, out_dir_input);
    let out_dir_string = out_dir_path.to_string_lossy().into_owned();

    let mut diagnostics = Diagnostics::new();
    let mut pages: Vec<PageResult> = Vec::new();
    let mut reports: HashMap<String, ExtractionReport> = HashMap::new();

    if let Some(url) = config.url.as_deref().filter(|u| !u.is_empty()) {
        // Crawl a live website
        let _ = url;
        let crawled = crawl_site(config, Some(&mut diagnostics))?;

        for item in crawled {
            let outcome = extract_page(&item.url, &item.html, config);
            match outcome {
                None => {
                    let pathname = Url::parse(&item.url)
                        .map(|u| u.path().to_string())
                        .unwrap_or_default();
                    diagnostics.add(
                        Diagnostic::new(
                            DiagnosticLevel::Warn,
                            "no-content",
                            format!("{pathname} — no extractable content, page skipped"),
                        )
                        .with_page(pathname),
                    );
                }
                Some(outcome) => {
                    reports.insert(outcome.page.path.clone(), outcome.report);
                    pages.push(outcome.page);
                }
            }
        }
    } else if let Some(dir_input) = config.dir.as_deref().filter(|d| !d.is_empty()) {
        // Read local directory
        let dir_path = resolve_path(&cwd, dir_input);
        let dir_string = dir_path.to_string_lossy().into_owned();
        let html_files = walk_dir(&dir_path);

        for file in html_files {
            let html = fs::read_to_string(&file)?;
            let outcome = extract_local_file(&file, &html, &dir_string, config);
            match outcome {
                None => {
                    let page = file.replacen(&dir_string, "", 1);
                    diagnostics.add(
                        Diagnostic::new(
                            DiagnosticLevel::Warn,
                            "no-content",
                            format!("{page} — no extractable content, file skipped"),
                        )
                        .with_page(page),
                    );
                }
                Some(outcome) => {
                    reports.insert(outcome.page.path.clone(), outcome.report);
                    pages.push(outcome.page);
                }
            }
        }
    } else {
        return Err("Either 'url' or 'dir' must be specified".into());
    }

    if pages.is_empty() {
        return Err("No pages with extractable content found".into());
    }

    // Sort pages: index first, then alphabetically
    pages.sort_by(|a, b| {
        let a_index = a.path == "/" || a.path == "/index";
        let b_index = b.path == "/" || b.path == "/index";
        if a_index {
            return Ordering::Less;
        }
        if b_index {
            return Ordering::Greater;
        }
        locale_compare(&a.path, &b.path)
    });

    match config.title_source {
        Some(TitleSource::Og) | Some(TitleSource::Title) => {
            check_duplicate_titles(&pages, &mut diagnostics);
        }
        _ => resolve_titles(&mut pages, &mut diagnostics),
    }

    // Mirror collisions: two source pages can normalise to the same mirror path.
    let mut by_mirror: Vec<(String, Vec<usize>)> = Vec::new();
    for (i, page) in pages.iter().enumerate() {
        let target = mirror_path(page);
        if let Some((_, group)) = by_mirror.iter_mut().find(|(t, _)| t == &target) {
            group.push(i);
        } else {
            by_mirror.push((target, vec![i]));
        }
    }
    for (target, group) in by_mirror {
        if group.len() < 2 {
            continue;
        }
        let urls = group
            .iter()
            .map(|&i| pages[i].url.clone())
            .collect::<Vec<_>>()
            .join(", ");
        diagnostics.add(
            Diagnostic::new(
                DiagnosticLevel::Warn,
                "mirror-collision",
                format!(
                    "{} pages write to {target}; only the last survives",
                    group.len()
                ),
            )
            .with_page(target)
            .with_detail(urls),
        );
    }

    // Content-loss guard, per page.
    for page in &pages {
        if let Some(report) = reports.get(&page.path) {
            check_content_loss(&page.path, report.source, report.output, &mut diagnostics);
            check_conversion_loss(
                &page.path,
                report.lost_icons,
                report.degraded_tables,
                &mut diagnostics,
            );
        }
    }

    // Point mirror links at the publish origin.
    if let Some(base_url) = config.base_url.as_deref().filter(|b| !b.is_empty()) {
        if Url::parse(base_url).is_ok() {
            for page in &mut pages {
                let source = page_source_url(page, config);
                page.markdown = rewrite_links(&page.markdown, &source, base_url);
            }
        }
    }

    // Generate output files
    let llms_txt = generate_llms_txt(&pages, config);
    let llms_ctx = if config.llms_ctx != Some(false) {
        Some(generate_llms_ctx(&pages, config))
    } else {
        None
    };

    let result = GenerateResult {
        pages,
        llms_txt,
        llms_ctx,
        output_dir: out_dir_string,
        diagnostics: diagnostics.all().to_vec(),
    };

    // An audit inspects; it does not write.
    if config.report == Some(true) {
        return Ok(result);
    }

    fs::create_dir_all(&out_dir_path)?;

    if config.llms_txt != Some(false) {
        fs::write(out_dir_path.join("llms.txt"), &result.llms_txt)?;
    }
    if let Some(ctx) = &result.llms_ctx {
        fs::write(out_dir_path.join("llms-ctx.txt"), ctx)?;
    }

    // Write per-page .md files
    for page in &result.pages {
        let rel = mirror_path(page);
        let full_path = out_dir_path.join(rel.trim_start_matches('/'));
        if let Some(parent) = full_path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&full_path, &page.markdown)?;
    }

    Ok(result)
}
