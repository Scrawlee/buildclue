//! What the packages of other languages call: JSON in, JSON out, so that
//! each one only has to turn an answer into its own types.
//!
//! An answer is `{"ok": ...}` or `{"error": "..."}`.

use buildclue::{Build, CheckOptions, Machine, Options, Tree};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Input<O: Default> {
    #[serde(default)]
    paths: Vec<String>,
    #[serde(default)]
    files: BTreeMap<String, String>,
    #[serde(default)]
    options: O,
    #[serde(default)]
    machine: Machine,
}

impl Input<Options> {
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
    answer(input, |i: Input<Options>| {
        json!(buildclue::detect_all(&i.tree(), &i.options))
    })
}

/// The best site, or `null`.
pub fn detect(input: &[u8]) -> String {
    answer(input, |i: Input<Options>| {
        json!(buildclue::detect(&i.tree(), &i.options))
    })
}

/// The files to read, from `{"paths", "options"}`.
pub fn files_to_read(input: &[u8]) -> String {
    answer(input, |i: Input<Options>| {
        json!(i.tree().files_to_read(i.options.root.as_deref()))
    })
}

/// What is wrong with a built site, from `{"files", "paths", "options"}`.
pub fn check(input: &[u8]) -> String {
    answer(input, |i: Input<CheckOptions>| {
        let mut build = Build::from_paths(&i.paths);
        for (path, contents) in i.files {
            build.insert(&path, contents);
        }
        json!(buildclue::check(&build, &i.options))
    })
}

/// The files of a built site to read, from `{"paths"}`.
pub fn files_to_check(input: &[u8]) -> String {
    answer(input, |i: Input<CheckOptions>| {
        json!(Build::from_paths(&i.paths).files_to_read())
    })
}

/// What to look at on a machine, from `{"files", "paths", "options"}`, or `null`.
pub fn needs(input: &[u8]) -> String {
    answer(input, |i: Input<Options>| {
        json!(buildclue::needs(&i.tree(), &i.options))
    })
}

/// What keeps a project from running on a machine, from
/// `{"files", "paths", "options", "machine"}`, or `null`.
pub fn diagnose(input: &[u8]) -> String {
    answer(input, |i: Input<Options>| {
        json!(buildclue::diagnose(&i.tree(), &i.options, &i.machine))
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Output {
    output: String,
}

/// Why a build failed, from `{"output"}`.
pub fn explain(input: &[u8]) -> String {
    answer(input, |i: Output| json!(buildclue::explain(&i.output)))
}

fn answer<I: DeserializeOwned>(input: &[u8], run: impl FnOnce(I) -> Value) -> String {
    match serde_json::from_slice(input) {
        Ok(input) => json!({ "ok": run(input) }),
        Err(e) => json!({ "error": e.to_string() }),
    }
    .to_string()
}
