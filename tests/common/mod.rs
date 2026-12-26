#![allow(dead_code)]

use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use dom_smoothie::dom_query::Document;
use rustmark::markdown::{create_turndown, resolve_icons};

/// Enough prose that Readability treats the page as an article.
pub fn filler() -> String {
    "Choose a plan that fits the way your team actually works. ".repeat(8)
}

pub const FEATURES: [&str; 8] = [
    "Custom domain",
    "Analytics",
    "Priority support",
    "Remove \"powered by\" badge",
    "API access",
    "SSO",
    "Audit log",
    "White-label",
];

/// [name, included flags] for three plans across the eight features above.
pub const PLANS: [(&str, [u8; 8]); 3] = [
    ("Free", [1, 1, 0, 0, 0, 0, 0, 0]),
    ("Pro", [1, 1, 1, 1, 1, 0, 0, 0]),
    (
        "Enterprise",
        [1, 1, 1, 1, 1, 1, 1, 1],
    ),
];

fn icon(on: bool) -> String {
    format!(
        "<svg aria-label=\"{}\" class=\"icon\"></svg>",
        if on { "included" } else { "not included" }
    )
}

/// Three plan cards, each listing all eight features with a tick or cross.
pub fn pricing_cards() -> String {
    let cards: String = PLANS
        .iter()
        .map(|(name, flags)| {
            let items: String = FEATURES
                .iter()
                .enumerate()
                .map(|(i, f)| format!("<li>{}<span>{f}</span></li>", icon(flags[i] != 0)))
                .collect();
            format!("<div class=\"plan\"><h3>{name}</h3><ul>{items}</ul></div>")
        })
        .collect();
    format!("<div class=\"grid\">{cards}</div>")
}

/// The same data as a real comparison table.
pub fn pricing_table() -> String {
    let mut html = String::from("<table><thead><tr><th>Feature</th>");
    for (name, _) in PLANS {
        html.push_str(&format!("<th>{name}</th>"));
    }
    html.push_str("</tr></thead><tbody>");
    for (i, feature) in FEATURES.iter().enumerate() {
        html.push_str(&format!("<tr><td>{feature}</td>"));
        for (_, flags) in PLANS {
            html.push_str(&format!("<td>{}</td>", icon(flags[i] != 0)));
        }
        html.push_str("</tr>");
    }
    html.push_str("</tbody></table>");
    html
}

pub fn page_full(title: &str, og: Option<&str>, body: &str, head: &str) -> String {
    let og_tag = match og {
        Some(og) => format!("<meta property=\"og:title\" content=\"{og}\">"),
        None => String::new(),
    };
    format!(
        "<!doctype html><html><head><title>{title}</title>{og_tag}{head}</head><body><main><h1>{title}</h1><p>{}</p>{body}</main></body></html>",
        filler()
    )
}

pub fn page(title: &str, og: Option<&str>, body: &str) -> String {
    page_full(title, og, body, "")
}

/// A sitemap listing absolute production URLs, as SSGs emit by default.
pub fn production_sitemap(paths: &[&str], origin: &str) -> String {
    let entries: String = paths
        .iter()
        .map(|p| format!("  <url><loc>{origin}{p}</loc></url>"))
        .collect::<Vec<_>>()
        .join("\n");
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n{entries}\n</urlset>"
    )
}

/// A sitemap *index* pointing at child sitemaps on the production origin.
pub fn production_sitemap_index(children: &[&str], origin: &str) -> String {
    let entries: String = children
        .iter()
        .map(|p| format!("  <sitemap><loc>{origin}{p}</loc></sitemap>"))
        .collect::<Vec<_>>()
        .join("\n");
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<sitemapindex xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n{entries}\n</sitemapindex>"
    )
}

/// Convert a fragment straight to markdown, skipping Readability.
pub fn to_markdown(html: &str) -> (String, usize, usize) {
    let doc = Document::from(format!("<body>{html}</body>"));
    let body = doc.body().expect("body");
    let lost_icons = resolve_icons(&body);
    let (service, loss) = create_turndown();
    let markdown = service
        .convert(body.inner_html().to_string())
        .expect("convert")
        .trim()
        .to_string();
    let loss = loss.snapshot();
    (
        markdown,
        lost_icons + loss.lost_icons,
        loss.degraded_tables,
    )
}

pub struct FixtureSite {
    pub origin: String,
    port: u16,
    stop: Arc<AtomicBool>,
    join: Option<thread::JoinHandle<()>>,
}

impl Drop for FixtureSite {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect(("127.0.0.1", self.port));
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

/// Serve a fixed route table on an ephemeral port.
pub fn serve_fixtures(routes: Vec<(&str, &str, &str)>) -> FixtureSite {
    let mut table: HashMap<String, (String, String)> = HashMap::new();
    for (path, content_type, body) in routes {
        table.insert(
            path.to_string(),
            (content_type.to_string(), body.to_string()),
        );
    }
    let table = Arc::new(table);
    let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind fixture server");
    let port = listener.local_addr().unwrap().port();
    listener.set_nonblocking(true).unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let stop_clone = Arc::clone(&stop);

    let join = thread::spawn(move || {
        while !stop_clone.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((stream, _)) => {
                    handle_connection(stream, &table);
                }
                Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(2));
                }
                Err(_) => break,
            }
        }
    });

    FixtureSite {
        origin: format!("http://127.0.0.1:{port}"),
        port,
        stop,
        join: Some(join),
    }
}

fn handle_connection(mut stream: TcpStream, table: &HashMap<String, (String, String)>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
    let mut buf = Vec::new();
    let mut chunk = [0u8; 1024];
    while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
            Err(_) => return,
        }
        if buf.len() > 64 * 1024 {
            break;
        }
    }
    let text = String::from_utf8_lossy(&buf);
    let first = text.lines().next().unwrap_or("");
    let raw_target = first.split_whitespace().nth(1).unwrap_or("/");
    let path = raw_target.split(['?', '#']).next().unwrap_or("/");

    let (status, content_type, body) = match table.get(path) {
        Some((ct, body)) => ("200 OK", ct.as_str(), body.as_str()),
        None => (
            "404 Not Found",
            "text/html",
            "<html><body>not found</body></html>",
        ),
    };
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.flush();
}

static COUNTER: AtomicUsize = AtomicUsize::new(0);

/// A unique scratch directory for a test.
pub fn temp_dir(prefix: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("{prefix}-{}-{nanos}-{n}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// Resolve an executable in `rust/target/<profile>` from an integration test.
pub fn binary_path(name: &str) -> PathBuf {
    let exe = std::env::current_exe().unwrap();
    let debug_dir = exe.parent().unwrap();
    let profile_dir = if debug_dir.ends_with("deps") {
        debug_dir.parent().unwrap()
    } else {
        debug_dir
    };
    profile_dir.join(name)
}

/// Build (once per test binary) the Rust fixture server used by serve/cli tests.
pub fn fixture_server() -> &'static PathBuf {
    static BIN: OnceLock<PathBuf> = OnceLock::new();
    BIN.get_or_init(|| {
        let dir = temp_dir("rustmark-fixture");
        let bin = dir.join("serve-fixture");
        let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/servers/fixture.rs");
        let output = Command::new("rustc")
            .args(["--edition", "2021", "-o"])
            .arg(&bin)
            .arg(&src)
            .output()
            .expect("run rustc to build the fixture server");
        assert!(
            output.status.success(),
            "failed to build the fixture server:\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
        bin
    })
}

/// Shell command that runs the Rust fixture server in the given mode.
pub fn fixture_command(mode: &str) -> String {
    format!("'{}' {mode}", fixture_server().display())
}
