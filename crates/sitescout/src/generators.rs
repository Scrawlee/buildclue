//! Sites made without Node: Hugo, Jekyll, Python, Rust and others.

use crate::model::{Detection, Dev, Tool, WarningCode};
use crate::path::{join, normalize, parent};
use crate::shell::quote;
use crate::text;
use crate::tree::Tree;
use serde_json::Value;

const VENV: &str = "python3 -m venv .venv && . .venv/bin/activate";

/// The site generator whose config is in `dir`.
pub fn detect(tree: &Tree, dir: &str) -> Option<Detection> {
    [
        jupyter_book,
        quarto,
        zola,
        hugo,
        jekyll,
        zensical,
        mkdocs,
        pelican,
        sphinx,
        mdbook,
        trunk,
        dioxus,
        lume,
        blazor,
    ]
    .iter()
    .find_map(|find| find(tree, dir))
}

/// A config's folder, when it stays inside the project.
fn folder(set: Option<&str>, usual: &str) -> String {
    set.and_then(normalize)
        .filter(|f| !f.is_empty())
        .unwrap_or_else(|| usual.into())
}

/// Hugo's config: TOML, YAML or JSON.
fn settings(file: &str, contents: &str) -> impl Fn(&str) -> Option<String> {
    let parsed = match file.rsplit('.').next() {
        Some("toml") => text::toml(contents),
        Some("json") => text::json(contents),
        _ => None,
    };
    let yaml = parsed.is_none().then(|| contents.to_string());
    move |key: &str| {
        // Hugo ignores the case of its keys.
        if let Some(Value::Object(o)) = &parsed {
            return o
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(key))
                .map(|(_, v)| v.as_str().map_or_else(|| v.to_string(), str::to_string));
        }
        yaml.as_ref()?.lines().find_map(|l| {
            let (k, _) = l.split_once(':')?;
            k.eq_ignore_ascii_case(key)
                .then(|| text::yaml(l, k).unwrap_or("").to_string())
        })
    }
}

fn hugo(tree: &Tree, dir: &str) -> Option<Detection> {
    let (file, contents) = tree.first(
        dir,
        &[
            "hugo.toml",
            "hugo.yaml",
            "hugo.yml",
            "hugo.json",
            "config/_default/hugo.toml",
            "config/_default/hugo.yaml",
            "config/_default/config.toml",
            "config/_default/config.yaml",
            "config.toml",
            "config.yaml",
            "config.yml",
        ],
    )?;
    let get = settings(file, contents);
    // Before 0.110, Hugo's config had a name anything can have.
    let own = file.contains("hugo.") || file.contains("_default");
    let hugo_keys = ["baseURL", "languageCode", "theme", "params", "publishDir"];
    if !own && !hugo_keys.iter().any(|k| get(k).is_some()) {
        return None;
    }
    let mut d = Detection::new("hugo", "Hugo", dir)
        .build(
            "hugo --gc --minify",
            folder(get("publishDir").as_deref(), "public"),
        )
        .tool(Tool::Hugo)
        .serve("hugo server", Some(1313));
    // Themes fetched as modules.
    if tree.has(dir, "go.mod") {
        d.tools.insert(Tool::Go);
    }
    if let Some(base) = get("baseURL")
        && let Some((_, rest)) = base.split_once("://")
        && let Some((_, path)) = rest.split_once('/')
        && !path.trim_matches('/').is_empty()
    {
        d.base_path = Some(format!("/{path}"));
        d.dev = d.dev.map(|dev| Dev {
            url: Some(format!("http://localhost:1313/{}/", path.trim_matches('/'))),
            ..dev
        });
    }
    Some(d.score(90))
}

fn zola(tree: &Tree, dir: &str) -> Option<Detection> {
    let config = text::toml(tree.text(dir, "config.toml")?)?;
    // `base_url` is Zola's only required setting; Hugo writes `baseURL`.
    config["base_url"].as_str()?;
    Some(
        Detection::new("zola", "Zola", dir)
            .build(
                "zola build",
                folder(config["output_dir"].as_str(), "public"),
            )
            .tool(Tool::Zola)
            .serve("zola serve", Some(1111))
            .score(90),
    )
}

fn jekyll(tree: &Tree, dir: &str) -> Option<Detection> {
    let (_, config) = tree.first(dir, &["_config.yml", "_config.yaml"])?;
    // Hexo's config has the same name.
    if text::yaml(config, "public_dir").is_some() {
        return None;
    }
    let gemfile = tree.has(dir, "Gemfile");
    let gems = tree.text(dir, "Gemfile").unwrap_or("jekyll");
    if !gems.contains("jekyll") && !gems.contains("github-pages") {
        return None;
    }
    let out = folder(text::yaml(config, "destination"), "_site");
    let d = Detection::new("jekyll", "Jekyll", dir).tool(Tool::Ruby);
    let mut d = if gemfile {
        d.install("bundle install")
            .build("bundle exec jekyll build", out)
            .serve("bundle exec jekyll serve", Some(4000))
    } else {
        // GitHub Pages sites often have no Gemfile: the plugins GitHub adds
        // on its own come with this gem.
        d.install("gem install github-pages")
            .build("jekyll build", out)
            .serve("jekyll serve", Some(4000))
    };
    d.base_path = text::yaml(config, "baseurl")
        .filter(|b| !b.trim_matches('/').is_empty())
        .map(|b| format!("/{}", b.trim_start_matches('/')));
    Some(d.score(90))
}

/// Installs a Python project's requirements, or `packages` without any.
fn pip(tree: &Tree, dir: &str, packages: &str) -> String {
    let files = [
        "requirements.txt",
        "docs/requirements.txt",
        "requirements/docs.txt",
    ];
    let requirements = read_the_docs(tree, dir, "requirements").or_else(|| {
        files
            .iter()
            .find(|f| tree.has(dir, f))
            .map(|f| f.to_string())
    });
    match requirements {
        Some(r) => {
            // The requirements of the project's code may not name the generator.
            let known = tree.text(dir, &r).is_none_or(|t| {
                let first = packages.split(' ').next().unwrap_or("");
                t.to_ascii_lowercase().contains(first)
            });
            let more = if known {
                String::new()
            } else {
                format!(" {packages}")
            };
            format!("{VENV} && pip install -r {}{more}", quote(&r))
        }
        None => format!("{VENV} && pip install {packages}"),
    }
}

fn in_venv(command: &str) -> String {
    format!(". .venv/bin/activate && {command}")
}

/// A path .readthedocs.yaml gives.
fn read_the_docs(tree: &Tree, dir: &str, key: &str) -> Option<String> {
    let (_, t) = tree.first(dir, &[".readthedocs.yaml", ".readthedocs.yml"])?;
    normalize(text::yaml_anywhere(t, key)?)
}

fn mkdocs(tree: &Tree, dir: &str) -> Option<Detection> {
    let (_, config) = tree.first(dir, &["mkdocs.yml", "mkdocs.yaml"])?;
    let theme = text::yaml_anywhere(config, "name").or_else(|| text::yaml(config, "theme"));
    let material =
        theme == Some("material") || config.lines().any(|l| l.trim() == "name: material");
    let packages = if material {
        "mkdocs mkdocs-material"
    } else {
        "mkdocs"
    };
    Some(
        Detection::new("mkdocs", "MkDocs", dir)
            .install(pip(tree, dir, packages))
            .build(
                in_venv("mkdocs build"),
                folder(text::yaml(config, "site_dir"), "site"),
            )
            .serve(in_venv("mkdocs serve"), Some(8000))
            .tool(Tool::Python)
            .score(90),
    )
}

/// By the authors of Material for MkDocs.
fn zensical(tree: &Tree, dir: &str) -> Option<Detection> {
    let (_, config) = tree.first(dir, &["zensical.toml"])?;
    let config = text::toml(config).unwrap_or(Value::Null);
    Some(
        Detection::new("zensical", "Zensical", dir)
            .install(pip(tree, dir, "zensical"))
            .build(
                in_venv("zensical build"),
                folder(config["project"]["site_dir"].as_str(), "site"),
            )
            .serve(in_venv("zensical serve"), Some(8000))
            .tool(Tool::Python)
            .score(90),
    )
}

fn pelican(tree: &Tree, dir: &str) -> Option<Detection> {
    let (config, _) = tree.first(dir, &["publishconf.py", "pelicanconf.py"])?;
    Some(
        Detection::new("pelican", "Pelican", dir)
            .install(pip(tree, dir, "pelican markdown"))
            .build(
                in_venv(&format!("pelican content -o output -s {config}")),
                "output",
            )
            .serve(in_venv("pelican content -lr"), Some(8000))
            .tool(Tool::Python)
            .score(90),
    )
}

fn sphinx(tree: &Tree, dir: &str) -> Option<Detection> {
    let told = read_the_docs(tree, dir, "configuration").filter(|c| c.ends_with("conf.py"));
    let usual = [
        "conf.py",
        "docs/conf.py",
        "docs/source/conf.py",
        "source/conf.py",
    ];
    let config = told.filter(|c| tree.has(dir, c)).or_else(|| {
        usual
            .iter()
            .find(|c| {
                tree.text(dir, c)
                    .is_some_and(|t| t.contains("extensions") || t.contains("project"))
            })
            .map(|c| c.to_string())
    })?;
    let source = match parent(&config) {
        "" => ".",
        s => s,
    };
    Some(
        Detection::new("sphinx", "Sphinx", dir)
            .install(pip(tree, dir, "sphinx"))
            .build(
                in_venv(&format!(
                    "sphinx-build -b html {} _build/html",
                    quote(source)
                )),
                "_build/html",
            )
            .tool(Tool::Python)
            .score(90),
    )
}

/// Version 1 has `_toc.yml` next to `_config.yml`, version 2 is MyST.
fn jupyter_book(tree: &Tree, dir: &str) -> Option<Detection> {
    let command = if tree.has(dir, "myst.yml") {
        "jupyter-book build --html"
    } else if tree
        .text(dir, "_toc.yml")
        .is_some_and(|t| text::yaml(t, "format").is_some_and(|f| f.starts_with("jb-")))
    {
        "jupyter-book build ."
    } else {
        return None;
    };
    let mut d = Detection::new("jupyter-book", "Jupyter Book", dir);
    let packages = if command.ends_with('.') {
        "'jupyter-book<2'"
    } else {
        // MyST runs on Node.
        d.tools.insert(Tool::Node);
        "jupyter-book"
    };
    Some(
        d.install(pip(tree, dir, packages))
            .build(in_venv(command), "_build/html")
            .tool(Tool::Python)
            .score(92),
    )
}

fn quarto(tree: &Tree, dir: &str) -> Option<Detection> {
    let config = tree.text(dir, "_quarto.yml")?;
    let usual = match text::yaml_anywhere(config, "type") {
        Some("website") => "_site",
        Some("book") => "_book",
        Some("manuscript") => "_manuscript",
        _ => return None,
    };
    Some(
        Detection::new("quarto", "Quarto", dir)
            .build(
                "quarto render",
                folder(text::yaml_anywhere(config, "output-dir"), usual),
            )
            .serve("quarto preview", None)
            .tool(Tool::Quarto)
            .score(90),
    )
}

fn mdbook(tree: &Tree, dir: &str) -> Option<Detection> {
    let (_, book) = tree.first(dir, &["book.toml"])?;
    let book = text::toml(book).unwrap_or(Value::Null);
    let out = folder(book["build"]["build-dir"].as_str(), "book");
    // With another renderer, each one writes to a folder of its own.
    let several = book["output"]
        .as_object()
        .is_some_and(|o| o.contains_key("html") && o.len() > 1);
    let out = if several { join(&out, "html") } else { out };
    Some(
        Detection::new("mdbook", "mdBook", dir)
            .install("cargo install mdbook --locked")
            .build("mdbook build", out)
            .serve("mdbook serve", Some(3000))
            .tool(Tool::Rust)
            .score(90),
    )
}

/// Trunk: Yew, Leptos and others in the browser.
fn trunk(tree: &Tree, dir: &str) -> Option<Detection> {
    let page = tree.text(dir, "index.html").unwrap_or("");
    if !tree.has(dir, "Trunk.toml") && !(tree.has(dir, "Cargo.toml") && page.contains("data-trunk"))
    {
        return None;
    }
    let config = tree
        .text(dir, "Trunk.toml")
        .and_then(text::toml)
        .unwrap_or(Value::Null);
    let mut d = Detection::new("trunk", "Trunk", dir)
        .install("rustup target add wasm32-unknown-unknown && cargo install trunk --locked")
        .build(
            "trunk build --release",
            folder(config["build"]["dist"].as_str(), "dist"),
        )
        .serve("trunk serve", Some(8080))
        .tool(Tool::Rust);
    d.base_path = config["build"]["public_url"]
        .as_str()
        .filter(|p| p.starts_with('/') && *p != "/")
        .map(str::to_string);
    Some(d.score(90))
}

fn dioxus(tree: &Tree, dir: &str) -> Option<Detection> {
    if !tree.has(dir, "Dioxus.toml") {
        return None;
    }
    let cargo = tree
        .text(dir, "Cargo.toml")
        .and_then(text::toml)
        .unwrap_or(Value::Null);
    let mut d = Detection::new("dioxus", "Dioxus", dir)
        .install("rustup target add wasm32-unknown-unknown && cargo install dioxus-cli --locked")
        .serve("dx serve --platform web", Some(8080))
        .tool(Tool::Rust);
    d.build_command = Some("dx bundle --platform web --release".into());
    d.output_dir = cargo["package"]["name"]
        .as_str()
        .and_then(|n| normalize(&format!("target/dx/{n}/release/web/public")));
    Some(
        d.warned(
            WarningCode::OutputUnclear,
            "The output folder depends on the version of Dioxus: check it after a first build.",
        )
        .score(90),
    )
}

fn lume(tree: &Tree, dir: &str) -> Option<Detection> {
    let (_, config) = tree.first(dir, &["deno.json", "deno.jsonc"])?;
    let config = text::json(config)?;
    config["imports"]["lume/"].as_str()?;
    config["tasks"]["build"]
        .as_str()
        .or(config["tasks"]["build"]["command"].as_str())?;
    Some(
        Detection::new("lume", "Lume", dir)
            .build("deno task build", "_site")
            .tool(Tool::Deno)
            .score(90),
    )
}

/// Blazor WebAssembly.
fn blazor(tree: &Tree, dir: &str) -> Option<Detection> {
    let (file, project) = tree.csproj(dir)?;
    if !project.contains("Microsoft.NET.Sdk.BlazorWebAssembly") {
        return None;
    }
    Some(
        Detection::new("blazor", "Blazor WebAssembly", dir)
            .build(
                format!("dotnet publish {} -c Release -o publish", quote(file)),
                "publish/wwwroot",
            )
            .serve(format!("dotnet watch --project {}", quote(file)), None)
            .tool(Tool::Dotnet)
            .score(90),
    )
}

/// The generator's site when the folder also has Node packages: they are
/// installed first, and a build script that runs the generator is preferred.
pub fn with_packages(tree: &Tree, mut g: Detection, node: Detection) -> Detection {
    let package = tree.package(&g.project_dir);
    if package["scripts"]["build"]
        .as_str()
        .is_some_and(|b| b.contains(&g.framework.id))
        && node.root_dir == g.root_dir
    {
        g.build_command = node.build_command;
    }
    if node.root_dir == g.root_dir {
        // `npm run dev` that starts the generator and the tooling together.
        if ["dev", "start"].iter().any(|s| {
            let script = package["scripts"][*s].as_str();
            script.is_some_and(|c| c.contains(&g.framework.id))
        }) {
            let url = g.dev.take().and_then(|d| d.url);
            g.dev = node.dev.map(|d| Dev { url, ..d });
        }
        g.tests = node.tests;
        g.install_command = match (node.install_command, g.install_command) {
            (Some(a), Some(b)) => Some(format!("{a} && {b}")),
            (a, b) => a.or(b),
        };
        g.package_manager = node.package_manager;
        g.node_version = node.node_version;
        g.tools.extend(node.tools);
        g.warnings.extend(node.warnings.into_iter().filter(|w| {
            !matches!(
                w.code,
                WarningCode::BuildUnclear | WarningCode::OutputUnclear
            )
        }));
    }
    g.score(95)
}

/// What is left: an app that needs its own SDK, or plain files.
pub fn plain(tree: &Tree, dir: &str) -> Option<Detection> {
    if tree
        .text(dir, "pubspec.yaml")
        .is_some_and(|t| t.contains("sdk: flutter"))
    {
        // `web/` is made by `flutter create`: without it there is no web app.
        let web = tree.has(dir, "web/index.html");
        let mut d = Detection::new("flutter", "Flutter", dir)
            .install("flutter pub get")
            .build("flutter build web --release", "build/web")
            .serve("flutter run -d chrome", None)
            .tool(Tool::Flutter);
        if !web {
            d.warn(
                WarningCode::NeedsStaticConfig,
                "This Flutter app has no web folder: add it with `flutter create --platforms web .`.",
            );
        }
        return Some(d.score(if web { 80 } else { 30 }));
    }
    if tree.has(dir, "project.godot") {
        return Some(
            Detection::new("godot", "Godot", dir)
                .warned(
                    WarningCode::ExportFirst,
                    "A Godot project is exported from its editor (Project, Export, Web): the exported folder is the site.",
                )
                .score(30),
        );
    }
    if tree.has(dir, "elm.json") && tree.has(dir, "src/Main.elm") && !tree.has(dir, "index.html") {
        return Some(
            Detection::new("elm", "Elm", dir)
                .install("npm install --no-save elm")
                .build(
                    "npx elm make src/Main.elm --optimize --output=dist/index.html",
                    "dist",
                )
                .tool(Tool::Node)
                .score(60),
        );
    }
    if tree.has(dir, "index.html") {
        return Some(static_files(tree, dir).score(50));
    }
    if tree.has(dir, "go.mod") {
        return Some(
            Detection::new("go", "Go", dir)
                .tool(Tool::Go)
                .warned(
                    WarningCode::BuildUnclear,
                    "Nothing tells how to build this Go project for the browser.",
                )
                .score(20),
        );
    }
    None
}

/// Files to serve as they are. The exports of game engines get their name.
fn static_files(tree: &Tree, dir: &str) -> Detection {
    let any = |test: &dyn Fn(&str) -> bool| tree.under(dir).any(test);
    let (id, name) = if any(&|p| p.contains(".loader.js") && p.contains("Build/")) {
        ("unity", "Unity (web export)")
    } else if any(&|p| p.ends_with(".pck")) && any(&|p| p.contains(".wasm")) {
        ("godot-export", "Godot (web export)")
    } else {
        ("static", "Static files")
    };
    Detection::new(id, name, dir)
}
