mod common;

use common::*;
use rustmark::types::{Config, TitleSource};

#[test]
fn shared_og_title_repaired_from_page_titles() {
    let shared = "Example — the tagline";
    let sitemap = production_sitemap(&["/", "/pricing", "/about"], "https://example.com");
    let home = page(
        "Home — Example",
        Some(shared),
        "<p>Home body text here.</p>",
    );
    let pricing = page(
        "Pricing — Example",
        Some(shared),
        "<p>Pricing body text.</p>",
    );
    let about = page("About — Example", Some(shared), "<p>About body text.</p>");
    let site = serve_fixtures(vec![
        ("/sitemap.xml", "application/xml", &sitemap),
        ("/", "text/html", &home),
        ("/pricing", "text/html", &pricing),
        ("/about", "text/html", &about),
    ]);
    let cfg = Config {
        url: Some(site.origin.clone()),
        report: Some(true),
        ..Default::default()
    };
    let result = rustmark::agent_ready(&cfg).unwrap();
    let mut titles: Vec<&str> = result.pages.iter().map(|p| p.title.as_str()).collect();
    titles.sort();
    assert_eq!(
        titles,
        vec!["About — Example", "Home — Example", "Pricing — Example"]
    );
    assert_eq!(
        result
            .diagnostics
            .iter()
            .filter(|d| d.code == "title-fallback")
            .count(),
        1
    );
    let pricing = result.pages.iter().find(|p| p.path == "/pricing").unwrap();
    assert!(pricing.markdown.starts_with("# Pricing — Example"));
}

#[test]
fn title_source_og_keeps_shared_title_and_warns() {
    let shared = "Example — the tagline";
    let sitemap = production_sitemap(&["/", "/pricing"], "https://example.com");
    let home = page(
        "Home — Example",
        Some(shared),
        "<p>Home body text here.</p>",
    );
    let pricing = page(
        "Pricing — Example",
        Some(shared),
        "<p>Pricing body text.</p>",
    );
    let site = serve_fixtures(vec![
        ("/sitemap.xml", "application/xml", &sitemap),
        ("/", "text/html", &home),
        ("/pricing", "text/html", &pricing),
    ]);
    let cfg = Config {
        url: Some(site.origin.clone()),
        report: Some(true),
        title_source: Some(TitleSource::Og),
        ..Default::default()
    };
    let result = rustmark::agent_ready(&cfg).unwrap();
    let titles: Vec<&str> = result.pages.iter().map(|p| p.title.as_str()).collect();
    assert_eq!(titles, vec![shared, shared]);
    assert_eq!(
        result
            .diagnostics
            .iter()
            .filter(|d| d.code == "duplicate-title")
            .count(),
        1
    );
}

#[test]
fn report_mode_writes_nothing() {
    let sitemap = production_sitemap(&["/"], "https://example.com");
    let home = page("Home", None, "<p>Home body text here for length.</p>");
    let site = serve_fixtures(vec![
        ("/sitemap.xml", "application/xml", &sitemap),
        ("/", "text/html", &home),
    ]);
    let dir = temp_dir("rustmark-report");
    let out = dir.join("out");
    let cfg = Config {
        url: Some(site.origin.clone()),
        out_dir: Some(out.to_string_lossy().into_owned()),
        report: Some(true),
        ..Default::default()
    };
    let result = rustmark::agent_ready(&cfg).unwrap();
    assert!(!result.pages.is_empty());
    assert!(!out.exists(), "report mode must not create the output directory");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn sparse_table_pruned_by_extraction_is_reported() {
    let sitemap = production_sitemap(&["/"], "https://example.com");
    let html = page("Pricing", None, &pricing_table());
    let site = serve_fixtures(vec![
        ("/sitemap.xml", "application/xml", &sitemap),
        ("/", "text/html", &html),
    ]);
    let cfg = Config {
        url: Some(site.origin.clone()),
        report: Some(true),
        ..Default::default()
    };
    let result = rustmark::agent_ready(&cfg).unwrap();
    let md = &result.pages[0].markdown;
    let flagged = result
        .diagnostics
        .iter()
        .any(|d| d.code == "content-loss" && d.message.contains("table"));
    assert!(
        md.contains("| --- |") || flagged,
        "a lost table must be reported: {md}"
    );
}

#[test]
fn two_pages_writing_one_mirror_file_are_reported() {
    let sitemap = production_sitemap(&["/guide", "/guide.html"], "https://example.com");
    let a = page("Guide", None, "<p>Extensionless guide body.</p>");
    let b = page("Guide", None, "<p>Extensioned guide body.</p>");
    let site = serve_fixtures(vec![
        ("/sitemap.xml", "application/xml", &sitemap),
        ("/guide", "text/html", &a),
        ("/guide.html", "text/html", &b),
    ]);
    let cfg = Config {
        url: Some(site.origin.clone()),
        report: Some(true),
        ..Default::default()
    };
    let result = rustmark::agent_ready(&cfg).unwrap();
    let collisions: Vec<_> = result
        .diagnostics
        .iter()
        .filter(|d| d.code == "mirror-collision")
        .collect();
    assert_eq!(collisions.len(), 1);
    assert!(collisions[0].message.contains("only the last survives"));
}

#[test]
fn directory_build_writes_llms_files_and_pages() {
    let dir = temp_dir("rustmark-dir");
    let site = dir.join("site");
    std::fs::create_dir_all(site.join("docs")).unwrap();
    let home = page("Home", None, "<p>Home body text here.</p>");
    let guide = page("Guide", None, "<p>Guide body text here.</p>");
    std::fs::write(site.join("index.html"), &home).unwrap();
    std::fs::write(site.join("docs").join("guide.html"), &guide).unwrap();
    let out = dir.join("out");
    let cfg = Config {
        dir: Some(site.to_string_lossy().into_owned()),
        out_dir: Some(out.to_string_lossy().into_owned()),
        title: Some("My Site".into()),
        ..Default::default()
    };
    let result = rustmark::agent_ready(&cfg).unwrap();
    assert_eq!(result.pages.len(), 2);
    assert!(out.join("llms.txt").exists());
    assert!(out.join("llms-ctx.txt").exists());
    assert!(out.join("index.html.md").exists());
    assert!(out.join("docs").join("guide.html.md").exists());
    let llms = std::fs::read_to_string(out.join("llms.txt")).unwrap();
    assert!(llms.starts_with("# My Site\n\n> "));
    assert!(llms.contains("[Home](/index.html.md)"));
    assert!(llms.contains("[Guide](/docs/guide.html.md)"));
    let _ = std::fs::remove_dir_all(&dir);
}
