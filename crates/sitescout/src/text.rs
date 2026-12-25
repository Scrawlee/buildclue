//! Reading configuration files that are not code. Everything is lenient: a
//! broken file reads as an empty one.

use serde_json::Value;

/// JSON, with the comments and trailing commas many tools accept.
pub fn json(text: &str) -> Option<Value> {
    let text = text.trim_start_matches('\u{feff}');
    serde_json::from_str(text)
        .or_else(|_| serde_json::from_str(&without_comments(text)))
        .ok()
}

fn without_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut in_string = false;
    while let Some(c) = chars.next() {
        if in_string {
            out.push(c);
            match c {
                '\\' => out.extend(chars.next()),
                '"' => in_string = false,
                _ => {}
            }
            continue;
        }
        match (c, chars.peek()) {
            ('"', _) => {
                in_string = true;
                out.push(c);
            }
            ('/', Some('/')) => while chars.next_if(|c| *c != '\n').is_some() {},
            ('/', Some('*')) => {
                chars.next();
                let mut last = ' ';
                for c in chars.by_ref() {
                    if last == '*' && c == '/' {
                        break;
                    }
                    last = c;
                }
            }
            ('}' | ']', _) => {
                let end = out.trim_end().len();
                if out[..end].ends_with(',') {
                    out.truncate(end - 1);
                }
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    out
}

pub fn toml(text: &str) -> Option<Value> {
    toml::from_str(text).ok()
}

/// The text of a top-level `key: value` of a YAML file.
pub fn yaml<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines().find_map(|l| yaml_line(l, key))
}

/// The same for a key at any depth.
pub fn yaml_anywhere<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines()
        .find_map(|l| yaml_line(l.trim_start_matches([' ', '\t', '-']), key))
}

fn yaml_line<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    scalar(line.strip_prefix(key)?.trim_start().strip_prefix(':')?)
}

/// A value without its quotes or the comment after it.
fn scalar(raw: &str) -> Option<&str> {
    let raw = raw.trim();
    let value = match raw.chars().next()? {
        q @ ('"' | '\'') => raw[1..].split(q).next()?,
        _ => raw.split(" #").next()?.trim_end(),
    };
    (!value.is_empty() && !value.starts_with('#')).then_some(value)
}

/// The items of a top-level list (`packages:` in pnpm-workspace.yaml).
pub fn yaml_list<'a>(text: &'a str, key: &str) -> Vec<&'a str> {
    let mut lines = text.lines();
    let Some(first) = lines.find_map(|l| l.strip_prefix(key)?.trim_start().strip_prefix(':'))
    else {
        return Vec::new();
    };
    if let Some(inline) = first.trim().strip_prefix('[') {
        let inline = inline.split(']').next().unwrap_or("");
        return inline.split(',').filter_map(scalar).collect();
    }
    lines
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map_while(|l| l.strip_prefix('-'))
        .filter_map(scalar)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jsonc() {
        let v =
            json("\u{feff}{ // a\n \"u\": \"http://x/*y*/\", /* b */ \"l\": [1, 2,],\n}").unwrap();
        assert_eq!(v["u"], "http://x/*y*/");
        assert_eq!(v["l"][1], 2);
        assert_eq!(json("{oops"), None);
    }

    #[test]
    fn yaml_values() {
        let t = "site_dir: 'my site' # x\ntheme:\n  name: material\nplain: a#b # c\nempty:\n";
        assert_eq!(yaml(t, "site_dir"), Some("my site"));
        assert_eq!(yaml(t, "name"), None);
        assert_eq!(yaml_anywhere(t, "name"), Some("material"));
        assert_eq!(yaml(t, "plain"), Some("a#b"));
        assert_eq!(yaml(t, "empty"), None);
        let t = "packages:\n  # all\n  - 'apps/*'\n  - \"!apps/old\"\ncatalog:\n  - no\n";
        assert_eq!(yaml_list(t, "packages"), ["apps/*", "!apps/old"]);
        assert_eq!(yaml_list("packages: [a, 'b/*']", "packages"), ["a", "b/*"]);
    }
}
