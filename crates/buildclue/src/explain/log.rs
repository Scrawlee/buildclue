//! The lines of an output, as people read them.

use super::{Cause, CauseCode};
use crate::model::Fix;

/// What comes at the end matters most when there is too much.
const MAX_BYTES: usize = 8 * 1024 * 1024;
const MAX_LINE: usize = 1000;

/// Extensions of the files an error is found in.
const SOURCES: &[&str] = &[
    "js", "jsx", "mjs", "cjs", "ts", "tsx", "mts", "cts", "vue", "svelte", "astro", "css", "scss",
    "sass", "less", "html", "md", "mdx", "json", "yml", "yaml", "toml", "py", "rb",
];

pub struct Log {
    pub lines: Vec<String>,
    /// The number of the first one.
    first: usize,
}

impl Log {
    pub fn new(output: &str) -> Self {
        let mut start = output.len().saturating_sub(MAX_BYTES);
        while !output.is_char_boundary(start) {
            start += 1;
        }
        Self {
            first: output[..start].matches('\n').count() + 1,
            lines: output[start..].lines().map(clean).collect(),
        }
    }

    /// The first line that `read` understands.
    pub fn find<T>(&self, read: impl Fn(&str) -> Option<T>) -> Option<(usize, T)> {
        let mut lines = self.lines.iter().enumerate();
        lines.find_map(|(at, line)| Some((at, read(line)?)))
    }

    /// The first line that holds one of these texts.
    pub fn any(&self, texts: &[&str]) -> Option<usize> {
        self.find(|l| texts.iter().any(|t| l.contains(t)).then_some(()))
            .map(|(at, ())| at)
    }

    pub fn has(&self, text: &str) -> bool {
        self.any(&[text]).is_some()
    }

    pub fn cause(&self, at: usize, code: CauseCode, message: impl Into<String>) -> Cause {
        Cause {
            code,
            message: message.into(),
            fix: None,
            file: None,
            line: None,
            excerpt: self.lines[at].trim().to_string(),
            log_line: self.first + at,
        }
    }

    /// The same, with the file named on this line or just after.
    pub fn located(&self, at: usize, code: CauseCode, message: impl Into<String>) -> Cause {
        let mut cause = self.cause(at, code, message);
        if let Some((file, line)) = self.place(at) {
            cause.file = Some(file);
            cause.line = line;
        }
        cause
    }

    /// A file of the project, near a line of the output.
    pub fn place(&self, at: usize) -> Option<(String, Option<usize>)> {
        let around = at..(at + 9).min(self.lines.len());
        let before = at.saturating_sub(2)..at;
        let found: Vec<_> = around
            .chain(before.rev())
            .filter_map(|i| self.lines[i].split_whitespace().find_map(place))
            .collect();
        // One with its line says more.
        let exact = found.iter().find(|(_, line)| line.is_some());
        exact.or(found.first()).cloned()
    }

    /// The command that adds a package, with the project's package manager.
    pub fn add(&self, package: &str) -> Fix {
        let starts = |texts: &[&str]| {
            let mut lines = self
                .lines
                .iter()
                .map(|l| l.trim_start_matches(['$', '>', ' ']));
            lines.any(|l| texts.iter().any(|t| l.starts_with(t)))
        };
        let command = if starts(&["pnpm ", "ERR_PNPM", "[ERR_PNPM", "ELIFECYCLE"]) {
            "pnpm add"
        } else if starts(&["yarn ", "YN0"]) {
            "yarn add"
        } else if starts(&["bun install", "bun run"]) {
            "bun add"
        } else {
            "npm install"
        };
        run(format!("{command} {package}"))
    }
}

/// A fix that is a command.
pub fn run(command: impl Into<String>) -> Fix {
    Fix {
        command: Some(command.into()),
        file: None,
        code: None,
    }
}

/// Without colors, and without the time that CI services write first.
fn clean(line: &str) -> String {
    // A progress bar writes on itself.
    let line = line.trim_end_matches('\r');
    let line = line.rsplit('\r').next().unwrap_or(line);
    let mut out = String::new();
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            // `ESC [ 31 m`
            if chars.next() == Some('[') {
                chars.by_ref().find(|c| ('@'..='~').contains(c));
            }
        } else if c == '\t' {
            out.push(' ');
        } else if !c.is_control() {
            out.push(c);
        }
        if out.len() > MAX_LINE {
            break;
        }
    }
    match out.split_once(' ') {
        Some((time, rest)) if is_time(time) => rest.to_string(),
        _ => out,
    }
}

/// `2026-12-25T01:34:47.123Z`
fn is_time(word: &str) -> bool {
    let word = word.trim_start_matches('[').trim_end_matches(']');
    let shape = |i: usize, c: u8| word.as_bytes().get(i) == Some(&c);
    word.len() >= 19 && shape(4, b'-') && shape(7, b'-') && shape(10, b'T') && shape(13, b':')
}

/// `src/a.ts:12:3`, `src/a.ts(12,3):`, `[src/a.ts:12:3]`
fn place(word: &str) -> Option<(String, Option<usize>)> {
    let trimmed: &[char] = &['[', ']', '(', ')', '"', '\'', '`', ',', ':', '<', '>'];
    let word = word.trim_matches(trimmed);
    let word = word.strip_prefix("file://").unwrap_or(word);
    let end = word.find([':', '(']).unwrap_or(word.len());
    let file = &word[..end];
    let (stem, extension) = file.rsplit_once('.')?;
    // Neither packages nor what the build itself writes.
    let outside = [
        "node_modules",
        "internal/",
        "://",
        "*",
        "/chunks/",
        "/.next/",
        "/.svelte-kit/",
    ];
    if !SOURCES.contains(&extension)
        || stem.is_empty()
        || stem.starts_with('@')
        || outside.iter().any(|o| file.contains(o))
    {
        return None;
    }
    let number: String = word[end..]
        .trim_start_matches([':', '('])
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    // A name alone may be anything: `index.html`, `Node.js`.
    if number.is_empty() && !file.contains('/') {
        return None;
    }
    Some((file.trim_start_matches("./").into(), number.parse().ok()))
}

/// The text after `start`.
pub fn after<'a>(line: &'a str, start: &str) -> Option<&'a str> {
    line.split_once(start).map(|(_, rest)| rest)
}

/// The text after `start`, up to `end`.
pub fn between<'a>(line: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let (inside, _) = after(line, start)?.split_once(end)?;
    (!inside.is_empty()).then_some(inside)
}

/// The text in the first quotes, whichever they are.
pub fn quoted(text: &str) -> Option<&str> {
    let at = text.find(['"', '\'', '`', '‘', '“'])?;
    let open = text[at..].chars().next()?;
    let close = match open {
        '‘' => '’',
        '“' => '”',
        same => same,
    };
    let inside = &text[at + open.len_utf8()..];
    let inside = &inside[..inside.find(close)?];
    (!inside.is_empty()).then_some(inside)
}
