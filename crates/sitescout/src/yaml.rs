//! The part of YAML people write by hand in configuration files: blocks,
//! lists, inline values, quotes, block texts, anchors and merges. What it does
//! not know reads as text, never as a failure.

use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// Deeper blocks are left out: no configuration has them.
const MAX_DEPTH: usize = 32;
/// Aliases repeat what they name: a file of a few lines could grow without end.
const MAX_ALIASES: usize = 1000;

struct Line<'a> {
    indent: usize,
    text: &'a str,
}

struct Parser<'a> {
    lines: Vec<Line<'a>>,
    at: usize,
    anchors: BTreeMap<&'a str, Value>,
    aliases: usize,
}

/// The first document of a file.
pub fn parse(text: &str) -> Value {
    let lines = text
        .trim_start_matches('\u{feff}')
        .lines()
        .skip_while(|l| l.starts_with(['%', '#']) || l.trim().is_empty() || l.trim() == "---")
        .take_while(|l| !l.starts_with("---") && !l.starts_with("..."))
        .map(|l| {
            let text = l.trim_start_matches(' ');
            Line {
                indent: l.len() - text.len(),
                text: text.trim_end(),
            }
        })
        .collect();
    let mut parser = Parser {
        lines,
        at: 0,
        anchors: BTreeMap::new(),
        aliases: 0,
    };
    parser.block(0, 0)
}

impl<'a> Parser<'a> {
    /// The next line that says something, without its comment.
    fn peek(&mut self) -> Option<(usize, &'a str)> {
        while let Some(line) = self.lines.get(self.at) {
            if !line.text.is_empty() && !line.text.starts_with('#') {
                return Some((line.indent, line.text));
            }
            self.at += 1;
        }
        None
    }

    /// What is indented by at least `min`.
    fn block(&mut self, min: usize, depth: usize) -> Value {
        let Some((indent, text)) = self.peek().filter(|(i, _)| *i >= min) else {
            return Value::Null;
        };
        if depth > MAX_DEPTH {
            while self.peek().is_some_and(|(i, _)| i >= min) {
                self.at += 1;
            }
            return Value::Null;
        }
        if is_item(text) {
            self.list(indent, depth)
        } else if key(text).is_some() {
            self.map(indent, depth)
        } else {
            self.at += 1;
            self.inline(text, min, depth)
        }
    }

    fn list(&mut self, indent: usize, depth: usize) -> Value {
        let mut out = Vec::new();
        while let Some((i, text)) = self.peek().filter(|(i, t)| *i == indent && is_item(t)) {
            let rest = text[1..].trim_start();
            if rest.is_empty() || rest.starts_with('#') {
                self.at += 1;
                out.push(self.block(indent + 1, depth + 1));
            } else if is_item(rest) || key(rest).is_some() {
                // `- name: x` opens a block where `name` starts.
                self.lines[self.at] = Line {
                    indent: i + text.len() - rest.len(),
                    text: rest,
                };
                out.push(self.block(indent + 1, depth + 1));
            } else {
                self.at += 1;
                out.push(self.inline(rest, indent + 1, depth + 1));
            }
        }
        Value::Array(out)
    }

    fn map(&mut self, indent: usize, depth: usize) -> Value {
        let mut out = Map::new();
        let mut merged = Vec::new();
        while let Some((i, text)) = self.peek().filter(|(i, _)| *i >= indent) {
            self.at += 1;
            // A stray line: what belongs to it goes with it.
            let Some((name, rest)) = key(text).filter(|_| i == indent) else {
                continue;
            };
            // A list may be at the level of its key.
            let start = self.at;
            let below = match self.peek() {
                Some((i, t)) if i == indent && is_item(t) => indent,
                _ => indent + 1,
            };
            // What looks like a comment may open a block text.
            self.at = start;
            let value = self.inline(rest, below, depth + 1);
            if name == "<<" {
                merged.push(value);
            } else {
                out.insert(name, value);
            }
        }
        for value in merged {
            let sources = match value {
                Value::Array(list) => list,
                one => vec![one],
            };
            for source in sources {
                let Value::Object(source) = source else {
                    continue;
                };
                for (name, value) in source {
                    out.entry(name).or_insert(value);
                }
            }
        }
        Value::Object(out)
    }

    /// The value written after a key or a dash, which may go on below.
    fn inline(&mut self, text: &'a str, below: usize, depth: usize) -> Value {
        let text = text.trim();
        if text.is_empty() || text.starts_with('#') {
            return self.block(below, depth);
        }
        if let Some(rest) = text.strip_prefix('&') {
            let (name, rest) = rest.split_once(' ').unwrap_or((rest, ""));
            let value = self.inline(rest, below, depth);
            self.anchors.insert(name, value.clone());
            return value;
        }
        if let Some(name) = text.strip_prefix('*') {
            self.aliases += 1;
            let name = name.split([' ', '#']).next().unwrap_or("");
            let known = self
                .anchors
                .get(name)
                .filter(|_| self.aliases < MAX_ALIASES);
            // A copy of a copy of a copy: only plain blocks are repeated.
            return known.filter(|v| size(v) < 200).cloned().unwrap_or_default();
        }
        if let Some(rest) = text.strip_prefix('!') {
            let rest = rest.split_once(' ').map_or("", |(_, r)| r);
            return self.inline(rest, below, depth);
        }
        if text.starts_with(['|', '>']) {
            return self.text(below, text.starts_with('>'));
        }
        if text.starts_with(['[', '{']) {
            let mut whole = without_comment(text).to_string();
            // It may close on another line.
            while !balanced(&whole) && whole.len() < 10_000 {
                let Some((_, more)) = self.peek() else { break };
                self.at += 1;
                whole.push(' ');
                whole.push_str(without_comment(more));
            }
            let chars: Vec<char> = whole.chars().collect();
            return flow(&chars, &mut 0, depth);
        }
        let first = without_comment(text);
        // A text without quotes may go on below, as long as it is indented.
        let mut whole = String::new();
        while first.len() == text.len() && !first.starts_with(['"', '\'']) {
            let more = self.lines.get(self.at);
            let Some(more) = more.filter(|l| l.indent >= below.max(1) && !l.text.starts_with('#'))
            else {
                break;
            };
            if whole.is_empty() {
                whole.push_str(first);
            }
            whole.push(' ');
            whole.push_str(without_comment(more.text));
            self.at += 1;
        }
        if whole.is_empty() {
            scalar(first)
        } else {
            Value::String(whole.trim_end().into())
        }
    }

    /// `|` keeps the line ends, `>` makes spaces of them.
    fn text(&mut self, min: usize, folded: bool) -> Value {
        let mut out: Vec<String> = Vec::new();
        let mut first = None;
        while let Some(line) = self.lines.get(self.at) {
            if !line.text.is_empty() {
                if line.indent < min.max(1) {
                    break;
                }
                let first = *first.get_or_insert(line.indent);
                let more = line.indent.saturating_sub(first);
                out.push(" ".repeat(more) + line.text);
            } else {
                out.push(String::new());
            }
            self.at += 1;
        }
        Value::String(out.join(if folded { " " } else { "\n" }).trim_end().into())
    }
}

fn is_item(text: &str) -> bool {
    text == "-" || text.starts_with("- ")
}

/// `name: rest`, the name without its quotes.
fn key(text: &str) -> Option<(String, &str)> {
    if text.starts_with(['[', '{', '|', '>', '#']) {
        return None;
    }
    if let Some(quote) = text.chars().next().filter(|c| matches!(c, '"' | '\'')) {
        let (name, rest) = text[1..].split_once(quote)?;
        let rest = rest.trim_start().strip_prefix(':')?;
        return (rest.is_empty() || rest.starts_with(' ')).then(|| (name.into(), rest));
    }
    let end = text
        .match_indices(':')
        .map(|(i, _)| i)
        .find(|i| text[i + 1..].is_empty() || text[i + 1..].starts_with([' ', '\t']))?;
    let name = text[..end].trim_end();
    (!name.contains(" #")).then(|| (name.into(), &text[end + 1..]))
}

/// A comment starts with ` #`, outside quotes.
fn without_comment(text: &str) -> &str {
    let mut quote = None;
    let mut before = ' ';
    for (i, c) in text.char_indices() {
        match quote {
            Some(q) if c == q && before != '\\' => quote = None,
            Some(_) => {}
            None if matches!(c, '"' | '\'') && matches!(before, ' ' | '[' | '{' | ',' | ':') => {
                quote = Some(c);
            }
            None if c == '#' && before == ' ' => return text[..i].trim_end(),
            None => {}
        }
        before = c;
    }
    text
}

fn balanced(text: &str) -> bool {
    let count = |c: char| text.matches(c).count();
    count('[') <= count(']') && count('{') <= count('}')
}

fn size(value: &Value) -> usize {
    match value {
        Value::Array(list) => 1 + list.iter().map(size).sum::<usize>(),
        Value::Object(map) => 1 + map.values().map(size).sum::<usize>(),
        _ => 1,
    }
}

/// `[a, {b: c}]`
fn flow(chars: &[char], at: &mut usize, depth: usize) -> Value {
    let open = chars[*at];
    *at += 1;
    let (mut list, mut map) = (Vec::new(), Map::new());
    let mut name: Option<String> = None;
    let mut word = String::new();
    let mut value: Option<Value> = None;
    let mut quote = None;
    let mut quoted = false;
    while let Some(&c) = chars.get(*at) {
        if let Some(q) = quote {
            word.push(c);
            if c == q {
                quote = None;
            }
        } else {
            match c {
                '"' | '\'' if word.trim().is_empty() => {
                    quote = Some(c);
                    quoted = true;
                    word.push(c);
                }
                '[' | '{' if word.trim().is_empty() && depth < MAX_DEPTH => {
                    value = Some(flow(chars, at, depth + 1));
                    continue;
                }
                // `[a: b]` holds a map of one name.
                ':' if name.is_none()
                    && (quoted || chars.get(*at + 1).is_none_or(|n| *n == ' ')) =>
                {
                    name = Some(plain(&word));
                    word.clear();
                    quoted = false;
                }
                ',' | ']' | '}' => {
                    let item = value.take().or_else(|| {
                        let word = word.trim();
                        (!word.is_empty()).then(|| scalar(word))
                    });
                    match name.take() {
                        Some(name) if open == '[' => {
                            let one = Map::from_iter([(name, item.unwrap_or_default())]);
                            list.push(Value::Object(one));
                        }
                        Some(name) => {
                            map.insert(name, item.unwrap_or_default());
                        }
                        None => list.extend(item),
                    }
                    word.clear();
                    quoted = false;
                    if c != ',' {
                        *at += 1;
                        break;
                    }
                }
                _ => word.push(c),
            }
        }
        *at += 1;
    }
    if open == '{' {
        Value::Object(map)
    } else {
        Value::Array(list)
    }
}

fn plain(word: &str) -> String {
    match scalar(word) {
        Value::String(s) => s,
        _ => word.trim().to_string(),
    }
}

fn scalar(text: &str) -> Value {
    let text = text.trim();
    if text.len() >= 2 && text.starts_with('"') && text.ends_with('"') {
        // The escapes are those of JSON, nearly.
        let inside = &text[1..text.len() - 1];
        return serde_json::from_str(text).unwrap_or_else(|_| Value::String(inside.into()));
    }
    if text.len() >= 2 && text.starts_with('\'') && text.ends_with('\'') {
        return Value::String(text[1..text.len() - 1].replace("''", "'"));
    }
    match text {
        "" | "~" | "null" => Value::Null,
        "true" => Value::Bool(true),
        "false" => Value::Bool(false),
        _ => match text.parse::<i64>() {
            // `0123` and `+1` are texts for whoever wrote them.
            Ok(n) if n.to_string() == text => n.into(),
            _ => Value::String(text.into()),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn blocks() {
        let text = "\
# Comment
name: web # after
services:
  db:
    image: \"postgres:18\"
    ports:
    - \"5432:5432\"
    - target: 80
      published: 8080
    environment: { A: b, 'C': \"d, e\", F: [1, two] }
    command: [\"sh\", \"-c\", \"a # b\"]
  empty:
url: http://a.example:80/#x
";
        assert_eq!(
            parse(text),
            json!({
                "name": "web",
                "services": {
                    "db": {
                        "image": "postgres:18",
                        "ports": ["5432:5432", { "target": 80, "published": 8080 }],
                        "environment": { "A": "b", "C": "d, e", "F": [1, "two"] },
                        "command": ["sh", "-c", "a # b"],
                    },
                    "empty": null,
                },
                "url": "http://a.example:80/#x",
            })
        );
    }

    #[test]
    fn texts_anchors_and_merges() {
        let text = "\
a: |
  one: 1
    two
b: >-
  three
  four
base: &base
  image: redis
  tty: true
copy:
  <<: *base
  tty: false
list:
  - - 1
    - 2
  -
    c: d
open: [
  x,
  y: 1
]
run: |
  # Not a comment
  a
long: one
  two
last: 1
";
        assert_eq!(
            parse(text),
            json!({
                "a": "one: 1\n  two",
                "b": "three four",
                "base": { "image": "redis", "tty": true },
                "copy": { "image": "redis", "tty": false },
                "list": [[1, 2], { "c": "d" }],
                "open": ["x", { "y": 1 }],
                "run": "# Not a comment\na",
                "long": "one two",
                "last": 1,
            })
        );
    }

    #[test]
    fn broken_files_end() {
        for text in [
            "",
            ":",
            "- ",
            "-",
            "a: [",
            "a: {b",
            "a: \"",
            "- - - -",
            "a:\n b\n  c: d",
            "'",
            "\"a",
            "&",
            "*",
            "!",
            "a: &x",
            "a: *x",
            "é: ü",
            "a:\n\tb: c",
            "[",
            "{",
            "{:}",
            "[']",
            "? a",
        ] {
            parse(text);
        }
        parse(&"- ".repeat(5000));
        parse(&"[".repeat(5000));
        parse(&(0..200).map(|i| " ".repeat(i) + "a:\n").collect::<String>());
        // Each line would double the size of the one before.
        let bomb = (1..60).fold("a0: &a0 [x, x]\n".to_string(), |t, i| {
            t + &format!(
                "a{i}: &a{i} [*a{0}, *a{0}]\nb{i}: &b{i}\n  - *a{0}\n  - *a{0}\n",
                i - 1
            )
        });
        assert!(size(&parse(&bomb)) < 100_000);
    }
}
