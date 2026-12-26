mod common;

use common::*;
use rustmark::diagnostics::{
    check_content_loss, check_duplicate_titles, measure_dom, measure_markdown, render_report,
    ContentMetrics, Diagnostic, DiagnosticLevel, Diagnostics,
};
use rustmark::generate::{generate_llms_ctx, generate_llms_txt};
use rustmark::glob::{glob_to_regexp, matches_any_glob};
use rustmark::types::{Config, ExternalEntry, PageResult, SectionSpec};

fn pg(url: &str, path: &str, title: &str, markdown: &str, description: Option<&str>) -> PageResult {
    PageResult {
        url: url.to_string(),
        path: path.to_string(),
        title: title.to_string(),
        markdown: markdown.to_string(),
        description: description.map(str::to_string),
        section: None,
        fallback_title: None,
    }
}

fn sample_pages() -> Vec<PageResult> {
    vec![
        pg(
            "http://localhost:3000/",
            "/index",
            "Home",
            "# Home\n\nWelcome. See [pricing](http://localhost:3000/pricing).",
            Some("The home page"),
        ),
        pg(
            "http://localhost:3000/docs/start",
            "/docs/start",
            "Getting Started",
            "# Getting Started\n\nInstall it.",
            None,
        ),
        pg(
            "http://localhost:3000/pricing",
            "/pricing",
            "Pricing",
            "# Pricing\n\nPlans.",
            None,
        ),
    ]
}

fn sections(entries: Vec<(&str, SectionSpec)>) -> Option<Vec<(String, SectionSpec)>> {
    Some(
        entries
            .into_iter()
            .map(|(name, spec)| (name.to_string(), spec))
            .collect(),
    )
}

fn globs(items: &[&str]) -> SectionSpec {
    SectionSpec::Globs(items.iter().map(|s| s.to_string()).collect())
}

fn ext(items: &[(&str, &str, Option<&str>)]) -> SectionSpec {
    SectionSpec::External(
        items
            .iter()
            .map(|(title, url, desc)| ExternalEntry {
                title: title.to_string(),
                url: url.to_string(),
                description: desc.map(str::to_string),
            })
            .collect(),
    )
}

#[test]
fn glob_double_star_and_single_star() {
    assert!(matches_any_glob("/docs/a/b", &["/docs/**".into()]));
    assert!(matches_any_glob("/docs/a", &["/docs/*".into()]));
    assert!(!matches_any_glob("/docs/a/b", &["/docs/*".into()]));
    assert!(glob_to_regexp("/docs/v1.0/**").unwrap().is_match("/docs/v1.0/intro"));
    assert!(!glob_to_regexp("/docs/v1.0/**").unwrap().is_match("/docs/v1X0/intro"));
    assert!(!matches_any_glob("/x", &["[invalid".into()]));
}

// --- diagnostics ---

fn metrics() -> ContentMetrics {
    ContentMetrics {
        text_length: 1000,
        headings: 5,
        tables: 1,
        lists: 2,
        links: 10,
    }
}

#[test]
fn collapsed_page_is_flagged() {
    let mut d = Diagnostics::new();
    check_content_loss(
        "/pricing",
        metrics(),
        ContentMetrics {
            text_length: 80,
            headings: 1,
            tables: 0,
            ..metrics()
        },
        &mut d,
    );
    let found = d.by_code("content-loss");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].level, DiagnosticLevel::Warn);
    assert!(found[0].message.contains("/pricing"));
    assert!(found[0].message.contains("8% of source text"));
    assert!(found[0].message.contains("4 headings lost"));
    assert!(found[0].message.contains("1 table lost"));
}

#[test]
fn faithful_page_is_not_flagged() {
    let mut d = Diagnostics::new();
    check_content_loss(
        "/about",
        metrics(),
        ContentMetrics {
            text_length: 950,
            ..metrics()
        },
        &mut d,
    );
    assert_eq!(d.all().len(), 0);
}

#[test]
fn lost_table_flagged_even_when_text_survives() {
    let mut d = Diagnostics::new();
    check_content_loss(
        "/pricing",
        metrics(),
        ContentMetrics {
            tables: 0,
            ..metrics()
        },
        &mut d,
    );
    assert_eq!(d.by_code("content-loss").len(), 1);
    assert!(d.all()[0].message.contains("1 table lost"));
}

#[test]
fn short_pages_do_not_trip_ratio_check() {
    let mut d = Diagnostics::new();
    check_content_loss(
        "/tiny",
        ContentMetrics {
            text_length: 100,
            headings: 1,
            tables: 0,
            lists: 0,
            links: 10,
        },
        ContentMetrics {
            text_length: 20,
            headings: 1,
            tables: 0,
            lists: 0,
            links: 10,
        },
        &mut d,
    );
    assert_eq!(d.all().len(), 0);
}

#[test]
fn markdown_measurement_counts_structures() {
    let md = [
        "# Title",
        "",
        "## Section",
        "",
        "| A | B |",
        "| --- | --- |",
        "| 1 | 2 |",
        "",
        "- one",
        "- two",
        "",
        "See [docs](/docs).",
    ]
    .join("\n");
    let m = measure_markdown(&md);
    assert_eq!(m.headings, 2);
    assert_eq!(m.tables, 1);
    assert_eq!(m.lists, 1);
    assert_eq!(m.links, 1);
}

#[test]
fn dom_measurement_counts_structures() {
    let doc = dom_smoothie::dom_query::Document::from(
        "<body><h1>a</h1><h2>b</h2><table><tr><td>x</td></tr></table><ul><li>1</li></ul><a href='/x'>l</a></body>",
    );
    let body = doc.body().unwrap();
    let m = measure_dom(&body);
    assert_eq!(m.headings, 2);
    assert_eq!(m.tables, 1);
    assert_eq!(m.lists, 1);
    assert_eq!(m.links, 1);
}

#[test]
fn duplicate_titles_report_fallback() {
    let mut d = Diagnostics::new();
    let mut a = pg("/", "/", "Example — the tagline", "#", None);
    a.fallback_title = Some("Example — the tagline".into());
    let mut b = pg("/pricing", "/pricing", "Example — the tagline", "#", None);
    b.fallback_title = Some("Pricing — Example".into());
    let mut c = pg("/about", "/about", "Example — the tagline", "#", None);
    c.fallback_title = Some("About — Example".into());
    check_duplicate_titles(&[a, b, c], &mut d);
    let found = d.by_code("duplicate-title");
    assert_eq!(found.len(), 1);
    assert!(found[0]
        .message
        .contains("3 pages share the title \"Example — the tagline\""));
    assert!(found[0].detail.as_deref().unwrap().contains("Pricing — Example"));
}

#[test]
fn distinct_titles_no_finding() {
    let mut d = Diagnostics::new();
    check_duplicate_titles(
        &[
            pg("/", "/", "Home", "#", None),
            pg("/x", "/x", "X", "#", None),
        ],
        &mut d,
    );
    assert_eq!(d.all().len(), 0);
}

#[test]
fn report_orders_most_severe_first() {
    let mut d = Diagnostics::new();
    d.add(Diagnostic::new(
        DiagnosticLevel::Warn,
        "content-loss",
        "/about — output is 11% of source text",
    ));
    d.add(Diagnostic::new(
        DiagnosticLevel::Ok,
        "extracted",
        "12 pages extracted cleanly",
    ));
    d.add(Diagnostic::new(
        DiagnosticLevel::Error,
        "no-llms",
        "no /llms.txt",
    ));
    let out = render_report("example.com", &d);
    assert!(out.find("✗ no /llms.txt") < out.find("⚠ /about"));
    assert!(out.find("⚠ /about") < out.find("✓ 12 pages"));
    assert!(!out.contains("% agent-ready"));
}

// --- generate ---

#[test]
fn base_url_makes_emitted_urls_absolute() {
    let pages = sample_pages();
    let cfg = Config {
        base_url: Some("https://example.com".into()),
        ..Default::default()
    };
    let txt = generate_llms_txt(&pages, &cfg);
    assert!(txt.contains("(https://example.com/index.html.md)"));
    assert!(txt.contains("(https://example.com/pricing.html.md)"));
    assert!(txt.contains("(https://example.com/docs/start.html.md)"));
    assert!(!txt.contains("localhost"));
}

#[test]
fn without_base_url_links_stay_relative() {
    let txt = generate_llms_txt(&sample_pages(), &Config::default());
    assert!(txt.contains("(/pricing.html.md)"));
    assert!(!txt.contains("https://example.com"));
}

#[test]
fn ctx_source_lines_use_publish_origin() {
    let pages = sample_pages();
    let cfg = Config {
        base_url: Some("https://example.com".into()),
        ..Default::default()
    };
    let ctx = generate_llms_ctx(&pages, &cfg);
    assert!(ctx.contains("Source: https://example.com/pricing"));
    assert!(!ctx.contains("Source: http://localhost"));
}

#[test]
fn ctx_falls_back_to_crawl_url() {
    let ctx = generate_llms_ctx(&sample_pages(), &Config::default());
    assert!(ctx.contains("Source: http://localhost:3000/pricing"));
}

#[test]
fn section_can_hold_external_entries() {
    let cfg = Config {
        sections: sections(vec![
            ("Docs", globs(&["/docs/**"])),
            (
                "For agents and developers",
                ext(&[
                    (
                        "OpenAPI specification",
                        "https://api.example.com/openapi.json",
                        Some("Every endpoint, request and response"),
                    ),
                    ("CLI", "https://example.com/package/@example/cli", None),
                ]),
            ),
        ]),
        ..Default::default()
    };
    let txt = generate_llms_txt(&sample_pages(), &cfg);
    assert!(txt.contains("## For agents and developers"));
    assert!(txt.contains(
        "- [OpenAPI specification](https://api.example.com/openapi.json): Every endpoint"
    ));
    assert!(txt.contains("- [CLI](https://example.com/package/@example/cli)\n"));
}

#[test]
fn external_only_section_survives() {
    let cfg = Config {
        sections: sections(vec![
            ("Nothing", globs(&["/no-such/**"])),
            ("External", ext(&[("Spec", "https://example.com/spec", None)])),
        ]),
        ..Default::default()
    };
    let txt = generate_llms_txt(&sample_pages(), &cfg);
    assert!(!txt.contains("## Nothing"));
    assert!(txt.contains("## External"));
}

#[test]
fn section_accepts_several_globs() {
    let cfg = Config {
        sections: sections(vec![("Everything", globs(&["/docs/**", "/pricing"]))]),
        ..Default::default()
    };
    let txt = generate_llms_txt(&sample_pages(), &cfg);
    let section = txt.split("## Everything").nth(1).unwrap();
    assert!(section.contains("Getting Started"));
    assert!(section.contains("Pricing"));
}

#[test]
fn notes_rendered_above_link_list() {
    let cfg = Config {
        notes: Some(vec![
            "Built from the 2026-01 release.".into(),
            "Prices exclude tax.".into(),
        ]),
        ..Default::default()
    };
    let txt = generate_llms_txt(&sample_pages(), &cfg);
    assert!(txt.contains("Built from the 2026-01 release."));
    assert!(txt.contains("Prices exclude tax."));
    assert!(txt.find("Prices exclude tax.").unwrap() < txt.find("](/index.html.md)").unwrap());
}

#[test]
fn sections_keep_declared_order() {
    let cfg = Config {
        sections: sections(vec![("Pricing", globs(&["/pricing"])), ("Docs", globs(&["/docs/**"]))]),
        ..Default::default()
    };
    let txt = generate_llms_txt(&sample_pages(), &cfg);
    assert!(txt.find("## Pricing").unwrap() < txt.find("## Docs").unwrap());
}

#[test]
fn external_entries_obey_base_url() {
    let cfg = Config {
        base_url: Some("https://mysite.com".into()),
        sections: sections(vec![(
            "Ext",
            ext(&[
                ("Spec", "/openapi.json", None),
                ("Offsite", "https://other.example/x", None),
            ]),
        )]),
        ..Default::default()
    };
    let txt = generate_llms_txt(&sample_pages(), &cfg);
    assert!(txt.contains("[Spec](https://mysite.com/openapi.json)"));
    assert!(txt.contains("[Offsite](https://other.example/x)"));
}

#[test]
fn ctx_source_keeps_real_extension_and_query() {
    let with_ext = vec![pg(
        "http://localhost:3000/guide.html",
        "/guide",
        "Guide",
        "# Guide",
        None,
    )];
    let cfg = Config {
        base_url: Some("https://mysite.com".into()),
        ..Default::default()
    };
    let ctx = generate_llms_ctx(&with_ext, &cfg);
    assert!(ctx.contains("Source: https://mysite.com/guide.html"));
    assert!(!ctx.contains("Source: https://mysite.com/guide\n"));
    assert!(!ctx.contains("localhost"));

    let with_query = vec![pg(
        "http://localhost:3000/doc?v=2",
        "/doc",
        "Doc",
        "# Doc",
        None,
    )];
    let ctx = generate_llms_ctx(&with_query, &cfg);
    assert!(ctx.contains("Source: https://mysite.com/doc?v=2"));
}

#[test]
fn glob_literal_dot_cannot_match_any_character() {
    let versioned = vec![
        pg("/", "/docs/v1X0/intro", "Wrong", "#", None),
        pg("/", "/docs/v1.0/intro", "Right", "#", None),
    ];
    let cfg = Config {
        sections: sections(vec![("Docs", globs(&["/docs/v1.0/**"]))]),
        ..Default::default()
    };
    let txt = generate_llms_txt(&versioned, &cfg);
    let section = txt.split("## Docs").nth(1).unwrap_or("");
    assert!(section.contains("Right"));
    assert!(!section.contains("Wrong"));
}

#[test]
fn awkward_titles_and_descriptions_stay_on_one_line() {
    let awkward = vec![pg(
        "/",
        "/p",
        "Guide [v2]",
        "# Guide",
        Some("First line.\nSecond line."),
    )];
    let txt = generate_llms_txt(&awkward, &Config::default());
    let entries: Vec<&str> = txt.lines().filter(|l| l.starts_with("- ")).collect();
    assert_eq!(entries.len(), 1);
    assert!(entries[0].contains("First line. Second line."));
    assert!(entries[0].contains("\\[v2\\]"));
}

#[test]
fn rewrite_links_on_directory_build() {
    let dir = temp_dir("rustmark-base");
    let site = dir.join("site");
    std::fs::create_dir_all(&site).unwrap();
    let html = format!(
        "<!doctype html><html><head><title>Home</title></head><body><main><h1>Home</h1><p>{}</p><p>See <a href=\"/pricing\">pricing</a>, <a href=\"docs/start\">docs</a>, <a href=\"https://other.example/x\">elsewhere</a>, <a href=\"#top\">top</a>.</p></main></body></html>",
        filler()
    );
    std::fs::write(site.join("index.html"), html).unwrap();
    let out = dir.join("out");
    let cfg = Config {
        dir: Some(site.to_string_lossy().into_owned()),
        out_dir: Some(out.to_string_lossy().into_owned()),
        base_url: Some("https://mysite.com".into()),
        report: Some(true),
        ..Default::default()
    };
    let result = rustmark::agent_ready(&cfg).unwrap();
    let md = &result.pages[0].markdown;
    assert!(md.contains("[pricing](https://mysite.com/pricing)"), "{md}");
    assert!(md.contains("[docs](https://mysite.com/docs/start)"), "{md}");
    assert!(!md.contains("localhost"), "{md}");
    assert!(md.contains("[elsewhere](https://other.example/x)"), "{md}");
    assert!(md.contains("[top](#top)"), "{md}");
    let _ = std::fs::remove_dir_all(&dir);
}
