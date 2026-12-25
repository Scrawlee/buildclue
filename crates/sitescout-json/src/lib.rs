//! What the packages of other languages call: JSON in, JSON out, so that
//! each one only has to turn an answer into its own types.
//!
//! An answer is `{"ok": ...}` or `{"error": "..."}`.

use serde::Deserialize;
use serde_json::{Value, json};
use sitescout::{Options, Tree};
use std::collections::BTreeMap;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Input {
    #[serde(default)]
    paths: Vec<String>,
    #[serde(default)]
    files: BTreeMap<String, String>,
    #[serde(default)]
    options: Options,
}

impl Input {
    fn tree(&self) -> Tree {
        let mut tree = Tree::from_paths(&self.paths);
        for (path, contents) in &self.files {
            tree.insert(path, contents.as_str());
        }
        tree
    }
}

/// Every site of `{"files", "paths", "options"}`, the most likely first.
pub fn detect_all(input: &[u8]) -> String {
    answer(input, |i| {
        json!(sitescout::detect_all(&i.tree(), &i.options))
    })
}

/// The best site, or `null`.
pub fn detect(input: &[u8]) -> String {
    answer(input, |i| json!(sitescout::detect(&i.tree(), &i.options)))
}

/// The files to read, from `{"paths", "options"}`.
pub fn files_to_read(input: &[u8]) -> String {
    answer(input, |i| {
        json!(i.tree().files_to_read(i.options.root.as_deref()))
    })
}

fn answer(input: &[u8], run: impl FnOnce(Input) -> Value) -> String {
    match serde_json::from_slice(input) {
        Ok(input) => json!({ "ok": run(input) }),
        Err(e) => json!({ "error": e.to_string() }),
    }
    .to_string()
}
