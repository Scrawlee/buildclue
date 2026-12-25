//! Hosting files a repository may carry. They say how the site is really
//! built, so what they give wins over what the framework usually does.

use crate::detect::local;
use crate::model::{Detection, Options, Tool};
use crate::node::version;
use crate::path::{ancestors, join, normalize, strip};
use crate::shell;
use crate::text;
use crate::tree::Tree;
use serde_json::Value;

#[derive(Default)]
struct Hosting {
    file: String,
    install: Option<String>,
    build: Option<String>,
    output: Option<String>,
    /// Folder the commands run in.
    base: Option<String>,
    node: Option<String>,
}

pub fn detect(tree: &Tree, dir: &str, options: &Options) -> Option<Detection> {
    let host = [netlify, vercel, wrangler, firebase, github_pages]
        .iter()
        .find_map(|read| read(tree, dir).filter(Hosting::is_useful))?;
    let root = match &host.base {
        Some(b) => join(dir, b),
        None => dir.to_string(),
    };
    let inner = local(tree, &root, options);
    let known = inner.is_some();
    let mut d = inner.unwrap_or_else(|| Detection::new("custom", "Custom build", &root));
    // Its commands and folders are relative to `root`, which may be below the
    // folder the project is built from.
    let below = strip(&root, &d.root_dir).unwrap_or("").to_string();
    let there = |command: String| match below.as_str() {
        "" => command,
        dir => format!("cd {} && {command}", shell::quote(dir)),
    };
    // A workflow is at the top, whatever the project.
    let file = normalize(&join(dir, &host.file)).unwrap_or(host.file);
    if let Some(output) = host.output {
        d.output_dir = Some(join(&below, &output));
        d.source("outputDir", &file);
    }
    if let Some(install) = host.install {
        d.install_command = Some(there(install));
        d.source("installCommand", &file);
    }
    if let Some(build) = host.build {
        tools(&build, &mut d);
        d.build_command = Some(there(build));
        d.source("buildCommand", &file);
    }
    if let Some(install) = d.install_command.clone() {
        tools(&install, &mut d);
    }
    // The site was written for that output: a warning about the usual one
    // no longer holds.
    if d.output_dir.is_some() {
        d.warnings
            .retain(|w| w.code != crate::WarningCode::OutputUnclear);
    }
    if let Some(pin) = host.node
        && let Some(v) = version::choose(Some(&pin), &[], &options.node_versions).0
    {
        d.node_version = Some(v);
        d.source("nodeVersion", &file);
    }
    d.hosting_file = Some(file);
    let score = if known { 120 } else { 90 };
    Some(d.score(score))
}

impl Hosting {
    fn is_useful(&self) -> bool {
        self.build.is_some() || self.output.is_some()
    }
}

/// A folder inside the project; not a server's own output, which only that
/// host understands.
fn folder(raw: Option<&str>) -> Option<String> {
    let path = normalize(raw?.trim())?;
    let first = path.split('/').next().unwrap_or("");
    let private = [
        ".next",
        ".svelte-kit",
        ".vercel",
        ".netlify",
        ".open-next",
        ".amplify-hosting",
    ];
    (!private.contains(&first)).then_some(path)
}

fn command(raw: &Value) -> Option<String> {
    let c = raw.as_str()?.trim();
    // Vercel's empty string means "do nothing".
    (!c.is_empty()).then(|| c.to_string())
}

fn netlify(tree: &Tree, dir: &str) -> Option<Hosting> {
    let t = text::toml(tree.text(dir, "netlify.toml")?)?;
    let build = &t["build"];
    let base = folder(build["base"].as_str()).filter(|b| !b.is_empty());
    let output = folder(build["publish"].as_str()).map(|o| {
        // `publish` is relative to `base`, but many files repeat it.
        match &base {
            Some(b) => strip(&o, b)
                .filter(|r| !r.is_empty())
                .map(str::to_string)
                .unwrap_or(o),
            None => o,
        }
    });
    let node = &build["environment"]["NODE_VERSION"];
    Some(Hosting {
        file: "netlify.toml".into(),
        build: command(&build["command"]),
        output,
        base,
        node: node
            .as_str()
            .map(str::to_string)
            .or_else(|| node.as_u64().map(|n| n.to_string())),
        ..Hosting::default()
    })
}

fn vercel(tree: &Tree, dir: &str) -> Option<Hosting> {
    let v = tree.json(dir, "vercel.json")?;
    Some(Hosting {
        file: "vercel.json".into(),
        install: command(&v["installCommand"]),
        build: command(&v["buildCommand"]),
        output: folder(v["outputDirectory"].as_str()),
        ..Hosting::default()
    })
}

/// Cloudflare Pages and Workers with static assets.
fn wrangler(tree: &Tree, dir: &str) -> Option<Hosting> {
    let (file, v) = ["wrangler.jsonc", "wrangler.json"]
        .iter()
        .find_map(|f| Some((*f, tree.json(dir, f)?)))
        .or_else(|| {
            let t = text::toml(tree.text(dir, "wrangler.toml")?)?;
            Some(("wrangler.toml", t))
        })?;
    Some(Hosting {
        file: file.into(),
        build: command(&v["build"]["command"]),
        output: folder(v["pages_build_output_dir"].as_str())
            .or_else(|| folder(v["assets"]["directory"].as_str())),
        ..Hosting::default()
    })
}

fn firebase(tree: &Tree, dir: &str) -> Option<Hosting> {
    let v = tree.json(dir, "firebase.json")?;
    let hosting = &v["hosting"];
    let public = hosting["public"]
        .as_str()
        .or_else(|| hosting[0]["public"].as_str());
    Some(Hosting {
        file: "firebase.json".into(),
        output: folder(public),
        ..Hosting::default()
    })
}

/// The folder a GitHub Actions workflow deploys. Its paths start from the top
/// of the repository.
fn github_pages(tree: &Tree, dir: &str) -> Option<Hosting> {
    // The workflow says nothing about how a folder without a project is made.
    if !tree.has(dir, "package.json") && dir.is_empty() && !tree.has(dir, "index.html") {
        return None;
    }
    tree.workflows().find_map(|(file, contents)| {
        let output = normalize(&deployed(contents)?)?;
        let inside = strip(&output, dir)?;
        // The folder may belong to another project below this one.
        let owner = std::iter::once(output.as_str())
            .chain(ancestors(&output))
            .find(|d| tree.has(d, "package.json"));
        let up = ancestors(dir).count();
        (owner.is_none_or(|o| o == dir) && !inside.is_empty()).then(|| Hosting {
            file: format!("{}{file}", "../".repeat(up)),
            output: Some(inside.to_string()),
            ..Hosting::default()
        })
    })
}

/// The folder given to the usual deployment actions.
fn deployed(workflow: &str) -> Option<String> {
    let actions = [
        ("actions/upload-pages-artifact", "path"),
        ("peaceiris/actions-gh-pages", "publish_dir"),
        ("JamesIves/github-pages-deploy-action", "folder"),
    ];
    let lines: Vec<&str> = workflow.lines().collect();
    actions.iter().find_map(|(action, key)| {
        let used = |l: &&str| {
            let l = l.trim_start_matches([' ', '-']);
            l.strip_prefix("uses:")
                .is_some_and(|u| u.trim().starts_with(action))
        };
        let at = lines.iter().position(used)?;
        // The settings of a step end where the next one starts.
        let step = lines[at + 1..]
            .iter()
            .take_while(|l| !l.trim_start().starts_with("- "));
        let folder = step
            .filter_map(|l| text::yaml(l.trim_start(), key))
            .next()?;
        let folder = folder.replace("${{ github.workspace }}/", "");
        (!folder.contains('$')).then_some(folder)
    })
}

/// The tools a command line calls.
fn tools(command: &str, d: &mut Detection) {
    for word in shell::words(command) {
        let tool = match word.as_str() {
            "hugo" => Tool::Hugo,
            "zola" => Tool::Zola,
            "quarto" => Tool::Quarto,
            "flutter" => Tool::Flutter,
            "dotnet" => Tool::Dotnet,
            "deno" => Tool::Deno,
            "bun" | "bunx" => Tool::Bun,
            "npm" | "npx" | "pnpm" | "yarn" | "node" => Tool::Node,
            "jekyll" | "bundle" | "gem" => Tool::Ruby,
            "cargo" | "trunk" | "mdbook" | "rustup" => Tool::Rust,
            "go" => Tool::Go,
            "mkdocs" | "pip" | "pip3" | "python" | "python3" | "sphinx-build" | "pelican" => {
                Tool::Python
            }
            _ => continue,
        };
        d.tools.insert(tool);
    }
}
