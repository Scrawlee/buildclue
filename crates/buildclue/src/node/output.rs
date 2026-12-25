//! Where the site lands, and what keeps a framework from making a static one.

use super::frameworks::Framework;
use super::{Package, dependency, major};
use crate::js::{Config, Value};
use crate::model::{Detection, Fix, WarningCode};
use crate::path::{join, tidy};
use crate::shell::{self, quote};
use crate::text;
use serde_json::Value as Json;

/// The framework's own build command.
pub fn cli(package: &Package, f: &Framework) -> String {
    match f.id {
        "solidstart" if major(package.json, f.dep) == Some(1) => "vinxi build".into(),
        // The folder that holds `.vitepress`, when it is not the project's.
        "vitepress" | "vuepress" => with_source(package, f, f.cli),
        "ember" if dependency(package.json, "@embroider/vite").is_some() => "vite build".into(),
        _ => f.cli.into(),
    }
}

/// A command followed by the folder of the pages.
pub fn with_source(package: &Package, f: &Framework, command: &str) -> String {
    match source(package, f) {
        s if s.is_empty() => command.into(),
        s => format!("{command} {}", quote(&s)),
    }
}

/// The settings of a framework, and the file they are in.
fn settings(package: &Package, f: &Framework) -> (Config, Option<String>) {
    let (tree, dir) = (package.tree, package.dir);
    let read = |dir: &str, stem: &str| {
        tree.config(dir, stem)
            .map(|c| (c, tree.config_file(dir, stem)))
    };
    let main = (!f.config.is_empty())
        .then(|| read(dir, f.config))
        .flatten();
    let found = match f.id {
        // Before version 3, SvelteKit's settings had a file of their own.
        "sveltekit" if major(package.json, f.dep).is_some_and(|m| m < 3) => {
            read(dir, "svelte.config")
        }
        "sveltekit"
            if !main
                .as_ref()
                .is_some_and(|(c, _)| c.get(&["adapter"]).is_some()) =>
        {
            read(dir, "svelte.config").or(main)
        }
        "eleventy" => main.or_else(|| read(dir, ".eleventy")),
        "vitepress" | "vuepress" => {
            let folder = join(&source(package, f), &format!(".{}", f.id));
            read(&join(dir, &folder), "config")
        }
        _ => main,
    };
    found.unwrap_or_default()
}

/// The output folder relative to the project (`../public` when it is next to
/// it), with warnings and the base path added to `d`.
pub fn find(package: &Package, f: &Framework, d: &mut Detection) -> Option<String> {
    let (config, file) = settings(package, f);

    warn_if_server(package, f, &config, d);
    d.base_path = base_path(package, f, &config);

    if let Some(out) = flag(package, f) {
        d.source("outputDir", join(package.dir, "package.json"));
        return Some(tidy(&out));
    }
    let key = if f.id == "vuepress" {
        &["dest"][..]
    } else {
        f.out_key
    };
    let key = if f.id == "vitepress" {
        &["outDir"][..]
    } else {
        key
    };
    if let Some(file) = file
        && !key.is_empty()
        && matches!(config.get(key), Some(Value::Str { .. }))
    {
        d.source("outputDir", file);
    } else if f.id == "angular" {
        d.source("outputDir", join(package.dir, "angular.json"));
    }
    let special = match f.id {
        "vite" => return vite(package, &config, d),
        "nextjs" if config.text(&["output"]) != Some("export") => Some("out".into()),
        "react-router" | "remix" => {
            let build = config.text(f.out_key).unwrap_or("build");
            Some(join(build, "client"))
        }
        "waku" => Some(join(config.text(f.out_key).unwrap_or("dist"), "public")),
        "tanstack-start" => {
            let nitro = package
                .tree
                .config(package.dir, "vite.config")
                .is_some_and(|c| c.calls("nitro"));
            Some(if nitro { ".output/public" } else { f.out }.into())
        }
        "angular" => return angular(package),
        "hexo" => package
            .tree
            .text(package.dir, "_config.yml")
            .and_then(|t| text::yaml(t, "public_dir"))
            .map(str::to_string),
        "vitepress" => {
            let source = source(package, f);
            // `outDir` starts from the folder of the pages.
            return match config.get(&["outDir"]) {
                Some(Value::Str { text, anchored }) => {
                    let from = if *anchored {
                        join(&source, ".vitepress")
                    } else {
                        source
                    };
                    Some(tidy(&join(&from, text)))
                }
                Some(_) => unclear(d, "outDir", &join(&source, f.out)),
                None => Some(tidy(&join(&source, f.out))),
            };
        }
        "vuepress" => match config.text(&["dest"]) {
            Some(dest) => Some(dest.to_string()),
            None => Some(join(&source(package, f), f.out)),
        },
        "expo" | "slidev" | "storybook" | "docusaurus" | "gatsby" => Some(f.out.into()),
        "esbuild" => {
            let outfile = shell::option(&package.words, &["--outfile"]);
            return outfile.map(|o| crate::path::parent(&o).to_string());
        }
        _ => None,
    };
    if let Some(out) = special {
        return Some(tidy(&out));
    }
    if f.out_key.is_empty() {
        return Some(tidy(f.out));
    }
    match config.get(f.out_key) {
        Some(Value::Str { text, .. }) => Some(tidy(text)),
        Some(_) => unclear(d, f.out_key[f.out_key.len() - 1], f.out),
        None => Some(tidy(f.out)),
    }
}

/// The setting is there but computed: the usual folder is a guess.
fn unclear(d: &mut Detection, key: &str, usual: &str) -> Option<String> {
    d.warn(
        WarningCode::OutputUnclear,
        format!(
            "The output folder ({key}) is computed by the config file: {usual} is the usual one."
        ),
    );
    Some(tidy(usual))
}

/// The output folder the build script gives on the command line.
fn flag(package: &Package, f: &Framework) -> Option<String> {
    let start = package
        .words
        .iter()
        .position(|w| crate::path::name(w) == f.bin() || f.bin().is_empty())?;
    let command: Vec<String> = package.words[start..]
        .iter()
        .take_while(|w| !matches!(w.as_str(), "&" | ";" | "|"))
        .cloned()
        .collect();
    shell::option(&command, f.out_flags)
}

/// The folder given to `vite build web`, `vitepress build docs`.
fn positional(package: &Package, bin: &str) -> Option<String> {
    let at = package
        .words
        .windows(2)
        .position(|w| crate::path::name(&w[0]) == bin && w[1] == "build")?;
    let folder = package.words.get(at + 2)?;
    let folder = folder.as_str();
    (!folder.starts_with('-')
        && !matches!(folder, "&" | ";" | "|" | "(" | ")")
        && !folder.contains(['$', '{']))
    .then(|| tidy(folder))
}

/// Where the pages of a VitePress or VuePress site are.
fn source(package: &Package, f: &Framework) -> String {
    positional(package, f.id)
        .or_else(|| {
            let config = format!("/.{}/config.", f.id);
            package
                .tree
                .under(package.dir)
                .filter_map(|p| crate::path::strip(p, package.dir))
                .find_map(|p| {
                    format!("/{p}")
                        .split_once(&config)
                        .map(|(folder, _)| folder.trim_start_matches('/').to_string())
                })
        })
        .unwrap_or_default()
}

fn vite(package: &Package, config: &Config, d: &mut Detection) -> Option<String> {
    let root = positional(package, "vite").or_else(|| match config.top("root") {
        Some(Value::Str { text, .. }) => Some(text.clone()),
        _ => None,
    });
    let root = root.unwrap_or_default();
    match config.get(&["build", "outDir"]) {
        Some(Value::Str {
            text,
            anchored: true,
        }) => Some(tidy(text)),
        // Relative to the root, not to the config file.
        Some(Value::Str { text, .. }) => Some(tidy(&join(&root, text))),
        Some(_) => unclear(d, "build.outDir", &join(&root, "dist")),
        None => Some(tidy(&join(&root, "dist"))),
    }
}

/// `outputPath` in angular.json. The application builder (Angular 17 and
/// later) puts the site in a `browser` folder.
fn angular(package: &Package) -> Option<String> {
    let config = package.tree.json(package.dir, "angular.json")?;
    let projects = config["projects"].as_object()?;
    let named = config["defaultProject"]
        .as_str()
        .and_then(|n| projects.get_key_value(n));
    let (name, project) = named
        .or_else(|| {
            projects
                .iter()
                .find(|(_, p)| p["projectType"] == "application")
        })
        .or_else(|| projects.iter().next())?;
    let tasks = ["architect", "targets"]
        .iter()
        .find_map(|k| project[*k].as_object())?;
    let build = tasks.get("build")?;
    let application = build["builder"]
        .as_str()
        .is_some_and(|b| b.ends_with(":application"));
    let browser = if application { "browser" } else { "" };
    Some(tidy(&match &build["options"]["outputPath"] {
        Json::String(p) => join(p, browser),
        Json::Object(o) => join(
            o.get("base")?.as_str()?,
            o.get("browser").and_then(Json::as_str).unwrap_or(browser),
        ),
        _ => join(&format!("dist/{name}"), browser),
    }))
}

fn base_path(package: &Package, f: &Framework, config: &Config) -> Option<String> {
    let set = match f.id {
        "vitepress" | "vuepress" => config.text(&["base"]),
        "create-react-app" => package.json["homepage"].as_str(),
        "vite" => match config.top("base") {
            Some(Value::Str { text, .. }) => Some(text.as_str()),
            _ => None,
        },
        _ if f.base_key.is_empty() => None,
        _ => config.text(f.base_key),
    }?;
    // `homepage` and some bases are whole addresses.
    let path = match set.split_once("://") {
        Some((_, rest)) => rest.find('/').map_or("", |i| &rest[i..]),
        None => set,
    };
    (path.starts_with('/') && !path.trim_matches('/').is_empty()).then(|| path.to_string())
}

/// The change that makes a framework write static files: a command to run
/// first, the config file, and the setting to have in it.
type Change = (&'static str, &'static str, &'static str);

/// Frameworks that render on a server unless told otherwise.
fn warn_if_server(package: &Package, f: &Framework, config: &Config, d: &mut Detection) {
    let (tree, dir) = (package.tree, package.dir);
    let vite = || tree.config(dir, "vite.config").unwrap_or_default();
    let has = |dep: &str| dependency(package.json, dep).is_some();
    let says = |word: &str| package.words.iter().any(|w| w.contains(word));
    let (fine, message, change): (bool, &str, Change) = match f.id {
        "astro" => (
            config.text(&["output"]) != Some("server"),
            "Astro has output: \"server\": only prerendered pages become files.",
            ("", "astro.config", "output: 'static'"),
        ),
        "sveltekit" => (
            has("@sveltejs/adapter-static") || config.mentions("@sveltejs/adapter-static"),
            "SvelteKit makes static files with @sveltejs/adapter-static.",
            if major(package.json, f.dep).is_some_and(|m| m < 3) {
                (
                    "@sveltejs/adapter-static",
                    "svelte.config",
                    "import adapter from '@sveltejs/adapter-static';\nkit: { adapter: adapter() }",
                )
            } else {
                (
                    "@sveltejs/adapter-static",
                    "vite.config",
                    "import adapter from '@sveltejs/adapter-static';\nsveltekit({ adapter: adapter() })",
                )
            },
        ),
        "nextjs" => (
            config.text(&["output"]) == Some("export") || (says("next") && says("export")),
            "Next.js runs on a server: a static export leaves out its server features.",
            ("", "next.config", "output: 'export'"),
        ),
        "react-router" => (
            config.is_false(&["ssr"]) || config.enabled(&["prerender"]),
            "React Router renders on a server: use ssr: false, or prerender.",
            ("", "react-router.config", "ssr: false"),
        ),
        "remix" => (
            config.is_false(&["ssr"]),
            "Remix renders on a server.",
            ("", "vite.config", "remix({ ssr: false })"),
        ),
        "solidstart" => {
            let set = |c: Config| {
                c.enabled(&["prerender"])
                    || c.is_false(&["ssr"])
                    || c.text(&["preset"]).is_some_and(|p| p.contains("static"))
            };
            let app = tree.config(dir, "app.config").unwrap_or_default();
            (
                set(app) || set(vite()),
                "SolidStart renders on a server: its pages must be prerendered.",
                if major(package.json, f.dep) == Some(1) {
                    ("", "app.config", "server: { preset: 'static' }")
                } else {
                    (
                        "",
                        "vite.config",
                        "nitro({ prerender: { crawlLinks: true, routes: ['/'] } })",
                    )
                },
            )
        }
        "tanstack-start" => {
            let vite = vite();
            let shell = vite.enabled(&["spa", "enabled"]) || vite.enabled(&["spa"]);
            let pages = vite.enabled(&["prerender", "enabled"])
                && vite.get(&["spa", "prerender", "enabled"]).is_none();
            if shell && !pages {
                d.warn(
                    WarningCode::NoIndex,
                    "TanStack Start in SPA mode writes _shell.html, not index.html: the host must answer every address with it.",
                );
            }
            (
                shell || pages,
                "TanStack Start renders on a server: its pages must be prerendered.",
                (
                    "",
                    "vite.config",
                    "tanstackStart({ prerender: { enabled: true } })",
                ),
            )
        }
        "analog" => {
            let vite = vite();
            (
                vite.enabled(&["analog()", "static"])
                    || vite.enabled(&["prerender"])
                    || vite.is_false(&["ssr"]),
                "Analog renders on a server.",
                ("", "vite.config", "analog({ static: true })"),
            )
        }
        "qwik" => {
            let adapter = join(dir, "adapters/static");
            let fine = tree.has_config(&adapter, "vite.config");
            if !fine {
                d.warn(
                    WarningCode::NeedsStaticConfig,
                    "Qwik City makes static files with its static adapter.",
                );
                fix(d, Some("npm run qwik add static".into()), None, None);
            }
            return;
        }
        "vike" => {
            let own = tree.config(dir, "+config").unwrap_or_default();
            let pages = tree
                .config(&join(dir, "pages"), "+config")
                .unwrap_or_default();
            let set = |c: &Config| c.enabled(&["prerender"]);
            (
                set(&own) || set(&pages) || set(&vite()),
                "Vike renders on a server.",
                ("", "pages/+config", "prerender: true"),
            )
        }
        _ => return,
    };
    if fine {
        return;
    }
    d.warn(WarningCode::NeedsStaticConfig, message);
    let (dependency, stem, code) = change;
    let file = tree
        .config_file(dir, stem)
        .unwrap_or_else(|| join(dir, &format!("{stem}.ts")));
    fix(
        d,
        (!dependency.is_empty()).then(|| package.pm.add(dependency)),
        Some(file),
        Some(code.into()),
    );
}

/// Says how to solve the last warning.
fn fix(d: &mut Detection, command: Option<String>, file: Option<String>, code: Option<String>) {
    if let Some(w) = d.warnings.last_mut() {
        w.fix = Some(Fix {
            command,
            file,
            code,
        });
    }
}
