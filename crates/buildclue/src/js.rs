//! Reads the settings of a JavaScript or TypeScript config file without
//! running it: a tokenizer, then every `key: value` with the keys and calls
//! around it. `build: { outDir: "x" }` gives `build` > `outDir`, and
//! `kit({ adapter: static({ pages: "x" }) })` gives
//! `kit()` > `adapter` > `static()` > `pages`.

use crate::path;
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Str(String),
    /// A template with `${...}` in it.
    Template,
    Word(String),
    Punct(char),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// `anchored`: built from the config file's own folder
    /// (`path.resolve(__dirname, "dist")`), whatever the tool's root is.
    Str {
        text: String,
        anchored: bool,
    },
    Bool(bool),
    /// A constant of the file, resolved when asked for.
    Name(String),
    /// Computed by code.
    Unknown,
}

/// A number that is set, but maybe computed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Number {
    Known(u64),
    Unknown,
}

#[derive(Debug, Default)]
pub struct Config {
    entries: Vec<(Vec<String>, Value)>,
    constants: HashMap<String, Value>,
    calls: Vec<String>,
    strings: Vec<String>,
}

impl Config {
    pub fn parse(text: &str) -> Self {
        let tokens = tokenize(text);
        let mut config = Self::default();
        // Labels of each open bracket: the key it is the value of, the call it belongs to.
        let mut open: Vec<Vec<String>> = Vec::new();
        let mut key: Option<String> = None;
        let mut i = 0;
        while i < tokens.len() {
            let before = i.checked_sub(1).map(|p| &tokens[p]);
            match &tokens[i] {
                Token::Word(w) | Token::Str(w)
                    if tokens.get(i + 1) == Some(&Token::Punct(':'))
                        && matches!(before, Some(Token::Punct('{' | ','))) =>
                {
                    let mut at: Vec<String> = open.iter().flatten().cloned().collect();
                    at.push(w.clone());
                    config.entries.push((at, value(&tokens, i + 2)));
                    key = Some(w.clone());
                    i += 2;
                    continue;
                }
                Token::Word(w) if tokens.get(i + 1) == Some(&Token::Punct('=')) => {
                    if matches!(before, Some(Token::Word(k)) if matches!(k.as_str(), "const" | "let" | "var"))
                    {
                        config.constants.insert(w.clone(), value(&tokens, i + 2));
                    }
                }
                Token::Str(s) => config.strings.push(s.clone()),
                Token::Punct(c @ ('(' | '{' | '[')) => {
                    let mut labels: Vec<String> = key.take().into_iter().collect();
                    if *c == '('
                        && let Some(Token::Word(f)) = before
                    {
                        config.calls.push(f.clone());
                        labels.push(format!("{f}()"));
                    }
                    open.push(labels);
                }
                Token::Punct(')' | '}' | ']') => {
                    open.pop();
                    key = None;
                }
                Token::Punct(',' | ';') => key = None,
                _ => {}
            }
            i += 1;
        }
        config
    }

    pub fn number(&self, keys: &[&str]) -> Option<Number> {
        // Digits are read as a name.
        Some(match self.raw(keys)? {
            Value::Name(n) => n.parse().map_or(Number::Unknown, Number::Known),
            _ => Number::Unknown,
        })
    }

    fn resolve<'a>(&'a self, value: &'a Value) -> &'a Value {
        match value {
            Value::Name(n) => match self.constants.get(n) {
                Some(Value::Name(_)) | None => &Value::Unknown,
                Some(v) => v,
            },
            v => v,
        }
    }

    /// The first value whose keys end with the last of `keys`, inside the
    /// others in that order: `["build", "outDir"]`.
    pub fn get(&self, keys: &[&str]) -> Option<&Value> {
        self.raw(keys).map(|v| self.resolve(v))
    }

    fn raw(&self, keys: &[&str]) -> Option<&Value> {
        let (last, outer) = keys.split_last()?;
        self.entries
            .iter()
            .find(|(at, _)| {
                at.last().is_some_and(|k| k == last) && {
                    let mut around = at[..at.len() - 1].iter();
                    outer.iter().all(|k| around.any(|a| a == k))
                }
            })
            .map(|(_, v)| v)
    }

    /// The value of a key that belongs to the config itself (only calls
    /// around it, no other key).
    pub fn top(&self, key: &str) -> Option<&Value> {
        self.entries
            .iter()
            .find(|(at, _)| {
                at.split_last()
                    .is_some_and(|(k, around)| k == key && around.iter().all(|a| a.ends_with("()")))
            })
            .map(|(_, v)| self.resolve(v))
    }

    pub fn text(&self, keys: &[&str]) -> Option<&str> {
        match self.get(keys) {
            Some(Value::Str { text, .. }) => Some(text),
            _ => None,
        }
    }

    /// The key is there and not `false`.
    pub fn enabled(&self, keys: &[&str]) -> bool {
        self.get(keys).is_some_and(|v| *v != Value::Bool(false))
    }

    pub fn is_false(&self, keys: &[&str]) -> bool {
        self.get(keys) == Some(&Value::Bool(false))
    }

    pub fn calls(&self, name: &str) -> bool {
        self.calls.iter().any(|c| c == name)
    }

    /// A string of the file, such as an import.
    pub fn mentions(&self, text: &str) -> bool {
        self.strings.iter().any(|s| s == text)
    }
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}

fn tokenize(text: &str) -> Vec<Token> {
    let chars: Vec<char> = text.chars().collect();
    let mut out: Vec<Token> = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        match c {
            '/' if next == Some('/') => {
                while i < chars.len() && chars[i] != '\n' {
                    i += 1;
                }
            }
            '/' if next == Some('*') => {
                i += 2;
                while i < chars.len() && !(chars[i] == '*' && chars.get(i + 1) == Some(&'/')) {
                    i += 1;
                }
                i += 2;
            }
            '/' if starts_regex(out.last()) => {
                i += 1;
                let mut class = false;
                while i < chars.len() && chars[i] != '\n' && (class || chars[i] != '/') {
                    match chars[i] {
                        '\\' => i += 1,
                        '[' => class = true,
                        ']' => class = false,
                        _ => {}
                    }
                    i += 1;
                }
                i += 1;
                out.push(Token::Template);
            }
            '"' | '\'' | '`' => {
                let mut s = String::new();
                let mut computed = false;
                i += 1;
                while i < chars.len() && chars[i] != c {
                    if chars[i] == '\\' {
                        i += 1;
                    } else if c == '`' && chars[i] == '$' && chars.get(i + 1) == Some(&'{') {
                        computed = true;
                    } else if c != '`' && chars[i] == '\n' {
                        break;
                    }
                    s.extend(chars.get(i));
                    i += 1;
                }
                i += 1;
                out.push(if computed {
                    Token::Template
                } else {
                    Token::Str(s)
                });
            }
            c if is_word(c) => {
                let start = i;
                while i < chars.len() && is_word(chars[i]) {
                    i += 1;
                }
                out.push(Token::Word(chars[start..i].iter().collect()));
            }
            c => {
                if !c.is_whitespace() {
                    out.push(Token::Punct(c));
                }
                i += 1;
            }
        }
    }
    out
}

/// After a value, `/` divides; elsewhere it opens a regular expression.
fn starts_regex(before: Option<&Token>) -> bool {
    match before {
        None => true,
        Some(Token::Punct(c)) => !matches!(c, ')' | ']' | '}'),
        Some(Token::Word(w)) => w == "return",
        _ => false,
    }
}

/// The value starting at `i`.
fn value(tokens: &[Token], i: usize) -> Value {
    let plain = |s: &str| Value::Str {
        text: s.to_string(),
        anchored: false,
    };
    // What follows a complete value: the end, a comma, `as const`...
    let ends = |i: usize| {
        !matches!(
            tokens.get(i),
            Some(Token::Punct(
                '+' | '?' | '|' | '&' | '.' | '(' | '[' | '=' | '<'
            ))
        )
    };
    match tokens.get(i) {
        Some(Token::Str(s)) if ends(i + 1) => plain(s),
        Some(Token::Word(w)) if ends(i + 1) => match w.as_str() {
            "true" => Value::Bool(true),
            "false" => Value::Bool(false),
            "undefined" | "null" => Value::Unknown,
            _ => Value::Name(w.clone()),
        },
        Some(Token::Word(w)) if w == "process" => fallback(tokens, i).unwrap_or(Value::Unknown),
        Some(Token::Word(_)) => file_path(tokens, i).unwrap_or(Value::Unknown),
        _ => Value::Unknown,
    }
}

/// `process.env.OUT || "dist"`: what it is when the variable is not set.
fn fallback(tokens: &[Token], i: usize) -> Option<Value> {
    let expression = tokens[i..]
        .iter()
        .take_while(|t| !matches!(t, Token::Punct(',' | ';' | '}' | ')')));
    let expression: Vec<&Token> = expression.collect();
    match expression.as_slice() {
        [.., Token::Punct('|'), Token::Punct('|'), Token::Str(s)]
        | [.., Token::Punct('?'), Token::Punct('?'), Token::Str(s)] => Some(Value::Str {
            text: s.clone(),
            anchored: false,
        }),
        _ => None,
    }
}

/// `path.resolve(__dirname, "a", "b")`, `fileURLToPath(new URL("./a", import.meta.url))`,
/// `new URL("./a", import.meta.url).pathname`.
fn file_path(tokens: &[Token], start: usize) -> Option<Value> {
    let mut depth = 0;
    let mut parts: Vec<&str> = Vec::new();
    let mut anchored = false;
    for t in &tokens[start..] {
        match t {
            Token::Punct('(') => depth += 1,
            Token::Punct(')') if depth == 0 => break,
            Token::Punct(')') => depth -= 1,
            Token::Punct(',' | ';' | '}') if depth == 0 => break,
            Token::Punct(',' | '.') => {}
            Token::Str(s) if depth > 0 => parts.push(s),
            Token::Word(w) => match w.as_str() {
                "__dirname" | "meta" | "cwd" => anchored = true,
                "path" | "resolve" | "join" | "new" | "URL" | "fileURLToPath" | "import"
                | "url" | "dirname" | "process" | "pathname" => {}
                _ => return None,
            },
            _ => return None,
        }
    }
    if parts.is_empty() && !anchored {
        return None;
    }
    let text = parts
        .iter()
        .fold(String::new(), |dir, part| path::join(&dir, part));
    Some(Value::Str {
        text: if text.is_empty() { ".".into() } else { text },
        // `path.resolve("dist")` starts from the folder the command runs in.
        anchored: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(source: &str, keys: &[&str]) -> Option<String> {
        Config::parse(source).text(keys).map(str::to_string)
    }

    #[test]
    fn nesting() {
        let c = Config::parse(
            r#"
            import { defineConfig } from "vite";
            // build: { outDir: "commented" }
            const re = /["'{]/g;
            export default defineConfig(({ mode }) => ({
                resolve: { alias: { "@": "./src/**/*.ts" } }, /* outDir: "no" */
                test: { outDir: "reports", root: "t" },
                root: 'web',
                build: { rollupOptions: { input: 'x' }, outDir: "../public" as const },
                plugins: [sveltekit({ adapter: adapter({ pages: `site` }) })],
            }));"#,
        );
        assert_eq!(c.text(&["build", "outDir"]), Some("../public"));
        assert_eq!(c.text(&["adapter", "pages"]), Some("site"));
        assert_eq!(c.text(&["sveltekit()", "adapter()", "pages"]), Some("site"));
        assert_eq!(c.text(&["plugins", "outDir"]), None);
        assert!(matches!(c.top("root"), Some(Value::Str { text, .. }) if text == "web"));
        assert!(c.top("outDir").is_none());
        assert!(c.calls("sveltekit") && c.mentions("vite") && !c.mentions("commented"));
    }

    #[test]
    fn values() {
        for (source, expected) in [
            ("path.resolve(__dirname, '../dist')", Some("../dist")),
            ("resolve(import.meta.dirname, 'a', 'b')", Some("a/b")),
            (
                "fileURLToPath(new URL('./dist', import.meta.url))",
                Some("dist"),
            ),
            ("process.env.OUT || 'dist'", Some("dist")),
            ("process.env.OUT ?? 'dist'", Some("dist")),
            ("OUT", Some("built")),
            ("prod ? 'a' : 'b'", None),
            ("`dist/${name}`", None),
            ("'a' + b", None),
            ("getDir('x')", None),
        ] {
            let source = format!("const OUT = 'built'; export default {{ out: {source}, z: 1 }}");
            assert_eq!(text(&source, &["out"]).as_deref(), expected, "{source}");
        }
    }

    #[test]
    fn booleans() {
        let c = Config::parse(
            "export default { ssr: false, spa: { enabled: true }, prerender: ['/'] }",
        );
        assert!(c.is_false(&["ssr"]) && !c.enabled(&["ssr"]));
        assert!(c.enabled(&["spa", "enabled"]) && c.enabled(&["prerender"]));
        assert!(!c.enabled(&["missing"]));
    }

    #[test]
    fn broken_files_do_not_panic() {
        for source in [
            "",
            "'",
            "`${",
            "/*",
            "/",
            "{a:",
            "path.resolve(",
            ")))",
            "a: /[",
            "\"\\",
        ] {
            Config::parse(source);
        }
    }
}
