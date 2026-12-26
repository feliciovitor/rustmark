mod common;

use std::fs;
use std::path::PathBuf;
use std::time::Instant;

use common::{filler, page, pricing_table, temp_dir};
use rustmark::types::Config;

const BENCH_ITERATIONS: usize = 3;
const BENCH_PAGES: usize = 45;

/// A representative local site: prose, pricing tables with icons, code blocks,
/// lists and internal links across several sections.
fn build_fixture_site() -> PathBuf {
    let site = temp_dir("rustmark-bench-site");
    let sections = ["docs", "guides", "reference", "blog"];

    let home_body = format!(
        "<p>{}</p><p>See <a href=\"/docs/page-0.html\">the docs</a>.</p>",
        filler()
    );
    fs::write(
        site.join("index.html"),
        page("Home — Benchmark", None, &home_body),
    )
    .unwrap();

    for i in 0..BENCH_PAGES {
        let section = sections[i % sections.len()];
        let next = (i + 1) % BENCH_PAGES;
        let next_section = sections[next % sections.len()];
        let body = format!(
            "<section><h2>Overview</h2><p>{}</p><p>{}</p></section>\
             <section><h2>Plans</h2>{}</section>\
             <section><h2>Example</h2><pre><code class=\"language-text\">value = {i}\nprint(value)</code></pre></section>\
             <section><h2>Steps</h2><ol><li>First step with <a href=\"/{next_section}/page-{next}.html\">a link</a></li><li>Second with <code>inline code</code></li></ol></section>\
             <div class=\"promo\">Promo block</div>",
            filler(),
            "Additional detail that makes the article substantial. ".repeat(12),
            pricing_table(),
        );
        let dir = site.join(section);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join(format!("page-{i}.html")),
            page(&format!("Page {i} — Benchmark"), None, &body),
        )
        .unwrap();
    }
    site
}

fn median(values: &[f64]) -> f64 {
    let mut sorted = values.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let mid = sorted.len() / 2;
    if sorted.len() % 2 == 0 {
        (sorted[mid - 1] + sorted[mid]) / 2.0
    } else {
        sorted[mid]
    }
}

#[test]
fn benchmarks_site_processing_in_rust() {
    let work_dir = temp_dir("rustmark-bench");
    let site = build_fixture_site();
    let out_dir = work_dir.join("out");

    let cfg = Config {
        dir: Some(site.to_string_lossy().into_owned()),
        out_dir: Some(out_dir.to_string_lossy().into_owned()),
        title: Some("Benchmark".into()),
        base_url: Some("https://example.com".into()),
        ..Default::default()
    };

    let warmup = rustmark::agent_ready(&cfg).expect("rust warmup");
    assert!(!warmup.pages.is_empty());

    let mut times = Vec::with_capacity(BENCH_ITERATIONS);
    let mut pages = 0;
    for _ in 0..BENCH_ITERATIONS {
        let start = Instant::now();
        let result = rustmark::agent_ready(&cfg).expect("rust run");
        times.push(start.elapsed().as_secs_f64() * 1000.0);
        pages = result.pages.len();
    }

    let expected_pages = BENCH_PAGES + 1;
    assert_eq!(pages, expected_pages, "unexpected page count");
    assert!(
        out_dir.join("llms.txt").exists(),
        "Rust should write llms.txt"
    );

    let median_ms = median(&times);
    println!(
        "workload: {expected_pages} pages, {BENCH_ITERATIONS} iterations (warmup excluded)"
    );
    println!(
        "Rust: median {median_ms:.1} ms (runs: {:?})",
        times
            .iter()
            .map(|t| (t * 10.0).round() / 10.0)
            .collect::<Vec<_>>()
    );

    let _ = fs::remove_dir_all(&work_dir);
    let _ = fs::remove_dir_all(&site);
}
