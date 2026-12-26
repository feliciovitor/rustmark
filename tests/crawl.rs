mod common;

use common::*;
use rustmark::crawl::{crawl_site, reconcile_sitemap_urls, ForeignSitemapError};
use rustmark::diagnostics::Diagnostics;
use rustmark::types::{Config, SitemapOrigin};

fn with_local_site() -> FixtureSite {
    let sitemap = production_sitemap(&["/", "/pricing", "/about"], "https://example.com");
    let home = page("Home", None, "<p>LOCAL BUILD home content here.</p>");
    let pricing = page("Pricing", None, "<p>LOCAL BUILD pricing is $10.</p>");
    let about = page("About", None, "<p>LOCAL BUILD about content.</p>");
    serve_fixtures(vec![
        ("/sitemap.xml", "application/xml", &sitemap),
        ("/", "text/html", &home),
        ("/pricing", "text/html", &pricing),
        ("/about", "text/html", &about),
    ])
}

#[test]
fn production_sitemap_served_from_localhost_crawls_localhost() {
    let site = with_local_site();
    let mut diagnostics = Diagnostics::new();
    let cfg = Config {
        url: Some(site.origin.clone()),
        ..Default::default()
    };
    let results = crawl_site(&cfg, Some(&mut diagnostics)).expect("crawl");
    assert_eq!(results.len(), 3);
    for result in &results {
        assert!(
            result.url.starts_with(&site.origin),
            "crawled {}",
            result.url
        );
        assert!(result.html.contains("LOCAL BUILD"));
    }
    let rewritten = diagnostics.by_code("sitemap-rewritten");
    assert_eq!(rewritten.len(), 1);
    assert!(rewritten[0].message.contains("example.com"));
}

#[test]
fn sitemap_origin_strict_refuses_and_explains() {
    let site = with_local_site();
    let mut diagnostics = Diagnostics::new();
    let cfg = Config {
        url: Some(site.origin.clone()),
        sitemap_origin: Some(SitemapOrigin::Strict),
        ..Default::default()
    };
    let err = crawl_site(&cfg, Some(&mut diagnostics)).unwrap_err();
    let foreign = err
        .downcast_ref::<ForeignSitemapError>()
        .expect("should be ForeignSitemapError");
    let message = foreign.to_string();
    assert!(message.contains("different origin"), "{message}");
    assert!(message.contains("example.com"), "{message}");
    assert!(message.contains(&site.origin), "{message}");
}

#[test]
fn same_origin_sitemap_left_alone() {
    let mut diagnostics = Diagnostics::new();
    let urls = vec![
        "http://localhost:3000/".to_string(),
        "http://localhost:3000/pricing".to_string(),
    ];
    let out = reconcile_sitemap_urls(
        urls.clone(),
        "http://localhost:3000",
        SitemapOrigin::Rewrite,
        Some(&mut diagnostics),
    )
    .unwrap();
    assert_eq!(out, urls);
    assert_eq!(diagnostics.all().len(), 0);
}

#[test]
fn rewrite_preserves_path_and_query() {
    let out = reconcile_sitemap_urls(
        vec!["https://example.com/docs/page?v=2".to_string()],
        "http://localhost:3000",
        SitemapOrigin::Rewrite,
        None,
    )
    .unwrap();
    assert_eq!(out, vec!["http://localhost:3000/docs/page?v=2"]);
}

#[test]
fn follow_mode_keeps_old_behaviour_but_warns() {
    let mut diagnostics = Diagnostics::new();
    let urls = vec!["https://example.com/pricing".to_string()];
    let out = reconcile_sitemap_urls(
        urls.clone(),
        "http://localhost:3000",
        SitemapOrigin::Follow,
        Some(&mut diagnostics),
    )
    .unwrap();
    assert_eq!(out, urls);
    let warned = diagnostics.by_code("sitemap-foreign-origin");
    assert_eq!(warned.len(), 1);
}

#[test]
fn pages_that_cannot_be_fetched_are_reported() {
    let sitemap = production_sitemap(&["/", "/missing"], "https://example.com");
    let home = page("Home", None, "<p>LOCAL BUILD home.</p>");
    let site = serve_fixtures(vec![
        ("/sitemap.xml", "application/xml", &sitemap),
        ("/", "text/html", &home),
    ]);
    let mut diagnostics = Diagnostics::new();
    let cfg = Config {
        url: Some(site.origin.clone()),
        ..Default::default()
    };
    let results = crawl_site(&cfg, Some(&mut diagnostics)).unwrap();
    assert_eq!(results.len(), 1);
    let failures = diagnostics.by_code("fetch-failed");
    assert_eq!(failures.len(), 1);
    assert!(failures[0].detail.as_deref().unwrap().contains("missing"));
}

#[test]
fn strict_refuses_index_whose_children_are_off_origin() {
    let index = production_sitemap_index(&["/sitemap-pages.xml"], "https://example.com");
    let pages = production_sitemap(&["/", "/pricing"], "https://example.com");
    let home = page("Home", None, "<p>LOCAL BUILD home content.</p>");
    let pricing = page("Pricing", None, "<p>LOCAL BUILD pricing.</p>");
    let site = serve_fixtures(vec![
        ("/sitemap.xml", "application/xml", &index),
        ("/sitemap-pages.xml", "application/xml", &pages),
        ("/", "text/html", &home),
        ("/pricing", "text/html", &pricing),
    ]);
    let cfg = Config {
        url: Some(site.origin.clone()),
        sitemap_origin: Some(SitemapOrigin::Strict),
        ..Default::default()
    };
    let err = crawl_site(&cfg, Some(&mut Diagnostics::new())).unwrap_err();
    let foreign = err
        .downcast_ref::<ForeignSitemapError>()
        .expect("should refuse");
    assert!(foreign.to_string().contains("example.com"));
}

#[test]
fn index_with_off_origin_children_is_rewritten_and_crawled() {
    let index = production_sitemap_index(&["/sitemap-pages.xml"], "https://example.com");
    let pages = production_sitemap(&["/", "/pricing"], "https://example.com");
    let home = page("Home", None, "<p>LOCAL BUILD home content.</p>");
    let pricing = page("Pricing", None, "<p>LOCAL BUILD pricing.</p>");
    let site = serve_fixtures(vec![
        ("/sitemap.xml", "application/xml", &index),
        ("/sitemap-pages.xml", "application/xml", &pages),
        ("/", "text/html", &home),
        ("/pricing", "text/html", &pricing),
    ]);
    let mut diagnostics = Diagnostics::new();
    let cfg = Config {
        url: Some(site.origin.clone()),
        ..Default::default()
    };
    let results = crawl_site(&cfg, Some(&mut diagnostics)).unwrap();
    assert_eq!(results.len(), 2);
    for r in &results {
        assert!(r.url.starts_with(&site.origin));
        assert!(r.html.contains("LOCAL BUILD"));
    }
    assert!(diagnostics.by_code("sitemap-rewritten").len() >= 1);
}
