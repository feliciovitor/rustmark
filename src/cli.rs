use std::env;
use std::fs;
use std::io::IsTerminal;
use std::path::Path;
use std::time::Instant;

use serde_json::Value;

use crate::diagnostics::{render_report, render_warnings, Diagnostic, DiagnosticLevel, Diagnostics};
use crate::index::resolve_path;
use crate::serve::{start_server, ServeOptions};
use crate::types::{Config, SitemapOrigin, TitleSource};
use crate::agent_ready;

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn use_color() -> bool {
    if let Ok(v) = env::var("FORCE_COLOR") {
        return !(v == "0" || v.eq_ignore_ascii_case("false"));
    }
    if env::var_os("NO_COLOR").is_some() {
        return false;
    }
    std::io::stdout().is_terminal()
}

fn paint(text: &str, code: &str) -> String {
    if use_color() {
        format!("\x1b[{code}m{text}\x1b[0m")
    } else {
        text.to_string()
    }
}

fn bold(text: &str) -> String {
    paint(text, "1")
}

fn gray(text: &str) -> String {
    paint(text, "90")
}

fn green(text: &str) -> String {
    paint(text, "32")
}

fn yellow(text: &str) -> String {
    paint(text, "33")
}

fn red(text: &str) -> String {
    paint(text, "31")
}

fn print_help() {
    println!(
        "
  rustmark v{VERSION}
  Make any website AI-agent-readable.
  Rust port of site-to-md by Dylan Feltus (Stratus Labs).

  Usage:
    rustmark <url>              Crawl a website and generate markdown
    rustmark <directory>        Process local HTML files
    rustmark --help             Show this help

  Options:
    --out <dir>         Output directory (default: ./<hostname>-md)
    --base-url <url>    Origin the output will be served from; makes every
                        emitted URL absolute (default: the crawl origin)
    --title <name>      Site title for llms.txt header
    --desc <text>       Site description for llms.txt
    --include <glob>    Include only matching paths (repeatable)
    --exclude <glob>    Exclude matching paths (repeatable)
    --no-ctx            Skip generating llms-ctx.txt
    --no-sitemap        Don't use sitemap.xml for crawling
    --sitemap-origin <mode>
                        Sitemaps listing another origin: rewrite (default),
                        strict (refuse), follow (pre-0.2 behaviour)
    --max-depth <n>     Max crawl depth (default: 3)
    --concurrency <n>   Parallel requests (default: 5)
    --strip <selector>  CSS selectors to strip from extracted content
                        (repeatable)
    --strip-source      Strip before extraction instead of after; can change
                        which element is treated as the article (pre-0.2)
    --title-source <s>  auto (default), og, or title
    --serve <command>   Start a server, crawl it, then stop it
    --report            Audit what an agent can read; writes nothing
    --strict            Exit non-zero if anything is flagged (for CI)
    --config <path>     Path to config file
    --version           Show version
    --help              Show this help

  Examples:
    rustmark https://docs.mysite.com
    rustmark ./dist --out ./public
    rustmark --serve \"./start-server\" --out ./public
    rustmark https://mysite.com --include \"/docs/**\" --include \"/blog/**\"
    rustmark ./out --base-url https://mysite.com --strict
    rustmark https://mysite.com --report
  "
    );
}

#[derive(Default, Debug)]
struct Flags {
    help: bool,
    version: bool,
    no_ctx: bool,
    no_sitemap: bool,
    strict: bool,
    report: bool,
    strip_source: bool,
    out: Option<String>,
    base_url: Option<String>,
    title: Option<String>,
    desc: Option<String>,
    max_depth: Option<String>,
    concurrency: Option<String>,
    config: Option<String>,
    sitemap_origin: Option<String>,
    title_source: Option<String>,
    serve: Option<String>,
    include: Option<Vec<String>>,
    exclude: Option<Vec<String>>,
    strip: Option<Vec<String>>,
}

fn parse_args(args: &[String]) -> (Option<String>, Flags) {
    let mut flags = Flags::default();
    let mut target: Option<String> = None;
    let mut i = 0;

    while i < args.len() {
        let arg = &args[i];
        let next = args.get(i + 1).cloned();

        match arg.as_str() {
            "--help" | "-h" => flags.help = true,
            "--version" | "-v" => flags.version = true,
            "--no-ctx" => flags.no_ctx = true,
            "--no-sitemap" => flags.no_sitemap = true,
            "--strict" => flags.strict = true,
            "--report" => flags.report = true,
            "--strip-source" => flags.strip_source = true,
            "--out" if next.is_some() => {
                flags.out = next;
                i += 1;
            }
            "--base-url" if next.is_some() => {
                flags.base_url = next;
                i += 1;
            }
            "--title" if next.is_some() => {
                flags.title = next;
                i += 1;
            }
            "--desc" if next.is_some() => {
                flags.desc = next;
                i += 1;
            }
            "--max-depth" if next.is_some() => {
                flags.max_depth = next;
                i += 1;
            }
            "--concurrency" if next.is_some() => {
                flags.concurrency = next;
                i += 1;
            }
            "--config" if next.is_some() => {
                flags.config = next;
                i += 1;
            }
            "--sitemap-origin" if next.is_some() => {
                flags.sitemap_origin = next;
                i += 1;
            }
            "--title-source" if next.is_some() => {
                flags.title_source = next;
                i += 1;
            }
            "--serve" if next.is_some() => {
                flags.serve = next;
                i += 1;
            }
            "--include" if next.is_some() => {
                flags.include.get_or_insert_with(Vec::new).push(next.unwrap());
                i += 1;
            }
            "--exclude" if next.is_some() => {
                flags.exclude.get_or_insert_with(Vec::new).push(next.unwrap());
                i += 1;
            }
            "--strip" if next.is_some() => {
                flags.strip.get_or_insert_with(Vec::new).push(next.unwrap());
                i += 1;
            }
            other => {
                if !other.starts_with('-') && target.is_none() {
                    target = Some(other.to_string());
                }
            }
        }
        i += 1;
    }

    (target, flags)
}

/// Extract the exported config object literal (`export default` or
/// `module.exports =`) so a config file can be read as JSON5.
fn extract_object_literal(source: &str) -> Option<&str> {
    let start_marker = if source.contains("export default") {
        "export default"
    } else if source.contains("module.exports") {
        "module.exports"
    } else {
        return None;
    };
    let after = &source[source.find(start_marker)? + start_marker.len()..];
    let start = after.find('{')?;
    let bytes = after.as_bytes();
    let mut depth = 0usize;
    let mut i = start;
    let mut in_string: Option<u8> = None;
    let mut escaped = false;
    let mut line_comment = false;
    let mut block_comment = false;

    while i < bytes.len() {
        let b = bytes[i];
        if line_comment {
            if b == b'\n' {
                line_comment = false;
            }
            i += 1;
            continue;
        }
        if block_comment {
            if b == b'*' && bytes.get(i + 1) == Some(&b'/') {
                block_comment = false;
                i += 2;
                continue;
            }
            i += 1;
            continue;
        }
        if let Some(quote) = in_string {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == quote {
                in_string = None;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' | b'\'' | b'`' => in_string = Some(b),
            b'/' if bytes.get(i + 1) == Some(&b'/') => line_comment = true,
            b'/' if bytes.get(i + 1) == Some(&b'*') => block_comment = true,
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&after[start..=i]);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn load_exported_config(path: &Path) -> Result<Config, String> {
    let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
    let literal = extract_object_literal(&text)
        .ok_or_else(|| format!("Could not find a default export object in {}", path.display()))?;
    let value: Value = json5::from_str(literal).map_err(|e| e.to_string())?;
    Config::from_json(&value)
}

fn load_config_file(cwd: &Path, config_path: Option<&str>) -> Result<Config, String> {
    let candidates: Vec<String> = match config_path {
        Some(p) => vec![p.to_string()],
        None => vec![
            "rustmark.config.js".to_string(),
            "rustmark.config.mjs".to_string(),
            ".rustmark.json".to_string(),
        ],
    };

    for candidate in candidates {
        let path = resolve_path(cwd, &candidate);
        if !path.exists() {
            continue;
        }
        if path.extension().and_then(|e| e.to_str()) == Some("json") {
            let text = fs::read_to_string(&path).map_err(|e| e.to_string())?;
            let value: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
            return Config::from_json(&value);
        }
        return load_exported_config(&path);
    }

    Ok(Config::default())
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

struct Spinner {
    active: bool,
}

impl Spinner {
    fn start() -> Self {
        Self { active: true }
    }

    fn stop(&mut self) {
        self.active = false;
    }

    fn succeed(&mut self, text: &str) {
        if self.active {
            eprintln!("  {} {}", green("✔"), text);
        }
        self.active = false;
    }

    fn fail(&mut self, text: &str) {
        if self.active {
            eprintln!("  {} {}", red("✖"), text);
        }
        self.active = false;
    }
}

fn plural(n: usize) -> &'static str {
    if n != 1 {
        "s"
    } else {
        ""
    }
}

pub fn main() -> i32 {
    let args: Vec<String> = env::args().skip(1).collect();
    let (target, flags) = parse_args(&args);

    if flags.version {
        println!("{VERSION}");
        return 0;
    }

    // --help must work even when a config file is broken, so it is handled
    // before the config is loaded.
    if flags.help {
        print_help();
        return 0;
    }

    let cwd = match env::current_dir() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };

    let mut config = match load_config_file(&cwd, flags.config.as_deref()) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };

    // A serve command may come from either place; --serve wins.
    let serve_command = match &flags.serve {
        Some(s) => Some(s.clone()),
        None => config.serve.clone(),
    };

    // --serve supplies the target itself.
    if target.is_none() && serve_command.is_none() {
        print_help();
        return 1;
    }

    let mut server = None;
    let mut effective_target = target;

    println!();
    println!("{}", bold("  🤖 rustmark"));

    if let Some(command) = serve_command.as_deref().filter(|c| !c.is_empty()) {
        let mut boot_spinner = Spinner::start();
        match start_server(command, ServeOptions::default()) {
            Ok(handle) => {
                effective_target = Some(handle.url.clone());
                boot_spinner.succeed(&green(&format!("Server ready on {}", handle.url)));
                server = Some(handle);
            }
            Err(message) => {
                boot_spinner.fail(&red("Server failed to start"));
                eprintln!("{}", red(&format!("\n  {message}\n")));
                return 1;
            }
        }
    }

    let Some(effective_target) = effective_target else {
        print_help();
        return 1;
    };

    let is_url =
        effective_target.starts_with("http://") || effective_target.starts_with("https://");
    let target_path = resolve_path(&cwd, &effective_target);
    let is_dir = !is_url && Path::new(&effective_target).exists();

    if !is_url && !is_dir {
        eprintln!(
            "Error: \"{effective_target}\" is not a valid URL or directory."
        );
        if let Some(handle) = &server {
            handle.stop();
        }
        return 1;
    }

    // Merge config: file < target < CLI flags
    if is_url {
        config.url = Some(effective_target.clone());
    } else {
        config.dir = Some(target_path.to_string_lossy().into_owned());
    }
    if let Some(v) = flags.out.as_deref().filter(|v| !v.is_empty()) {
        config.out_dir = Some(v.to_string());
    }
    if let Some(v) = flags.base_url.as_deref().filter(|v| !v.is_empty()) {
        config.base_url = Some(v.to_string());
    }
    if let Some(v) = flags.title.as_deref().filter(|v| !v.is_empty()) {
        config.title = Some(v.to_string());
    }
    if let Some(v) = flags.desc.as_deref().filter(|v| !v.is_empty()) {
        config.description = Some(v.to_string());
    }
    if flags.no_ctx {
        config.llms_ctx = Some(false);
    }
    if flags.no_sitemap {
        config.sitemap = Some(false);
    }
    if let Some(v) = flags
        .sitemap_origin
        .as_deref()
        .filter(|v| !v.is_empty())
    {
        config.sitemap_origin = Some(SitemapOrigin::parse(v));
    }
    if let Some(v) = flags.title_source.as_deref().filter(|v| !v.is_empty()) {
        config.title_source = Some(TitleSource::parse(v));
    }
    if let Some(v) = flags.max_depth.as_deref().filter(|v| !v.is_empty()) {
        let n = parse_int(v).unwrap_or(0);
        config.max_depth = Some(n.max(0) as usize);
    }
    if let Some(v) = flags.concurrency.as_deref().filter(|v| !v.is_empty()) {
        let n = parse_int(v).unwrap_or(1);
        config.concurrency = Some(n.max(1) as usize);
    }
    if let Some(v) = &flags.include {
        config.include = Some(v.clone());
    }
    if let Some(v) = &flags.exclude {
        config.exclude = Some(v.clone());
    }
    if let Some(v) = &flags.strip {
        config.strip_selectors = Some(v.clone());
    }
    if flags.strip_source {
        config.strip_source = Some(true);
    }
    if flags.strict {
        config.strict = Some(true);
    }
    if flags.report {
        config.report = Some(true);
    }

    let label = if is_url {
        effective_target.clone()
    } else {
        target_path.to_string_lossy().into_owned()
    };
    let is_report = config.report == Some(true);

    println!(
        "{}",
        gray(&format!(
            "  {} {}{}...\n",
            if is_report { "Auditing" } else { "Making" },
            label,
            if is_report { "" } else { " agent-readable" }
        ))
    );

    let mut spinner = Spinner::start();
    let start_time = Instant::now();

    let outcome = agent_ready(&config);
    let elapsed = start_time.elapsed().as_secs_f64();

    match outcome {
        Ok(result) => {
            let mut diagnostics = Diagnostics::new();
            for d in &result.diagnostics {
                diagnostics.add(d.clone());
            }
            let problems = diagnostics.problems().len();

            if is_report {
                spinner.stop();
                let n = result.pages.len();
                diagnostics.add(Diagnostic::new(
                    DiagnosticLevel::Ok,
                    "extracted",
                    format!("{n} page{} extracted cleanly", plural(n)),
                ));
                println!("{}", render_report(&label, &diagnostics));
            } else {
                spinner.succeed(&green(&format!("Done in {elapsed:.1}s")));
                println!();
                println!("{}", bold("  Output:"));
                println!("{}", gray(&format!("  📂 {}", result.output_dir)));
                println!("{}", gray("  📄 llms.txt"));
                if result.llms_ctx.is_some() {
                    println!("{}", gray("  📄 llms-ctx.txt"));
                }
                let n = result.pages.len();
                println!(
                    "{}",
                    gray(&format!("  📝 {n} page{} converted to markdown", plural(n)))
                );
                println!();

                for page in result.pages.iter().take(5) {
                    let md_path = if page.path == "/" || page.path == "/index" {
                        "index.html.md".to_string()
                    } else {
                        format!(
                            "{}.html.md",
                            page.path.strip_prefix('/').unwrap_or(&page.path)
                        )
                    };
                    println!("{}", gray(&format!("     {md_path}")));
                }
                if n > 5 {
                    println!("{}", gray(&format!("     ... and {} more", n - 5)));
                }
                println!();

                if problems > 0 {
                    for line in render_warnings(&diagnostics) {
                        eprintln!("{}", yellow(&format!("  {line}")));
                    }
                    eprintln!();
                }
            }

            if let Some(handle) = &server {
                handle.stop();
            }

            if config.strict == Some(true) && problems > 0 {
                eprintln!(
                    "{}",
                    red(&format!(
                        "  --strict: {problems} finding{}, failing.\n",
                        plural(problems)
                    ))
                );
                return 1;
            }
            0
        }
        Err(err) => {
            spinner.fail(&red("Failed"));
            eprintln!("{}", red(&format!("\n  {err}\n")));
            if let Some(handle) = &server {
                handle.stop();
            }
            1
        }
    }
}
