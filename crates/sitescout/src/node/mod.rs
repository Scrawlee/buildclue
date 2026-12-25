//! Projects with a package.json.

mod frameworks;
mod output;
mod package_manager;
mod run;
pub mod version;

use crate::model::{Detection, Dev, Options, PackageManagerName, TestKind, Tool, WarningCode};
use crate::path::{ancestors, glob, join, normalize, strip};
use crate::rank::has_site_config;
use crate::shell::{self, quote};
use crate::text;
use crate::tree::Tree;
use frameworks::{ENGINES, FRAMEWORKS, Framework};
use package_manager::Pm;
use run::Runner;
use serde_json::Value;

/// Tools that only bundle: next to the config of a site generator, the
/// generator makes the site.
pub fn is_bundler(id: &str) -> bool {
    matches!(
        id,
        "node"
            | "esbuild"
            | "webpack"
            | "parcel"
            | "vite"
            | "rsbuild"
            | "rspack"
            | "farm"
            | "storybook"
    )
}

fn dependency<'a>(package: &'a Value, name: &str) -> Option<&'a str> {
    // Not `peerDependencies`: a library names there what its users run.
    ["dependencies", "devDependencies"]
        .iter()
        .find_map(|k| package[*k][name].as_str())
}

/// The major of a dependency's range (`^5.2.0` → 5).
fn major(package: &Value, name: &str) -> Option<u64> {
    let range = dependency(package, name)?;
    let digits = range.trim_start_matches(|c: char| !c.is_ascii_digit());
    let end = digits
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(digits.len());
    digits[..end].parse().ok()
}

/// The folders a workspace root says its members are in.
fn workspace_globs(tree: &Tree, dir: &str) -> Option<Vec<String>> {
    if tree.has(dir, "pnpm-workspace.yaml") {
        let t = tree.text(dir, "pnpm-workspace.yaml").unwrap_or("");
        let globs = text::yaml_list(t, "packages");
        // Without `packages`, the file only holds settings.
        return (!globs.is_empty() || t.is_empty())
            .then(|| globs.into_iter().map(str::to_string).collect());
    }
    let package = tree.package(dir);
    let list = package["workspaces"]
        .as_array()
        .or_else(|| package["workspaces"]["packages"].as_array())?;
    Some(
        list.iter()
            .filter_map(|g| g.as_str().map(str::to_string))
            .collect(),
    )
}

/// The workspace root `dir` is a member of.
fn workspace_root(tree: &Tree, dir: &str) -> Option<String> {
    ancestors(dir)
        .find(|up| {
            let Some(rel) = strip(dir, up) else {
                return false;
            };
            workspace_globs(tree, up).is_some_and(|globs| {
                let (not, yes): (Vec<&String>, Vec<&String>) =
                    globs.iter().partition(|g| g.starts_with('!'));
                (yes.is_empty() && not.is_empty() || yes.iter().any(|g| glob(g, rel)))
                    && !not.iter().any(|g| glob(&g[1..], rel))
            })
        })
        .map(str::to_string)
}

/// What a detection knows about the package it looks at.
struct Package<'a> {
    tree: &'a Tree,
    dir: &'a str,
    json: &'a Value,
    pm: &'a Pm,
    /// The words of the build script, with those of the scripts it runs.
    words: Vec<String>,
}

pub fn detect(tree: &Tree, dir: &str, options: &Options) -> Option<Detection> {
    if !tree.has(dir, "package.json") {
        return nx_app(tree, dir, options);
    }
    let json = tree.package(dir);
    let own_page = tree.has(dir, "index.html") || has_site_config(tree, dir);
    // A workspace root often has the framework for its tooling: it is the
    // site only with a config or a page of its own.
    if workspace_globs(tree, dir).is_some() && !own_page {
        return None;
    }
    let workspace = workspace_root(tree, dir);
    let framework = FRAMEWORKS
        .iter()
        .find(|f| dependency(&json, f.dep).is_some());
    let bun = options.has_tool(Tool::Bun);
    let homes: Vec<&str> = std::iter::once(dir).chain(workspace.as_deref()).collect();
    let pm = Pm::detect(tree, &homes, bun);

    let script = build_script(&json, framework);
    let words = script
        .as_deref()
        .map(|s| script_words(&json, s, 0))
        .unwrap_or_default();
    let package = Package {
        tree,
        dir,
        json: &json,
        pm: &pm,
        words,
    };

    let mut d = match framework {
        Some(f) => Detection::new(f.id, f.name, dir),
        None => Detection::new("node", "Node.js", dir),
    };
    let output = framework.and_then(|f| output::find(&package, f, &mut d));

    let build = match (&script, &workspace) {
        (Some(s), None) => Some(pm.run(s)),
        (Some(s), Some(root)) => Some(member_script(tree, root, dir, &json, &pm, s)),
        (None, _) => framework
            .filter(|f| !f.cli.is_empty())
            .map(|f| pm.exec(&output::cli(&package, f))),
    };
    d.build_command = build;
    if script.is_some() {
        d.source("buildCommand", join(dir, "package.json"));
    }
    // Written next to the project (`../backend/public`): the commands run
    // from the top, which holds both.
    let outside = workspace.is_none() && output.as_ref().is_some_and(|o| o.starts_with(".."));
    d.output_dir = output;
    if let Some(root) = &workspace {
        let rel = strip(dir, root).unwrap_or(dir);
        if script.is_none() {
            d.build_command = d.build_command.map(|b| format!("cd {} && {b}", quote(rel)));
        }
        d.output_dir = d.output_dir.and_then(|o| normalize(&join(rel, &o)));
        d.root_dir = root.clone();
    }

    let node = node_version(tree, dir, &json, &homes, options, &mut d);
    d.install_command = Some(pm.install(node));
    if let Some(file) = &pm.lockfile {
        d.source("installCommand", file);
    }
    if outside {
        let there = |command: String| format!("cd {} && {command}", quote(dir));
        d.output_dir = d.output_dir.and_then(|o| normalize(&join(dir, &o)));
        if d.output_dir.is_some() {
            d.install_command = d.install_command.map(there);
            d.build_command = d.build_command.map(there);
            d.root_dir = String::new();
        }
    }
    // From `root_dir`, whatever it ended up being.
    let below = strip(dir, &d.root_dir).unwrap_or("");
    let there = |command: String| match below {
        "" => command,
        _ => format!("cd {} && {command}", quote(below)),
    };
    let runner = Runner {
        script: &|s| there(pm.run(s)),
        program: &|c| there(pm.exec(c)),
    };
    d.dev = run::dev(&package, framework, &runner, d.base_path.as_deref());
    d.tests = run::tests(tree, dir, &json, &runner);
    if let Some(root) = &workspace {
        // The end-to-end tests of a repository are often at its top.
        let runner = Runner {
            script: &|s| pm.run(s),
            program: &|c| pm.exec(c),
        };
        let own: Vec<String> = d.tests.iter().map(|t| t.id.clone()).collect();
        let shared = run::tests(tree, root, &tree.package(root), &runner);
        let more = shared
            .into_iter()
            .filter(|t| t.kind == TestKind::EndToEnd && !own.contains(&t.id));
        d.tests.extend(more);
    }
    d.package_manager = Some(pm.describe());
    d.tools.insert(Tool::Node);
    if pm.name == PackageManagerName::Bun {
        d.tools.insert(Tool::Bun);
    } else if !bun
        && homes
            .iter()
            .any(|h| tree.has_any(h, &["bun.lock", "bun.lockb"]))
    {
        d.warn(
            WarningCode::ToolUnavailable,
            "Bun is not available here: npm installs from package.json, without the versions bun.lock holds.",
        );
    }
    if framework.is_none() && tree.has(dir, "index.html") {
        // Without a build, package.json only holds tooling.
        script.as_ref()?;
        // The build prepares files for the page (`tsc`, `sass`...).
        d.output_dir = strip(dir, &d.root_dir).map(str::to_string);
    }
    if d.build_command.is_none() {
        d.warn(
            WarningCode::BuildUnclear,
            "package.json has no build script, and no known framework.",
        );
    } else if d.output_dir.is_none()
        && !d
            .warnings
            .iter()
            .any(|w| w.code == WarningCode::OutputUnclear)
    {
        d.warn(
            WarningCode::OutputUnclear,
            "Nothing tells which folder the build writes the site to.",
        );
    }

    let mut score = match (framework, &d.build_command) {
        (Some(_), Some(_)) => 100,
        (Some(_), None) => 80,
        (None, Some(_)) => 60,
        (None, None) => 20,
    };
    // A package published for other developers, with no page of its own.
    let library = ["main", "module", "exports", "types", "bin"]
        .iter()
        .any(|k| !json[*k].is_null());
    if library && !own_page && is_bundler(&d.framework.id) {
        score -= 70;
    }
    // A server or a tool, with nothing for a browser.
    if framework.is_none() && !own_page {
        score -= 20;
    }
    Some(d.score(score))
}

/// The script that makes the static site.
fn build_script(json: &Value, framework: Option<&Framework>) -> Option<String> {
    let scripts = json["scripts"].as_object()?;
    let first = |names: &[&str]| {
        names
            .iter()
            .find(|n| scripts.get(**n).is_some_and(Value::is_string))
            .map(|n| n.to_string())
    };
    let usual = [
        "build",
        "build:prod",
        "build:production",
        "generate",
        "export",
    ];
    let Some(f) = framework.filter(|f| !f.cli.is_empty()) else {
        return first(&usual);
    };
    // The verb after the program: `astro build`, `nuxt generate`, `ng build`.
    let verb = f.cli.split(' ').nth(1).filter(|v| !v.starts_with('-'));
    let builds = |name: &str, depth: usize| {
        let words = script_words(json, name, depth);
        words.iter().enumerate().any(|(i, w)| {
            crate::path::name(w) == f.bin()
                && verb.is_none_or(|v| {
                    let end = (i + 6).min(words.len());
                    words[i + 1..end].iter().any(|w| w == v)
                })
        })
    };
    let preferred = [
        "build",
        "docs:build",
        "build:docs",
        "build:web",
        "build:prod",
        "generate",
    ];
    // `build` when it ends up calling the framework, else another script
    // that does, else `build` anyway (it may call a file of the project),
    // except for Nuxt, whose `build` makes a server.
    first(&preferred)
        .filter(|n| builds(n, 0))
        .or_else(|| {
            preferred
                .iter()
                .map(|n| n.to_string())
                .find(|n| builds(n, 0))
        })
        .or_else(|| scripts.keys().find(|n| builds(n, MAX_NESTING)).cloned())
        .or_else(|| (f.id != "nuxt").then(|| first(&usual)).flatten())
}

/// Scripts followed from one to the next.
const MAX_NESTING: usize = 3;

/// The words of a script, and those of the scripts it runs.
fn script_words(json: &Value, name: &str, depth: usize) -> Vec<String> {
    let scripts = &json["scripts"];
    let words = shell::words(scripts[name].as_str().unwrap_or(""));
    if depth >= MAX_NESTING {
        return words;
    }
    let runs = words.iter().any(|w| {
        matches!(
            w.as_str(),
            "run"
                | "yarn"
                | "pnpm"
                | "run-s"
                | "run-p"
                | "npm-run-all"
                | "npm-run-all2"
                | "concurrently"
        )
    });
    let mut out = words.clone();
    if runs {
        for w in &words {
            // `run-p "build-only {@}"`, `concurrently "npm:build:*"`
            let called = w.split(' ').next().unwrap_or("").trim_start_matches("npm:");
            if called != name && scripts[called].is_string() {
                out.push(";".into());
                out.extend(script_words(json, called, depth + 1));
            }
        }
    }
    out
}

/// Runs the script of a member from its workspace root, with what it
/// depends on built first when a tool of the repository does that.
fn member_script(
    tree: &Tree,
    root: &str,
    dir: &str,
    json: &Value,
    pm: &Pm,
    script: &str,
) -> String {
    let rel = strip(dir, root).unwrap_or(dir);
    if let Some(name) = json["name"].as_str()
        && let Some(turbo) = tree.json(root, "turbo.json")
    {
        let knows = |tasks: &Value| {
            !tasks[script].is_null() || !tasks[format!("{name}#{script}")].is_null()
        };
        if knows(&turbo["tasks"]) || knows(&turbo["pipeline"]) {
            let filter = quote(name).into_owned();
            return pm.exec(&format!("turbo run {} --filter={filter}", quote(script)));
        }
    }
    pm.run_member(rel, json, script)
}

/// An app of an Nx repository that has a project.json instead of a
/// package.json: the dependencies are at the top.
fn nx_app(tree: &Tree, dir: &str, options: &Options) -> Option<Detection> {
    let project = tree.json(dir, "project.json")?;
    let root = ancestors(dir).find(|up| tree.has(up, "nx.json"))?;
    let json = tree.package(root);
    let target = &project["targets"]["build"];
    let executor = target["executor"].as_str().unwrap_or("");
    let framework = FRAMEWORKS.iter().find(|f| {
        let config = !f.config.is_empty() && tree.has_config(dir, f.config);
        let runs = match f.id {
            "angular" => executor.contains("angular"),
            _ => config,
        };
        runs && dependency(&json, f.dep).is_some()
    })?;
    if project["projectType"] == "library" {
        return None;
    }
    let name = project["name"]
        .as_str()
        .unwrap_or_else(|| crate::path::name(dir));
    let pm = Pm::detect(tree, &[root], options.has_tool(Tool::Bun));
    let rel = strip(dir, root)?;
    let mut d = Detection::new(framework.id, framework.name, dir);
    let package = Package {
        tree,
        dir,
        json: &json,
        pm: &pm,
        words: Vec::new(),
    };
    let set = target["options"]["outputPath"]
        .as_str()
        .or_else(|| target["options"]["outputPath"]["base"].as_str())
        .map(|p| {
            let p = p
                .replace("{workspaceRoot}/", "")
                .replace("{projectRoot}", rel);
            let browser = framework.id == "angular" && executor.ends_with(":application");
            if browser { join(&p, "browser") } else { p }
        });
    d.output_dir = match set {
        Some(p) => normalize(&p),
        None => {
            // Nx configs write `outDir: "../../dist/apps/web"`.
            let config = tree.config(dir, framework.config);
            let own = config
                .as_ref()
                .and_then(|c| c.text(framework.out_key))
                .unwrap_or(framework.out);
            normalize(&join(rel, own))
        }
    };
    output::find(&package, framework, &mut d);
    d.root_dir = root.to_string();
    d.build_command = Some(pm.exec(&format!("nx build {}", quote(name))));
    let node = node_version(tree, root, &json, &[root], options, &mut d);
    d.dev = Some(Dev {
        command: pm.exec(&format!("nx serve {}", quote(name))),
        url: None,
    });
    d.install_command = Some(pm.install(node));
    d.package_manager = Some(pm.describe());
    d.tools.insert(Tool::Node);
    if pm.name == PackageManagerName::Bun {
        d.tools.insert(Tool::Bun);
    }
    Some(d.score(100))
}

/// Every pin and requirement around the project, put together.
fn node_version(
    tree: &Tree,
    dir: &str,
    json: &Value,
    homes: &[&str],
    options: &Options,
    d: &mut Detection,
) -> Option<u64> {
    let pins: Vec<(String, String)> = std::iter::once(dir)
        .chain(ancestors(dir))
        .flat_map(|d| version::pins(tree, d))
        .collect();
    let mut engines: Vec<String> = Vec::new();
    for home in homes {
        engines.extend(version::engines(&tree.package(home)));
        engines.extend(version::lock_engines(tree, home));
    }
    let known = ENGINES
        .iter()
        .filter(|(dep, m, _)| major(json, dep) == Some(*m));
    engines.extend(known.map(|(_, _, range)| range.to_string()));
    let pin = pins.first();
    let (node, warning) = version::choose(
        pin.map(|(v, _)| v.as_str()),
        &engines,
        &options.node_versions,
    );
    d.node_version = node;
    match (warning, pin) {
        (Some((code, message)), _) => d.warn(code, message),
        (None, Some((_, file))) => d.source("nodeVersion", file),
        _ => {}
    }
    node
}
