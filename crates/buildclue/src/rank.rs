//! Which folders look like the site, from the paths alone.

use crate::path::{depth, name};
use crate::tree::Tree;

/// Deeper folders are not projects.
pub const MAX_DEPTH: usize = 5;
/// Folders whose files are read.
const MAX_CANDIDATES: usize = 12;

/// Configs that, next to a package.json, make a site.
const SITE_CONFIGS: &[&str] = &[
    "vite.config",
    "astro.config",
    "svelte.config",
    "next.config",
    "nuxt.config",
    "gatsby-config",
    "docusaurus.config",
    "eleventy.config",
    ".eleventy",
    "vue.config",
    "quasar.config",
    "react-router.config",
    "rsbuild.config",
    "rspack.config",
    "rspress.config",
    "waku.config",
    "stencil.config",
    "webpack.config",
];

pub fn has_site_config(tree: &Tree, dir: &str) -> bool {
    tree.has(dir, "angular.json") || SITE_CONFIGS.iter().any(|c| tree.has_config(dir, c))
}

/// Folders of examples, tests, tooling or results.
fn unlikely(dir: &str) -> bool {
    dir.split('/').any(|segment| {
        matches!(
            segment.to_ascii_lowercase().as_str(),
            "example"
                | "examples"
                | "sample"
                | "samples"
                | "test"
                | "tests"
                | "__tests__"
                | "e2e"
                | "fixture"
                | "fixtures"
                | "playground"
                | "playgrounds"
                | "benchmark"
                | "benchmarks"
                | "template"
                | "templates"
                | "starters"
                | "scripts"
                | "tools"
                | "vendor"
                | "dist"
                | "build"
                | "out"
                | "output"
                | "coverage"
                | "public"
                | "static"
        ) || segment.starts_with('.')
    })
}

/// How much a folder looks like the site. `None`: no project there.
/// Penalties can make it negative: still a candidate, ranked low.
pub fn presence(tree: &Tree, dir: &str) -> Option<i32> {
    let has = |files: &[&str]| tree.has_any(dir, files);
    let hosted = has(&["netlify.toml", "vercel.json"]);
    let mut score = if has(&["package.json"]) {
        if has_site_config(tree, dir) { 100 } else { 60 }
    } else if has(&[
        "hugo.toml",
        "hugo.yaml",
        "hugo.yml",
        "hugo.json",
        "config/_default/hugo.toml",
        "config/_default/hugo.yaml",
        "config/_default/config.toml",
        "config/_default/config.yaml",
    ]) {
        95
    } else if has(&[
        "mkdocs.yml",
        "mkdocs.yaml",
        "zensical.toml",
        "book.toml",
        "Trunk.toml",
        "Dioxus.toml",
        "pelicanconf.py",
        "_quarto.yml",
        "_toc.yml",
        "myst.yml",
    ]) || (has(&["project.json"]) && has_site_config(tree, dir))
    {
        90
    } else if has(&["_config.yml", "_config.yaml"]) && has(&["Gemfile", "index.md", "index.html"]) {
        85
    } else if has(&[
        ".readthedocs.yaml",
        ".readthedocs.yml",
        "docs/conf.py",
        "docs/source/conf.py",
    ]) || (has(&["conf.py"]) && has(&["index.rst", "index.md"]))
        || (has(&["config.toml"]) && has(&["content/_index.md", "templates/index.html"]))
    {
        70
    } else if hosted {
        65
    } else if has(&["index.html"]) {
        50
    } else if has(&[
        "config.toml",
        "config.yaml",
        "_config.yml",
        "Cargo.toml",
        "pubspec.yaml",
        "project.godot",
        "elm.json",
        "deno.json",
        "deno.jsonc",
        "wrangler.toml",
        "wrangler.json",
        "wrangler.jsonc",
        "firebase.json",
        "go.mod",
    ]) || tree.csproj(dir).is_some()
    {
        25
    } else {
        return None;
    };
    if hosted {
        score += 10;
    }
    score -= 6 * depth(dir) as i32;
    if dir.is_empty() {
        score += 15;
    }
    if unlikely(dir) {
        score -= 80;
    }
    match name(dir).to_ascii_lowercase().as_str() {
        "web" | "site" | "www" | "app" | "frontend" | "client" | "website" | "ui" | "game" => {
            score += 10;
        }
        // The documentation of something else.
        "docs" | "doc" | "documentation" => score -= 20,
        _ => {}
    }
    Some(score)
}

/// The folders that may hold a site, best first.
pub fn candidates(tree: &Tree) -> Vec<String> {
    let mut ranked: Vec<(i32, &str)> = tree
        .dirs()
        .into_iter()
        .filter_map(|d| presence(tree, d).map(|s| (s, d)))
        .collect();
    ranked.sort_by(|a, b| b.0.cmp(&a.0).then(depth(a.1).cmp(&depth(b.1))));
    // In a library's repository, an example or a playground may be the only
    // site: two places are kept for them.
    let kept = MAX_CANDIDATES - 2;
    let head = ranked.iter().take(kept);
    let examples = ranked
        .iter()
        .skip(kept)
        .filter(|(_, d)| unlikely(d))
        .take(2);
    head.chain(examples).map(|(_, d)| d.to_string()).collect()
}
