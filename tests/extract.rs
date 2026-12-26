mod common;

use common::*;
use regex::Regex;
use rustmark::extract::extract_page;
use rustmark::types::{Config, TitleSource};

const URL_: &str = "http://x.test/pricing";

fn extract(html: &str, config: &Config) -> rustmark::extract::ExtractOutcome {
    extract_page(URL_, html, config).expect("page should extract")
}

#[test]
fn card_grid_every_row_present_and_ticks_distinguishable() {
    let cfg = Config::default();
    let html = page("Pricing", None, &pricing_cards());
    let outcome = extract(&html, &cfg);
    let md = &outcome.page.markdown;

    for (name, _) in PLANS {
        assert!(md.contains(&format!("### {name}")), "missing {name}");
    }
    for feature in FEATURES {
        let escaped = regex::escape(feature);
        let re = Regex::new(&escaped).unwrap();
        assert_eq!(re.find_iter(md).count(), PLANS.len(), "{feature}");
    }

    let split_re = Regex::new(r"(?m)^### ").unwrap();
    let sections: Vec<&str> = split_re.split(md).skip(1).collect();
    assert_eq!(sections.len(), PLANS.len());

    for (i, (name, flags)) in PLANS.iter().enumerate() {
        let section = sections[i];
        assert!(section.starts_with(name));
        let expected_yes = flags.iter().filter(|&&f| f != 0).count();
        let expected_no = flags.len() - expected_yes;
        assert_eq!(section.matches('✓').count(), expected_yes, "{name} ticks");
        assert_eq!(section.matches('—').count(), expected_no, "{name} crosses");
    }
    assert!(sections[0].contains("— Remove \"powered by\" badge"));
}

#[test]
fn comparison_table_renders_as_markdown_table() {
    let cfg = Config::default();
    let html = page("Pricing", None, &pricing_table());
    let outcome = extract(&html, &cfg);
    let md = &outcome.page.markdown;
    assert!(md.contains("| Feature | Free | Pro | Enterprise |"), "{md}");
    assert!(md.contains("| --- | --- | --- | --- |"), "{md}");
    assert_eq!(outcome.report.degraded_tables, 0);
    assert_eq!(outcome.report.lost_icons, 0);

    for (i, feature) in FEATURES.iter().enumerate() {
        let cells: Vec<&str> = PLANS
            .iter()
            .map(|(_, flags)| if flags[i] != 0 { "✓" } else { "—" })
            .collect();
        let row = format!("| {} | {} |", feature, cells.join(" | "));
        assert!(md.contains(&row), "row for {feature}: {md}");
    }
}

#[test]
fn icon_meaning_from_aria_title_use_class() {
    let cases = [
        (r#"<svg aria-label="included"></svg>"#, "✓"),
        (r#"<svg aria-label="not included"></svg>"#, "—"),
        ("<svg><title>Included</title></svg>", "✓"),
        (r##"<svg><use href="#icon-check"></use></svg>"##, "✓"),
        (r##"<svg><use href="#icon-cross"></use></svg>"##, "—"),
        (r#"<i class="icon-check"></i>"#, "✓"),
        (r#"<i class="icon-times"></i>"#, "—"),
    ];
    for (markup, expected) in cases {
        let (markdown, _, _) = to_markdown(&format!(
            "<table><tbody><tr><td>Feature</td><td>{markup}</td></tr></tbody></table>"
        ));
        assert!(
            markdown.contains(&format!("| Feature | {expected} |")),
            "{markup} => {markdown}"
        );
    }
}

#[test]
fn unreadable_icon_counted_as_lost() {
    let (_, lost, _) =
        to_markdown(r#"<table><tbody><tr><td>Feature</td><td><svg class="ico"></svg></td></tr></tbody></table>"#);
    assert_eq!(lost, 1);
}

#[test]
fn aria_hidden_decoration_not_counted_as_loss() {
    let (_, lost, _) = to_markdown(
        r#"<table><tbody><tr><td>Feature</td><td><svg aria-hidden="true"></svg></td></tr></tbody></table>"#,
    );
    assert_eq!(lost, 0);
}

#[test]
fn merged_cells_degrade_honestly() {
    let (markdown, _, degraded) = to_markdown(
        "<table><tbody><tr><td colspan='2'>Spans two</td></tr><tr><td>A</td><td>B</td></tr></tbody></table>",
    );
    assert_eq!(degraded, 1);
    assert!(markdown.contains("Spans two"));
    assert!(markdown.contains('A'));
}

#[test]
fn table_cell_pipe_does_not_break_row() {
    let (markdown, _, _) =
        to_markdown("<table><tbody><tr><td>a|b</td><td>c</td></tr></tbody></table>");
    assert!(markdown.contains("a\\|b"), "{markdown}");
}

#[test]
fn table_without_thead_still_gets_header_row() {
    let (markdown, _, degraded) = to_markdown(
        "<table><tbody><tr><td>A</td><td>B</td></tr><tr><td>C</td><td>D</td></tr></tbody></table>",
    );
    assert_eq!(degraded, 0);
    assert!(markdown.contains("| --- | --- |"), "{markdown}");
    assert!(markdown.contains("| A | B |"), "{markdown}");
    assert!(markdown.contains("| C | D |"), "{markdown}");
}

#[test]
fn strip_removes_only_what_it_matches() {
    let body = format!(
        "<section><h2>Features</h2><p>{}</p><div class=\"promo\">Limited offer</div></section><section><h2>FAQ</h2><p>{}</p></section>",
        "Feature detail text. ".repeat(20),
        "Frequently asked answer text. ".repeat(20)
    );
    let html = page("Pricing", None, &body);
    let before = extract(&html, &Config::default()).page.markdown;
    let cfg = Config {
        strip_selectors: Some(vec![".promo".into()]),
        ..Default::default()
    };
    let after = extract(&html, &cfg).page.markdown;

    assert!(before.contains("Limited offer"));
    assert!(!after.contains("Limited offer"));
    assert!(after.contains("## FAQ"), "{after}");
    assert!(after.contains("## Features"), "{after}");
    assert!(after.contains("Frequently asked answer text"));
    let lost = before.len() as i64 - after.len() as i64;
    assert!(lost < 100, "stripping one block cost {lost} chars");
}

#[test]
fn strip_source_restores_pre_0_2_behaviour() {
    let body = format!(
        "<section><h2>Features</h2><p>{}</p><div class=\"promo\">Offer</div></section>",
        "Detail. ".repeat(30)
    );
    let html = page("Pricing", None, &body);
    let cfg = Config {
        strip_selectors: Some(vec![".promo".into()]),
        strip_source: Some(true),
        ..Default::default()
    };
    let result = extract(&html, &cfg);
    assert!(!result.page.markdown.contains("Offer"));
}

#[test]
fn readability_prefers_og_title_and_keeps_title_fallback() {
    let html = page(
        "Pricing — Example",
        Some("Example — the tagline"),
        "<p>x</p>",
    );
    let result = extract(&html, &Config::default());
    assert_eq!(result.page.title, "Example — the tagline");
    assert_eq!(
        result.page.fallback_title.as_deref(),
        Some("Pricing — Example")
    );
}

#[test]
fn title_source_title_forces_document_title() {
    let html = page(
        "Pricing — Example",
        Some("Example — the tagline"),
        "<p>x</p>",
    );
    let cfg = Config {
        title_source: Some(TitleSource::Title),
        ..Default::default()
    };
    let result = extract(&html, &cfg);
    assert_eq!(result.page.title, "Pricing — Example");
    assert!(result.page.markdown.starts_with("# Pricing — Example"));
}

#[test]
fn content_images_not_counted_as_unresolved_icons() {
    let body = format!(
        "<p>{}</p><img src=\"/hero.png\" alt=\"Our team at the summit\"><img src=\"/chart.png\" alt=\"Revenue by quarter\">",
        "Article prose that carries the page. ".repeat(12)
    );
    let html = page("Pricing", None, &body);
    let outcome = extract(&html, &Config::default());
    assert_eq!(outcome.report.lost_icons, 0);
    assert!(outcome.page.markdown.contains("![Our team at the summit]"));
    assert!(outcome.page.markdown.contains("![Revenue by quarter]"));
}

#[test]
fn altless_image_with_no_signal_counted_as_lost() {
    let (_, lost, _) =
        to_markdown(r#"<table><tbody><tr><td>Feature</td><td><img src="/x.png"></td></tr></tbody></table>"#);
    assert_eq!(lost, 1);
}

#[test]
fn image_src_naming_tick_resolves() {
    let (markdown, _, _) = to_markdown(
        r#"<table><tbody><tr><td>Feature</td><td><img src="/icons/check.svg"></td></tr></tbody></table>"#,
    );
    assert!(markdown.contains("| Feature | ✓ |"), "{markdown}");
}

#[test]
fn stripped_content_never_reaches_description() {
    let body = format!(
        "<div class=\"promo\">SECRET PROMO TEXT.</div><p>{}</p>",
        "Genuine article prose continues here. ".repeat(20)
    );
    let html = page("Pricing", None, &body);
    let cfg = Config {
        strip_selectors: Some(vec![".promo".into()]),
        ..Default::default()
    };
    let result = extract(&html, &cfg);
    let description = result.page.description.as_deref().unwrap_or("");
    assert!(!result.page.markdown.contains("SECRET PROMO"));
    assert!(!description.contains("SECRET PROMO"));
    assert!(!description.contains("STM"));
    assert!(!description.contains('\u{2062}'));
    assert!(description.len() > 40);
    assert!(
        description.contains("Choose a plan") || description.contains("Genuine article prose"),
        "{description}"
    );
}

#[test]
fn meta_description_wins_over_derived_excerpt() {
    let body = format!("<p>{}</p>", "Body prose here. ".repeat(20));
    let html = page_full(
        "Pricing",
        None,
        &body,
        r#"<meta name="description" content="The hand-written summary.">"#,
    );
    let result = extract(&html, &Config::default());
    assert_eq!(
        result.page.description.as_deref(),
        Some("The hand-written summary.")
    );
}

#[test]
fn strip_removes_void_elements_such_as_images() {
    let body = format!(
        "<p>{}</p><img class=\"promo\" src=\"/promo.png\" alt=\"BUY NOW BANNER\"><img src=\"/real.png\" alt=\"A real content image\">",
        "Genuine prose that carries the page. ".repeat(20)
    );
    let html = page("Pricing", None, &body);
    let cfg = Config {
        strip_selectors: Some(vec!["img.promo".into()]),
        ..Default::default()
    };
    let outcome = extract(&html, &cfg);
    assert!(!outcome.page.markdown.contains("BUY NOW BANNER"));
    assert!(outcome.page.markdown.contains("A real content image"));
    assert_eq!(outcome.report.lost_icons, 0);
}

#[test]
fn matrix_using_th_as_row_labels_keeps_every_row() {
    let (markdown, _, _) = to_markdown(
        "<table><tbody>\
         <tr><th>Custom domain</th><td>Yes</td></tr>\
         <tr><th>Analytics</th><td>Yes</td></tr>\
         <tr><th>SSO</th><td>No</td></tr>\
         </tbody></table>",
    );
    for row in ["Custom domain | Yes", "Analytics | Yes", "SSO | No"] {
        assert!(markdown.contains(&format!("| {row} |")), "{markdown}");
    }
    let re = Regex::new(r"(?m)^\|\s+\|\s+\|$").unwrap();
    assert!(re.is_match(&markdown), "{markdown:?}");
}

#[test]
fn genuine_all_th_first_row_is_header() {
    let (markdown, _, _) = to_markdown(
        "<table><tbody>\
         <tr><th>Feature</th><th>Free</th></tr>\
         <tr><td>SSO</td><td>No</td></tr>\
         </tbody></table>",
    );
    assert!(markdown.contains("| Feature | Free |"), "{markdown}");
    assert!(markdown.contains("| SSO | No |"), "{markdown}");
}

#[test]
fn table_caption_survives_before_grid() {
    let (markdown, _, _) = to_markdown(
        "<table><caption>Plan comparison, updated January</caption><tbody>\
         <tr><td>SSO</td><td>Yes</td></tr>\
         </tbody></table>",
    );
    assert!(markdown.contains("Plan comparison, updated January"), "{markdown}");
    assert!(markdown.contains("| SSO | Yes |"), "{markdown}");
    assert!(
        markdown.find("Plan comparison").unwrap() < markdown.find("| SSO").unwrap(),
        "{markdown}"
    );
}

#[test]
fn caption_is_not_mistaken_for_table_row() {
    let (markdown, _, _) = to_markdown(
        "<table><caption>Caption text</caption><thead><tr><th>A</th><th>B</th></tr></thead>\
         <tbody><tr><td>1</td><td>2</td></tr></tbody></table>",
    );
    assert!(markdown.contains("| A | B |"), "{markdown}");
    assert!(markdown.contains("| 1 | 2 |"), "{markdown}");
    assert!(!markdown.contains("| Caption text |"), "{markdown}");
}
