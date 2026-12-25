//! The environment variables a project expects, from the example it gives.

use crate::model::EnvVariable;
use crate::path::join;
use crate::tree::Tree;

/// Never `.env` itself: it holds secrets.
pub const EXAMPLES: &[&str] = &[
    ".env.example",
    ".env.sample",
    ".env.template",
    ".env.dist",
    ".env.local.example",
    ".env.example.local",
    "env.example",
];

/// Where the values are, on the machine of a developer. The detection never
/// reads them; the doctor only tells which names are filled in.
pub const REAL: &[&str] = &[
    ".env",
    ".env.local",
    ".env.development",
    ".env.development.local",
];

/// The variables of the examples in `dirs`. Their values stay out of the
/// answer: some people put real ones there.
pub fn variables(tree: &Tree, dirs: &[&str]) -> Vec<EnvVariable> {
    let mut out: Vec<EnvVariable> = Vec::new();
    for dir in dirs {
        for file in EXAMPLES {
            for (name, value) in lines(tree.text(dir, file).unwrap_or("")) {
                if !out.iter().any(|v| v.name == name) {
                    out.push(EnvVariable {
                        name: name.into(),
                        has_example: !value.is_empty(),
                        file: join(dir, file),
                    });
                }
            }
        }
    }
    out
}

/// `NAME=value` of each line.
pub fn lines(text: &str) -> impl Iterator<Item = (&str, &str)> {
    text.lines().filter_map(line)
}

fn line(line: &str) -> Option<(&str, &str)> {
    let line = line.trim();
    let (name, value) = line
        .strip_prefix("export ")
        .unwrap_or(line)
        .split_once('=')?;
    let name = name.trim();
    let valid = !name.is_empty()
        && !name.starts_with(|c: char| c.is_ascii_digit())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    let value = value.split(" #").next().unwrap_or("").trim();
    valid.then(|| (name, value.trim_matches(['"', '\''])))
}
