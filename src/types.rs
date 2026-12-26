use serde_json::Value;

use crate::diagnostics::Diagnostic;

/// A link in llms.txt that is not a crawled page — a spec, an SDK, a repo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternalEntry {
    pub title: String,
    pub url: String,
    pub description: Option<String>,
}

/// A section is either path globs matching crawled pages, or literal entries
/// pointing anywhere.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SectionSpec {
    Globs(Vec<String>),
    External(Vec<ExternalEntry>),
}

/// How to pick each page's title.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TitleSource {
    Auto,
    Og,
    Title,
}

impl TitleSource {
    pub fn parse(s: &str) -> Self {
        match s {
            "og" => Self::Og,
            "title" => Self::Title,
            _ => Self::Auto,
        }
    }
}

/// What to do when a sitemap lists URLs on another origin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SitemapOrigin {
    Rewrite,
    Strict,
    Follow,
}

impl SitemapOrigin {
    pub fn parse(s: &str) -> Self {
        match s {
            "strict" => Self::Strict,
            "follow" => Self::Follow,
            _ => Self::Rewrite,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Config {
    // Input
    pub url: Option<String>,
    pub dir: Option<String>,
    pub sitemap: Option<bool>,
    pub sitemap_origin: Option<SitemapOrigin>,

    // Filtering
    pub include: Option<Vec<String>>,
    pub exclude: Option<Vec<String>>,

    // Output
    pub out_dir: Option<String>,
    pub llms_txt: Option<bool>,
    pub llms_ctx: Option<bool>,
    pub base_url: Option<String>,

    // Customization
    pub title: Option<String>,
    pub description: Option<String>,
    pub sections: Option<Vec<(String, SectionSpec)>>,
    pub notes: Option<Vec<String>>,
    pub title_source: Option<TitleSource>,

    // Crawl settings
    pub max_depth: Option<usize>,
    pub concurrency: Option<usize>,
    pub strip_selectors: Option<Vec<String>>,
    pub strip_source: Option<bool>,

    // Diagnostics
    pub strict: Option<bool>,
    pub report: Option<bool>,
    pub serve: Option<String>,
}

impl Config {
    /// Parse a config object loaded from a config file.
    pub fn from_json(v: &Value) -> Result<Config, String> {
        let obj = v.as_object().ok_or("Config file must export an object")?;
        let mut cfg = Config::default();

        let s = |key: &str| obj.get(key).and_then(Value::as_str).map(str::to_string);
        let b = |key: &str| obj.get(key).and_then(Value::as_bool);
        let strings = |key: &str| {
            obj.get(key).and_then(Value::as_array).map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect::<Vec<_>>()
            })
        };

        cfg.url = s("url");
        cfg.dir = s("dir");
        cfg.sitemap = b("sitemap");
        cfg.sitemap_origin = s("sitemapOrigin").map(|v| SitemapOrigin::parse(&v));
        cfg.include = strings("include");
        cfg.exclude = strings("exclude");
        cfg.out_dir = s("outDir");
        cfg.llms_txt = b("llmsTxt");
        cfg.llms_ctx = b("llmsCtx");
        cfg.base_url = s("baseUrl");
        cfg.title = s("title");
        cfg.description = s("description");
        cfg.notes = strings("notes");
        cfg.title_source = s("titleSource").map(|v| TitleSource::parse(&v));
        cfg.max_depth = obj
            .get("maxDepth")
            .and_then(Value::as_f64)
            .filter(|n| n.is_finite() && *n >= 0.0)
            .map(|n| n as usize);
        cfg.concurrency = obj
            .get("concurrency")
            .and_then(Value::as_f64)
            .filter(|n| n.is_finite() && *n >= 0.0)
            .map(|n| n as usize);
        cfg.strip_selectors = strings("stripSelectors");
        cfg.strip_source = b("stripSource");
        cfg.strict = b("strict");
        cfg.report = b("report");
        cfg.serve = s("serve");

        if let Some(Value::Object(map)) = obj.get("sections") {
            let mut sections = Vec::new();
            for (name, raw) in map {
                sections.push((name.clone(), parse_section_spec(raw)));
            }
            cfg.sections = Some(sections);
        }

        Ok(cfg)
    }
}

fn parse_section_spec(raw: &Value) -> SectionSpec {
    // Mirrors `Array.isArray(spec) && typeof spec[0] === "object"`.
    if let Value::Array(items) = raw {
        if matches!(items.first(), Some(Value::Object(_))) {
            let entries = items
                .iter()
                .filter_map(|item| {
                    let o = item.as_object()?;
                    Some(ExternalEntry {
                        title: o
                            .get("title")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_string(),
                        url: o
                            .get("url")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_string(),
                        description: o
                            .get("description")
                            .and_then(Value::as_str)
                            .map(str::to_string),
                    })
                })
                .collect();
            return SectionSpec::External(entries);
        }
        return SectionSpec::Globs(
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect(),
        );
    }
    match raw {
        Value::String(s) => SectionSpec::Globs(vec![s.clone()]),
        _ => SectionSpec::Globs(Vec::new()),
    }
}

/// Compatibility alias for the config type.
pub type AgentReadyConfig = Config;

#[derive(Debug, Clone, PartialEq)]
pub struct PageResult {
    pub url: String,
    pub path: String,
    pub title: String,
    pub markdown: String,
    pub description: Option<String>,
    pub section: Option<String>,
    /// The page's own <title>, kept to offer when og:title is duplicated.
    pub fallback_title: Option<String>,
}

#[derive(Debug, Clone)]
pub struct GenerateResult {
    pub pages: Vec<PageResult>,
    pub llms_txt: String,
    pub llms_ctx: Option<String>,
    pub output_dir: String,
    /// Findings from the content-loss guard and the cross-page checks.
    pub diagnostics: Vec<Diagnostic>,
}
