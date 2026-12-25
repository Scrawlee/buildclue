//! Keys and passwords. Only forms that cannot be anything else, and that are
//! never meant for a browser: a Firebase key or a Stripe `pk_` one is fine.

use crate::path::name;

pub struct Secret {
    pub what: &'static str,
    pub at: usize,
    pub length: usize,
    /// The start of it, enough to find which one it is.
    pub shown: String,
}

/// What it is, how it starts, and how many letters or digits come next.
const KEYS: &[(&str, &str, usize)] = &[
    ("An AWS access key", "AKIA", 16),
    ("An AWS access key", "ASIA", 16),
    ("A Stripe secret key", "sk_live_", 20),
    ("A Stripe restricted key", "rk_live_", 20),
    ("A Stripe webhook secret", "whsec_", 32),
    ("A GitHub token", "ghp_", 36),
    ("A GitHub token", "gho_", 36),
    ("A GitHub token", "ghu_", 36),
    ("A GitHub token", "ghs_", 36),
    ("A GitHub token", "ghr_", 36),
    ("A GitHub token", "github_pat_", 60),
    ("A GitLab token", "glpat-", 20),
    ("An npm token", "npm_", 36),
    ("A Slack token", "xoxb-", 24),
    ("A Slack token", "xoxp-", 24),
    ("A Slack token", "xapp-", 24),
    ("A Slack webhook", "https://hooks.slack.com/services/T", 30),
    ("A Discord webhook", "https://discord.com/api/webhooks/", 70),
    ("A SendGrid key", "SG.", 60),
    ("A Google client secret", "GOCSPX-", 24),
    ("A Supabase secret key", "sb_secret_", 20),
    ("A DigitalOcean token", "dop_v1_", 60),
    ("A Shopify token", "shpat_", 32),
    ("A Shopify token", "shpss_", 32),
    ("A Hugging Face token", "hf_", 34),
    ("A Linear key", "lin_api_", 40),
    ("A secret API key", "sk-", 40),
];

/// `postgres://user:password@host`
const DATABASES: &[&str] = &[
    "postgres://",
    "postgresql://",
    "mysql://",
    "mongodb://",
    "mongodb+srv://",
    "redis://",
    "rediss://",
    "amqp://",
    "amqps://",
];

pub fn find(text: &str) -> Vec<Secret> {
    let mut out = Vec::new();
    for (what, prefix, length) in KEYS {
        for (at, _) in text.match_indices(prefix) {
            // In the middle of a word: something else.
            if text[..at].ends_with(|c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
                continue;
            }
            let rest = &text[at + prefix.len()..];
            let allowed = |c: char| {
                c.is_ascii_alphanumeric()
                    || matches!(c, '_' | '-')
                    || c == '.' && *prefix == "SG."
                    || c == '/' && prefix.starts_with("https")
            };
            let key = &rest[..rest.find(|c| !allowed(c)).unwrap_or(rest.len())];
            let exact = !prefix.ends_with("IA") || key.len() == *length;
            if key.len() >= *length && exact && is_random(key, prefix) {
                out.push(Secret {
                    what,
                    at,
                    length: prefix.len() + key.len(),
                    shown: format!("{prefix}{}...", &key[..2]),
                });
            }
        }
    }
    private_keys(text, &mut out);
    tokens(text, &mut out);
    passwords(text, &mut out);
    out
}

/// Not `sk_live_xxxxxxxx` nor `AKIAIOSFODNN7EXAMPLE`, as documentation writes.
fn is_random(key: &str, prefix: &str) -> bool {
    let has = |f: fn(&char) -> bool| key.chars().any(|c| f(&c));
    let distinct: std::collections::BTreeSet<char> = key.chars().collect();
    let lower = key.to_ascii_lowercase();
    let sample = ["example", "xxxx", "1234567890", "abcdef", "your", "0000"];
    distinct.len() >= 8
        && has(char::is_ascii_digit)
        && !sample.iter().any(|s| lower.contains(s))
        // `sk-` alone starts many names of classes.
        && (prefix != "sk-" || has(char::is_ascii_uppercase) && has(char::is_ascii_lowercase))
}

/// The key itself, not only its first line, which libraries have.
fn private_keys(text: &str, out: &mut Vec<Secret>) {
    for (at, _) in text.match_indices("-----BEGIN ") {
        let Some((title, rest)) = text[at + 11..].split_once("-----") else {
            continue;
        };
        let title_ok = title.len() < 30 && title.ends_with("PRIVATE KEY");
        // Line ends may be written `\n`.
        let body = rest.replace("\\n", "\n");
        let body = body.trim_start().lines().next().unwrap_or("");
        let long = body
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '='))
            .count();
        if title_ok && long >= 40 {
            out.push(Secret {
                what: "A private key",
                at,
                // Up to its end line, or the end of the text.
                length: text[at + 11..]
                    .find("-----END")
                    .map_or(text.len() - at, |i| i + 11),
                shown: format!("-----BEGIN {title}-----"),
            });
        }
    }
}

/// The Supabase key that skips every rule, a token whose role is written in it.
fn tokens(text: &str, out: &mut Vec<Secret>) {
    for (at, _) in text.match_indices("eyJ") {
        let rest = &text[at..];
        let part = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.');
        let token = &rest[..rest.find(|c| !part(c)).unwrap_or(rest.len())];
        let payload = token.split('.').nth(1).map(decode).unwrap_or_default();
        if payload.contains("\"service_role\"") {
            out.push(Secret {
                what: "A Supabase service key, which skips every access rule,",
                at,
                length: token.len(),
                shown: format!("{}...", &token[..12.min(token.len())]),
            });
        }
    }
}

/// Base64, as text.
fn decode(text: &str) -> String {
    let mut out = Vec::new();
    let (mut bits, mut count) = (0u32, 0);
    for c in text.bytes() {
        let value = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'-' => 62,
            b'_' => 63,
            _ => break,
        };
        bits = bits << 6 | u32::from(value);
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push((bits >> count) as u8);
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn passwords(text: &str, out: &mut Vec<Secret>) {
    for scheme in DATABASES {
        for (at, _) in text.match_indices(scheme) {
            let rest = &text[at + scheme.len()..];
            let end = rest
                .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '`' | '<' | '/'))
                .unwrap_or(rest.len());
            let Some((who, host)) = rest[..end].rsplit_once('@') else {
                continue;
            };
            let Some((_, password)) = who.split_once(':') else {
                continue;
            };
            let host = host.split(':').next().unwrap_or("");
            let lower = password.to_ascii_lowercase();
            // An example, or a value filled in later.
            let sample = password.len() < 6
                || lower.contains("pass")
                || lower.contains("secret")
                || password.contains(['$', '{', '*', '[', '%'])
                || !host.contains('.')
                || host.contains("example")
                || host.starts_with("127.");
            if !sample {
                out.push(Secret {
                    what: "The password of a database",
                    at,
                    length: scheme.len() + end,
                    shown: format!("{scheme}...@{host}"),
                });
            }
        }
    }
}

/// Files whose name says they are private.
pub fn is_private(path: &str) -> bool {
    let file = name(path);
    let example = [".example", ".sample", ".template", ".dist"];
    let settings = file == ".env" || file.starts_with(".env.");
    settings && !example.iter().any(|e| file.ends_with(e))
        || matches!(
            file,
            "id_rsa" | "id_ecdsa" | "id_ed25519" | ".npmrc" | ".htpasswd" | ".netrc" | ".pgpass"
        )
        || [".pem", ".key", ".p12", ".pfx"]
            .iter()
            .any(|e| file.ends_with(e))
}

/// Why this file should not be there.
pub fn private(path: &str, text: Option<&str>) -> Option<String> {
    if path == ".git/HEAD" || path.ends_with("/.git/HEAD") {
        return Some("The .git folder holds the whole history of the project.".into());
    }
    // A certificate is public, and Keynote files end with `.key` too.
    let named = [".pem", ".key"].iter().any(|e| path.ends_with(e));
    if !is_private(path) || named && text.is_some_and(|t| !t.contains("PRIVATE KEY")) {
        return None;
    }
    Some(format!("{} should never be published.", name(path)))
}
