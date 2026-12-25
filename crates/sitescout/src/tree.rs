//! The project's files: every path, and the contents of the few that matter.

use crate::js::Config;
use crate::path::{ancestors, depth, join, name, parent};
use crate::rank::{self, MAX_DEPTH};
use crate::text;
use crate::{env, rules, services};
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// Extensions of a config file written in code.
const CODE: &[&str] = &["ts", "js", "mjs", "mts", "cjs", "cts"];

/// Config files written in code, without their extension.
const CONFIGS: &[&str] = &[
    "+config",
    ".eleventy",
    "angular",
    "app.config",
    "astro.config",
    "docusaurus.config",
    "eleventy.config",
    "farm.config",
    "gatsby-config",
    "next.config",
    "nuxt.config",
    "quasar.config",
    "react-router.config",
    "remix.config",
    "rsbuild.config",
    "rspack.config",
    "rspress.config",
    "stencil.config",
    "svelte.config",
    "vite.config",
    "vue.config",
    "waku.config",
    "webpack.config",
];

/// Lockfiles: only their engines and version matter, but they are long.
const LOCKFILES: &[&str] = &[
    "package-lock.json",
    "npm-shrinkwrap.json",
    "pnpm-lock.yaml",
    "yarn.lock",
];

/// Files whose presence is enough.
const PRESENCE_ONLY: &[&str] = &[
    "bun.lock",
    "bun.lockb",
    "project.godot",
    "elm.json",
    "go.mod",
];

const FILES: &[&str] = &[
    // Node
    "package.json",
    "pnpm-workspace.yaml",
    ".yarnrc.yml",
    "turbo.json",
    "nx.json",
    "project.json",
    "lerna.json",
    ".nvmrc",
    ".node-version",
    ".tool-versions",
    "mise.toml",
    ".mise.toml",
    ".npmrc",
    "angular.json",
    "deno.json",
    "deno.jsonc",
    // Hosting
    "netlify.toml",
    "vercel.json",
    "wrangler.toml",
    "wrangler.json",
    "wrangler.jsonc",
    "firebase.json",
    // Other generators
    "hugo.toml",
    "hugo.yaml",
    "hugo.yml",
    "hugo.json",
    "config.toml",
    "config.yaml",
    "config.yml",
    "_config.yml",
    "_config.yaml",
    "_toc.yml",
    "myst.yml",
    "_quarto.yml",
    "Gemfile",
    "mkdocs.yml",
    "mkdocs.yaml",
    "zensical.toml",
    "requirements.txt",
    "requirements.in",
    "conf.py",
    ".readthedocs.yaml",
    ".readthedocs.yml",
    "pelicanconf.py",
    "publishconf.py",
    "book.toml",
    "Cargo.toml",
    "Trunk.toml",
    "Dioxus.toml",
    "pubspec.yaml",
    "index.html",
];

/// Files that matter in one place only, relative to the project.
const NESTED: &[&str] = &[
    "config/_default/hugo.toml",
    "config/_default/hugo.yaml",
    "config/_default/config.toml",
    "config/_default/config.yaml",
    "docs/conf.py",
    "docs/source/conf.py",
    "source/conf.py",
    "docs/requirements.txt",
    "requirements/docs.txt",
    "pages/+config.ts",
    "pages/+config.js",
];

/// Files that apply to the folders below them.
const INHERITED: &[&str] = &[
    "package.json",
    "pnpm-workspace.yaml",
    ".yarnrc.yml",
    "turbo.json",
    "nx.json",
    ".nvmrc",
    ".node-version",
    ".tool-versions",
    "mise.toml",
    ".mise.toml",
    ".npmrc",
    ".env.example",
    "package-lock.json",
    "npm-shrinkwrap.json",
    "pnpm-lock.yaml",
    "yarn.lock",
];

/// At most this many files are asked for.
const MAX_READS: usize = 80;

/// The part of `file` before a code extension.
fn stem(file: &str) -> Option<&str> {
    let (stem, extension) = file.rsplit_once('.')?;
    CODE.contains(&extension).then_some(stem)
}

fn in_docs_config(path: &str) -> bool {
    matches!(name(parent(path)), ".vitepress" | ".vuepress") && stem(name(path)) == Some("config")
}

/// A GitHub Actions workflow.
fn is_workflow(path: &str) -> bool {
    parent(path) == ".github/workflows" && matches!(path.rsplit('.').next(), Some("yml" | "yaml"))
}

/// A file worth reading, by its name.
fn relevant(path: &str) -> bool {
    let file = name(path);
    FILES.contains(&file)
        || env::EXAMPLES.contains(&file)
        || services::FILES.contains(&file)
        || rules::FILES.contains(&file)
        || is_workflow(path)
        || LOCKFILES.contains(&file)
        || stem(file).is_some_and(|s| CONFIGS.contains(&s))
        || file.ends_with(".csproj")
        || in_docs_config(path)
}

/// Folders of dependencies, caches and version control.
pub(crate) fn ignored(folder: &str) -> bool {
    matches!(
        folder,
        "node_modules"
            | "bower_components"
            | ".git"
            | ".venv"
            | "venv"
            | "target"
            | "__pycache__"
            | ".next"
            | ".nuxt"
            | ".output"
            | ".svelte-kit"
            | ".turbo"
            | ".cache"
            | ".angular"
            | ".astro"
            | ".vercel"
            | ".netlify"
            | ".parcel-cache"
    )
}

/// A file to read, and how much of it is useful.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileRequest {
    pub path: String,
    /// Reading only the first bytes is fine for a longer file.
    pub max_bytes: usize,
}

/// A project: a repository, an uploaded folder, an archive.
///
/// Paths are relative to its top, with `/` between folders.
#[derive(Debug, Clone, Default)]
pub struct Tree {
    paths: BTreeSet<String>,
    files: BTreeMap<String, String>,
}

impl Tree {
    pub fn new() -> Self {
        Self::default()
    }

    /// Every path, contents to be added with [`Tree::insert`].
    pub fn from_paths<P: AsRef<str>>(paths: impl IntoIterator<Item = P>) -> Self {
        let mut tree = Self::new();
        for p in paths {
            tree.insert_path(p.as_ref());
        }
        tree
    }

    /// A file that exists, contents unknown.
    pub fn insert_path(&mut self, path: &str) {
        let path = clean(path);
        if !path.is_empty() && !parent(&path).split('/').any(ignored) {
            self.paths.insert(path);
        }
    }

    /// A file and its contents (or the start of them).
    pub fn insert(&mut self, path: &str, contents: impl Into<String>) {
        self.insert_path(path);
        self.files.insert(clean(path), contents.into());
    }

    /// The files whose contents [`detect`](crate::detect) uses, the most
    /// useful first. With `root`, only what that folder needs.
    pub fn files_to_read(&self, root: Option<&str>) -> Vec<FileRequest> {
        let dirs = match root {
            Some(r) => vec![clean(r)],
            None => rank::candidates(self),
        };
        let mut out: Vec<&str> = Vec::new();
        for dir in &dirs {
            let own = self.in_dir(dir).filter(|p| relevant(p));
            let nested = NESTED.iter().filter_map(|n| self.path(&join(dir, n)));
            let docs = self
                .under(dir)
                .filter(|p| in_docs_config(p) && depth(p) <= depth(dir) + 5);
            let above = ancestors(dir)
                .flat_map(|up| {
                    INHERITED
                        .iter()
                        .chain(services::FILES)
                        .map(move |n| join(up, n))
                })
                .filter_map(|p| self.path(&p));
            let workflows = self.under(".github/workflows").filter(|p| is_workflow(p));
            let rules = rules::FOLDERS
                .iter()
                .flat_map(|f| rules::FILES.iter().map(move |n| join(dir, &join(f, n))))
                .filter_map(|p| self.path(&p));
            for p in own
                .chain(nested)
                .chain(rules)
                .chain(docs)
                .chain(above)
                .chain(workflows)
            {
                if !out.contains(&p) && !PRESENCE_ONLY.contains(&name(p)) {
                    out.push(p);
                }
            }
        }
        // Lockfiles last: they are the ones to lose when there is too much.
        out.sort_by_key(|p| LOCKFILES.contains(&name(p)));
        out.truncate(MAX_READS);
        out.into_iter()
            .map(|p| FileRequest {
                path: p.to_string(),
                max_bytes: match name(p) {
                    "yarn.lock" => 4 * 1024,
                    f if LOCKFILES.contains(&f) => 4 * 1024 * 1024,
                    _ => 128 * 1024,
                },
            })
            .collect()
    }

    /// Reads a project from the disk: every path, and the files that matter.
    /// Links are not followed.
    #[cfg(feature = "fs")]
    pub fn read_dir(dir: impl AsRef<std::path::Path>) -> std::io::Result<Self> {
        use std::io::Read;
        const MAX_PATHS: usize = 100_000;
        let dir = dir.as_ref();
        let mut tree = Self::new();
        let mut folders = vec![String::new()];
        while let Some(folder) = folders.pop() {
            let entries = match std::fs::read_dir(dir.join(&folder)) {
                Ok(e) => e,
                // The top must be readable, a folder inside may not be.
                Err(e) if folder.is_empty() => return Err(e),
                Err(_) => continue,
            };
            for entry in entries.flatten() {
                let Ok(file) = entry.file_name().into_string() else {
                    continue;
                };
                let path = join(&folder, &file);
                match entry.file_type() {
                    Ok(t) if t.is_dir() && !ignored(&file) => folders.push(path),
                    Ok(t) if t.is_file() => {
                        tree.paths.insert(path);
                    }
                    _ => {}
                }
            }
            if tree.paths.len() > MAX_PATHS {
                break;
            }
        }
        for request in tree.files_to_read(None) {
            let mut bytes = Vec::new();
            if let Ok(file) = std::fs::File::open(dir.join(&request.path))
                && file
                    .take(request.max_bytes as u64)
                    .read_to_end(&mut bytes)
                    .is_ok()
            {
                tree.files
                    .insert(request.path, String::from_utf8_lossy(&bytes).into_owned());
            }
        }
        Ok(tree)
    }

    pub(crate) fn paths(&self) -> impl Iterator<Item = &str> {
        self.paths.iter().map(String::as_str)
    }

    /// Every path inside `dir`, at any depth.
    pub(crate) fn under<'a>(&'a self, dir: &str) -> impl Iterator<Item = &'a str> + use<'a> {
        let prefix = if dir.is_empty() {
            String::new()
        } else {
            format!("{dir}/")
        };
        self.paths
            .range(prefix.clone()..)
            .map(String::as_str)
            .take_while(move |p| p.starts_with(&prefix))
    }

    fn in_dir<'a>(&'a self, dir: &str) -> impl Iterator<Item = &'a str> + use<'a> {
        let dir = dir.to_string();
        self.under(&dir).filter(move |p| parent(p) == dir)
    }

    fn path(&self, path: &str) -> Option<&str> {
        self.paths.get(path).map(String::as_str)
    }

    pub(crate) fn has(&self, dir: &str, file: &str) -> bool {
        self.paths.contains(&join(dir, file))
    }

    pub(crate) fn has_any(&self, dir: &str, files: &[&str]) -> bool {
        files.iter().any(|f| self.has(dir, f))
    }

    pub(crate) fn text(&self, dir: &str, file: &str) -> Option<&str> {
        self.files.get(&join(dir, file)).map(String::as_str)
    }

    /// The first of `files` in `dir`, with its contents (empty: not read).
    pub(crate) fn first<'a>(&'a self, dir: &str, files: &[&'a str]) -> Option<(&'a str, &'a str)> {
        let file = files.iter().find(|f| self.has(dir, f))?;
        Some((file, self.text(dir, file).unwrap_or("")))
    }

    pub(crate) fn json(&self, dir: &str, file: &str) -> Option<Value> {
        self.text(dir, file).and_then(text::json)
    }

    pub(crate) fn package(&self, dir: &str) -> Value {
        self.json(dir, "package.json").unwrap_or(Value::Null)
    }

    /// The GitHub Actions workflows, with their contents.
    pub(crate) fn workflows(&self) -> impl Iterator<Item = (&str, &str)> {
        self.under(".github/workflows")
            .filter(|p| is_workflow(p))
            .filter_map(|p| Some((p, self.files.get(p)?.as_str())))
    }

    /// The path of the config file `stem`, when there is one.
    pub(crate) fn config_file(&self, dir: &str, stem: &str) -> Option<String> {
        CODE.iter()
            .map(|e| join(dir, &format!("{stem}.{e}")))
            .find(|p| self.paths.contains(p))
    }

    /// The config file `stem` (`vite.config`), whatever its extension.
    pub(crate) fn config(&self, dir: &str, stem: &str) -> Option<Config> {
        CODE.iter()
            .find_map(|e| self.text(dir, &format!("{stem}.{e}")))
            .map(Config::parse)
    }

    pub(crate) fn has_config(&self, dir: &str, stem: &str) -> bool {
        CODE.iter().any(|e| self.has(dir, &format!("{stem}.{e}")))
    }

    pub(crate) fn csproj(&self, dir: &str) -> Option<(&str, &str)> {
        self.in_dir(dir)
            .find(|p| p.ends_with(".csproj"))
            .map(|p| (name(p), self.files.get(p).map_or("", String::as_str)))
    }

    /// The folders that hold a file, not too deep.
    pub(crate) fn dirs(&self) -> BTreeSet<&str> {
        let mut out: BTreeSet<&str> = self
            .paths()
            .map(parent)
            .filter(|d| depth(d) <= MAX_DEPTH)
            .collect();
        out.insert("");
        out
    }
}

/// `./a//b/` and `a\b` → `a/b`.
pub(crate) fn clean(path: &str) -> String {
    path.replace('\\', "/")
        .split('/')
        .filter(|s| !s.is_empty() && *s != ".")
        .collect::<Vec<_>>()
        .join("/")
}
