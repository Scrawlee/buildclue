//! The addresses written in pages, styles and scripts.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// `<a href>`
    Page,
    /// What a page is made of: scripts, styles, images...
    File,
    /// Read in a script, which may never use it.
    Code,
}

#[derive(Debug)]
pub struct Link<'a> {
    pub from: &'a str,
    /// Position in the file.
    pub at: usize,
    pub url: String,
    pub kind: Kind,
    /// `<base href>` of the page.
    pub base: Option<String>,
}

pub fn html<'a>(from: &'a str, text: &'a str, out: &mut Vec<Link<'a>>) {
    let first = out.len();
    let mut base = None;
    let mut at = 0;
    while let Some(open) = text[at..].find('<').map(|i| at + i) {
        let rest = &text[open..];
        if rest.starts_with("<!--") {
            at = rest.find("-->").map_or(text.len(), |i| open + i + 3);
            continue;
        }
        let name: String = rest[1..]
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .collect::<String>()
            .to_ascii_lowercase();
        if name.is_empty() {
            at = open + 1;
            continue;
        }
        let (attributes, end) = attributes(text, open + 1 + name.len());
        at = end;
        let get = |wanted: &str| {
            let found = attributes.iter().find(|(_, n, _)| n == wanted);
            found.map(|(at, _, value)| (*at, value.as_str()))
        };
        let mut add = |found: Option<(usize, &str)>, kind| {
            if let Some((at, url)) = found.filter(|(_, u)| is_address(u)) {
                out.push(Link {
                    from,
                    at,
                    url: url.trim().into(),
                    kind,
                    base: None,
                });
            }
        };
        match name.as_str() {
            "base" => base = get("href").map(|(_, v)| v.to_string()),
            "a" | "area" if get("download").is_none() => add(get("href"), Kind::Page),
            "a" | "area" => add(get("href"), Kind::File),
            "link" => {
                let rel = get("rel").map_or("", |(_, v)| v).to_ascii_lowercase();
                let used = ["stylesheet", "icon", "preload", "modulepreload", "manifest"];
                if rel
                    .split_whitespace()
                    .any(|r| used.contains(&r) || r == "apple-touch-icon")
                {
                    add(get("href"), Kind::File);
                }
            }
            "script" | "img" | "source" | "video" | "audio" | "track" | "embed" | "input" => {
                // Loaded later by a script, which has the real address.
                add(get("src"), Kind::File);
                add(get("poster"), Kind::File);
            }
            "iframe" => add(get("src"), Kind::Page),
            "object" => add(get("data"), Kind::File),
            "image" | "use" => {
                add(get("href").or_else(|| get("xlink:href")), Kind::File);
            }
            _ => {}
        }
        if matches!(name.as_str(), "img" | "source")
            && let Some((at, set)) = get("srcset")
        {
            for url in candidates(set) {
                add(Some((at, url)), Kind::File);
            }
        }
        if let Some((at, style)) = get("style") {
            for (_, url) in css_urls(style) {
                add(Some((at, &url)), Kind::File);
            }
        }
        // Their contents are not tags.
        if matches!(name.as_str(), "script" | "style" | "textarea" | "title") {
            let close = format!("</{name}");
            let length = find_ignoring_case(&text[at..], &close).unwrap_or(text.len() - at);
            if name == "style" {
                css(from, &text[at..at + length], at, out);
            }
            at += length;
        }
    }
    for link in &mut out[first..] {
        link.base.clone_from(&base);
    }
}

fn find_ignoring_case(text: &str, wanted: &str) -> Option<usize> {
    let wanted = wanted.as_bytes();
    text.as_bytes()
        .windows(wanted.len())
        .position(|w| w.eq_ignore_ascii_case(wanted))
}

/// The attributes of a tag and the end of it: position, name, value.
fn attributes(text: &str, mut at: usize) -> (Vec<(usize, String, String)>, usize) {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let is_space = |b: u8| b.is_ascii_whitespace() || b == b'/';
    loop {
        while at < bytes.len() && is_space(bytes[at]) {
            at += 1;
        }
        if at >= bytes.len() || bytes[at] == b'>' {
            return (out, (at + 1).min(text.len()));
        }
        let start = at;
        // The first character counts, even `=`, so that this ends.
        at += 1;
        while at < bytes.len() && !is_space(bytes[at]) && !matches!(bytes[at], b'=' | b'>') {
            at += 1;
        }
        let name = String::from_utf8_lossy(&bytes[start..at]).to_ascii_lowercase();
        let mut next = at;
        while next < bytes.len() && bytes[next].is_ascii_whitespace() {
            next += 1;
        }
        if bytes.get(next) != Some(&b'=') {
            out.push((start, name, String::new()));
            continue;
        }
        at = next + 1;
        while at < bytes.len() && bytes[at].is_ascii_whitespace() {
            at += 1;
        }
        let value = match bytes.get(at) {
            Some(&quote @ (b'"' | b'\'')) => {
                let from = at + 1;
                let end = bytes[from..].iter().position(|b| *b == quote);
                let end = end.map_or(bytes.len(), |i| from + i);
                at = (end + 1).min(bytes.len());
                &bytes[from..end]
            }
            _ => {
                let from = at;
                while at < bytes.len() && !bytes[at].is_ascii_whitespace() && bytes[at] != b'>' {
                    at += 1;
                }
                &bytes[from..at]
            }
        };
        out.push((start, name, entities(&String::from_utf8_lossy(value))));
    }
}

/// `&amp;` and the few others that addresses have.
fn entities(text: &str) -> String {
    if !text.contains('&') {
        return text.into();
    }
    let known = [
        ("&quot;", "\""),
        ("&#34;", "\""),
        ("&#39;", "'"),
        ("&#x27;", "'"),
        ("&#47;", "/"),
        ("&#x2F;", "/"),
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&#38;", "&"),
        ("&#x26;", "&"),
        ("&amp;", "&"),
    ];
    known
        .iter()
        .fold(text.to_string(), |t, (from, to)| t.replace(from, to))
}

/// `a.png 1x, b.png 2x`
fn candidates(set: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = set.trim();
    while !rest.is_empty() {
        // An address may hold commas, not end with one.
        let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        let url = rest[..end].trim_end_matches(',');
        out.push(url);
        rest = if url.len() < end {
            &rest[end..]
        } else {
            rest[end..].split_once(',').map_or("", |(_, r)| r)
        }
        .trim_start_matches([' ', ',', '\n', '\t', '\r']);
    }
    out
}

pub fn css<'a>(from: &'a str, text: &str, start: usize, out: &mut Vec<Link<'a>>) {
    for (at, url) in css_urls(text) {
        if is_address(&url) {
            out.push(Link {
                from,
                at: start + at,
                url,
                kind: Kind::File,
                base: None,
            });
        }
    }
}

/// `url(x)` and `@import "x"`, outside comments.
fn css_urls(text: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(i) = text[at..].find(['/', 'u', '@']) {
        at += i;
        let rest = &text[at..];
        if rest.starts_with("/*") {
            at += rest.find("*/").map_or(rest.len(), |i| i + 2);
            continue;
        }
        let after = rest.strip_prefix("url(").or_else(|| {
            let after = rest.strip_prefix("@import")?.trim_start();
            after.starts_with(['"', '\'']).then_some(after)
        });
        let Some(after) = after else {
            at += 1;
            continue;
        };
        let after = after.trim_start();
        let (url, left) = match after.chars().next().filter(|c| matches!(c, '"' | '\'')) {
            Some(quote) => after[1..].split_once(quote).unwrap_or(("", "")),
            None => after.split_once(')').unwrap_or(("", "")),
        };
        // `src: url(data:...` is long: go on after it.
        let url = url.trim();
        if !url.is_empty() {
            out.push((at, url.replace('\\', "")));
        }
        at = text.len() - left.len();
    }
    out
}

/// The icons of a web app manifest.
pub fn manifest<'a>(from: &'a str, text: &str, out: &mut Vec<Link<'a>>) {
    for url in super::manifest_files(text) {
        if is_address(&url) {
            out.push(Link {
                from,
                at: text.find(&url).unwrap_or(0),
                url,
                kind: Kind::File,
                base: None,
            });
        }
    }
}

/// `http://localhost:3000` in a script, whatever the page.
pub fn local<'a>(from: &'a str, text: &str, out: &mut Vec<Link<'a>>) {
    for host in ["http://localhost:", "http://127.0.0.1:"] {
        for (at, _) in text.match_indices(host) {
            let rest = &text[at..];
            let end = rest
                .find(|c: char| !c.is_ascii_alphanumeric() && !matches!(c, ':' | '/' | '.'))
                .unwrap_or(rest.len());
            let url = &rest[..end];
            let port = url[host.len()..].split('/').next().unwrap_or("");
            let url = &url[..host.len() + port.len()];
            // The address the Supabase library has when none is given.
            if port.len() > 1 && port.chars().all(|c| c.is_ascii_digit()) && port != "9999" {
                out.push(Link {
                    from,
                    at,
                    url: url.into(),
                    kind: Kind::Code,
                    base: None,
                });
            }
        }
    }
}

/// An address to look at: not `#top`, `mailto:`, `data:` or a template.
fn is_address(url: &str) -> bool {
    let url = url.trim();
    if url.is_empty() || url.starts_with(['#', '?']) || url.starts_with("//") {
        return false;
    }
    if ["{{", "${", "<%", "{%"].iter().any(|t| url.contains(t)) {
        return false;
    }
    let scheme = url.split(['/', '?', '#']).next().unwrap_or("");
    !scheme.contains(':') || url.starts_with("http://") || url.starts_with("https://")
}

/// Without `?query` and `#part`, `%20` read.
pub fn path(url: &str) -> String {
    let path = url.split(['?', '#']).next().unwrap_or("");
    let bytes = path.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let code = (bytes[at] == b'%')
            .then(|| path.get(at + 1..at + 3))
            .flatten()
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        out.push(code.unwrap_or(bytes[at]));
        at += if code.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `a/../b/./c/` → `b/c`, and whether it goes above the top, where browsers
/// stop.
pub fn flat(path: &str) -> (String, bool) {
    let mut out: Vec<&str> = Vec::new();
    let mut above = false;
    for segment in path.split('/') {
        match segment {
            "" | "." => {}
            ".." => above |= out.pop().is_none(),
            s => out.push(s),
        }
    }
    (out.join("/"), above)
}
