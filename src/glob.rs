use regex::Regex;

/// Convert a path glob to an anchored RegExp.
///
/// Everything is escaped first, so a literal `.` in `/docs/v1.0/**` cannot act
/// as "any character". Only wildcards are restored: `**` spans separators, `*`
/// does not.
pub fn glob_to_regexp(pattern: &str) -> Result<Regex, regex::Error> {
    let mut escaped = String::with_capacity(pattern.len() * 2);
    for c in pattern.chars() {
        if matches!(
            c,
            '.' | '*' | '+' | '?' | '^' | '$' | '{' | '}' | '(' | ')' | '|' | '[' | ']' | '\\'
        ) {
            escaped.push('\\');
        }
        escaped.push(c);
    }

    // NUL is a placeholder so `**` is not consumed by the single-`*` pass.
    const DOUBLE: &str = "\0";
    let source = escaped
        .replace("\\*\\*", DOUBLE)
        .replace("\\*", "[^/]*")
        .replace(DOUBLE, ".*");

    Regex::new(&format!("^{source}$"))
}

/// True when a path matches any of the given globs.
pub fn matches_any_glob(path: &str, patterns: &[String]) -> bool {
    patterns.iter().any(|pattern| {
        glob_to_regexp(pattern)
            .map(|re| re.is_match(path))
            .unwrap_or(false)
    })
}
