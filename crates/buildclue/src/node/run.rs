//! What runs a project on a developer's or a tester's machine: its
//! development server and its tests.

use super::frameworks::Framework;
use super::{Package, dependency, major, output, script_words};
use crate::js::{Config, Number};
use crate::model::{Dev, TestKind, TestSuite};
use crate::path::name;
use crate::shell;
use crate::tree::Tree;
use serde_json::Value;

/// How a script or a program of the project is called.
pub struct Runner<'a> {
    pub script: &'a dyn Fn(&str) -> String,
    pub program: &'a dyn Fn(&str) -> String,
}

/// The command of a framework's development server and its usual port. No
/// command: it cannot be told without a script.
fn server(package: &Package, f: &Framework) -> (Option<String>, u64) {
    let has = |dep: &str| dependency(package.json, dep).is_some();
    let (command, port) = match f.id {
        "analog" | "sveltekit" | "tanstack-start" | "vite" => ("vite dev", 5173),
        "angular" => ("ng serve", 4200),
        "astro" => ("astro dev", 4321),
        "create-react-app" => ("react-scripts start", 3000),
        "docusaurus" => ("docusaurus start", 3000),
        "eleventy" => ("eleventy --serve", 8080),
        "ember" if has("@embroider/vite") => ("vite dev", 4200),
        "ember" => ("ember serve", 4200),
        "expo" => ("expo start --web", 8081),
        "farm" => ("farm start", 9000),
        "gatsby" => ("gatsby develop", 8000),
        "hexo" if has("hexo-server") => ("hexo server", 4000),
        "honkit" => ("honkit serve", 4000),
        "nextjs" => ("next dev", 3000),
        "nuxt" => ("nuxt dev", 3000),
        "preact-cli" => ("preact watch", 8080),
        "quasar" => ("quasar dev", 9000),
        "qwik" => ("vite --mode ssr", 5173),
        "react-router" => ("react-router dev", 5173),
        "remix" => ("remix vite:dev", 5173),
        "rsbuild" => ("rsbuild dev", 3000),
        "rspack" if has("@rspack/dev-server") => ("rspack serve", 8080),
        "rspress" => ("rspress dev", 3000),
        "slidev" => ("slidev", 3030),
        "solidstart" if major(package.json, f.dep) == Some(1) => ("vinxi dev", 3000),
        "solidstart" => ("vite dev", 3000),
        "stencil" => ("stencil build --dev --watch --serve", 3333),
        "storybook" => ("storybook dev", 6006),
        "vike" => ("vike dev", 3000),
        "vitepress" => return (Some(output::with_source(package, f, "vitepress dev")), 5173),
        "vue-cli" => ("vue-cli-service serve", 8080),
        "vuepress" => return (Some(output::with_source(package, f, "vuepress dev")), 8080),
        "waku" => ("waku dev", 3000),
        "webpack" if has("webpack-dev-server") => ("webpack serve", 8080),
        "parcel" => return (None, 1234),
        _ => return (None, 8080),
    };
    (Some(command.into()), port)
}

const NAMES: &[&str] = &[
    "dev", "start", "serve", "develop", "docs:dev", "dev:docs", "dev:web",
];

pub fn dev(
    package: &Package,
    f: Option<&Framework>,
    run: &Runner,
    base: Option<&str>,
) -> Option<Dev> {
    let scripts = &package.json["scripts"];
    let exists = |n: &&&str| scripts[**n].is_string();
    let Some(f) = f else {
        let script = NAMES.iter().find(exists)?;
        return Some(Dev {
            command: (run.script)(script),
            url: None,
        });
    };
    let (command, port) = server(package, f);
    let words = |n: &str| script_words(package.json, n, 0);
    let program = command.as_deref().unwrap_or(f.id);
    if let Some(script) = NAMES
        .iter()
        .filter(exists)
        .find(|n| serves(&words(n), program))
    {
        return Some(Dev {
            command: (run.script)(script),
            url: url(package, f, &words(script), port, base),
        });
    }
    // Its own server (`node server.js`, `wrangler dev`): the address is unknown.
    if scripts["dev"].is_string() {
        return Some(Dev {
            command: (run.script)("dev"),
            url: None,
        });
    }
    let command = command?;
    Some(Dev {
        url: url(package, f, &shell::words(&command), port, base),
        command: (run.program)(&command),
    })
}

/// The script starts the development server, not the build nor the server of
/// production (`next start`).
fn serves(words: &[String], command: &str) -> bool {
    let command = shell::words(command);
    let (bin, rest) = (&command[0], &command[1..]);
    words.iter().enumerate().any(|(i, w)| {
        if name(w) != bin {
            return false;
        }
        let arguments: Vec<&String> = words[i + 1..]
            .iter()
            .take_while(|w| !matches!(w.as_str(), "&" | "|" | ";"))
            .collect();
        let first = arguments.iter().find(|a| !a.starts_with('-'));
        match rest.first().map(String::as_str) {
            // `vite`, `vite dev`, `vite web`, `slidev talk.md`
            _ if bin == "vite" || rest.is_empty() => !first
                .is_some_and(|a| matches!(a.as_str(), "build" | "preview" | "optimize" | "export")),
            Some(_) if rest.iter().any(|r| r == "--serve") => {
                arguments.iter().any(|a| *a == "--serve")
            }
            Some(verb) => first.is_none_or(|a| *a == verb),
            None => true,
        }
    })
}

fn url(
    package: &Package,
    f: &Framework,
    words: &[String],
    usual: u64,
    base: Option<&str>,
) -> Option<String> {
    let given = shell::option(words, &["--port", "-p"]).or_else(|| {
        words
            .iter()
            .find_map(|w| w.strip_prefix("PORT=").map(str::to_string))
    });
    let port = match given {
        Some(p) => p.parse().ok()?,
        None => match configured_port(package, f) {
            Some(Number::Known(p)) => p,
            Some(Number::Unknown) => return None,
            None => usual,
        },
    };
    // Gatsby only uses its prefix in production.
    let base = base.filter(|_| f.id != "gatsby").unwrap_or("/");
    let slash = if base.ends_with('/') { "" } else { "/" };
    Some(format!("http://localhost:{port}{base}{slash}"))
}

fn configured_port(package: &Package, f: &Framework) -> Option<Number> {
    let tree: &Tree = package.tree;
    if f.id == "angular" {
        let config = tree.json(package.dir, "angular.json")?;
        let projects = config["projects"].as_object()?;
        return projects.values().find_map(|p| {
            let port = &p["architect"]["serve"]["options"]["port"];
            port.as_u64().map(Number::Known)
        });
    }
    let port = |c: &Config| {
        [["server", "port"], ["devServer", "port"]]
            .iter()
            .find_map(|keys| c.number(keys))
    };
    ["vite.config", f.config]
        .iter()
        .filter(|c| !c.is_empty())
        .filter_map(|c| tree.config(package.dir, c))
        .find_map(|c| port(&c))
}

struct Tester {
    dep: &'static str,
    id: &'static str,
    name: &'static str,
    kind: TestKind,
    /// Runs every test once.
    cli: &'static str,
    /// To run once after the install.
    setup: Option<&'static str>,
}

const fn tester(
    dep: &'static str,
    id: &'static str,
    name: &'static str,
    kind: TestKind,
    cli: &'static str,
) -> Tester {
    Tester {
        dep,
        id,
        name,
        kind,
        cli,
        setup: None,
    }
}

const TESTERS: &[Tester] = &[
    tester("vitest", "vitest", "Vitest", TestKind::Unit, "vitest run"),
    tester("jest", "jest", "Jest", TestKind::Unit, "jest"),
    tester("mocha", "mocha", "Mocha", TestKind::Unit, "mocha"),
    tester("ava", "ava", "AVA", TestKind::Unit, "ava"),
    tester(
        "@web/test-runner",
        "web-test-runner",
        "Web Test Runner",
        TestKind::Unit,
        "web-test-runner",
    ),
    Tester {
        setup: Some("playwright install"),
        ..tester(
            "@playwright/test",
            "playwright",
            "Playwright",
            TestKind::EndToEnd,
            "playwright test",
        )
    },
    tester(
        "cypress",
        "cypress",
        "Cypress",
        TestKind::EndToEnd,
        "cypress run",
    ),
    tester(
        "@wdio/cli",
        "webdriverio",
        "WebdriverIO",
        TestKind::EndToEnd,
        "wdio run",
    ),
    tester(
        "nightwatch",
        "nightwatch",
        "Nightwatch",
        TestKind::EndToEnd,
        "nightwatch",
    ),
];

/// The tests of the package in `dir`.
pub fn tests(tree: &Tree, dir: &str, json: &Value, run: &Runner) -> Vec<TestSuite> {
    let suite = |id: &str, name: &str, kind: TestKind, command: String| TestSuite {
        id: id.into(),
        name: name.into(),
        kind,
        command,
        setup_command: None,
    };
    // Angular runs Vitest or Karma itself.
    let angular = tree.json(dir, "angular.json").is_some_and(|c| {
        c["projects"]
            .as_object()
            .is_some_and(|projects| projects.values().any(|p| !p["architect"]["test"].is_null()))
    });
    let mut out: Vec<TestSuite> = Vec::new();
    if angular {
        let command = (run.program)("ng test --watch=false");
        out.push(suite("angular", "Angular tests", TestKind::Unit, command));
    }
    for t in TESTERS {
        if dependency(json, t.dep).is_none() || angular && t.kind == TestKind::Unit {
            continue;
        }
        let command = match test_script(json, t) {
            Some(script) => (run.script)(&script),
            None => (run.program)(t.cli),
        };
        out.push(TestSuite {
            setup_command: t.setup.map(run.program),
            ..suite(t.id, t.name, t.kind, command)
        });
    }
    if out.is_empty()
        && let Some(test) = json["scripts"]["test"].as_str()
        // What `npm init` writes.
        && !test.contains("no test specified")
    {
        let command = (run.script)("test");
        out.push(match test {
            t if t.contains("node") && t.contains("--test") => {
                suite("node", "Node.js tests", TestKind::Unit, command)
            }
            _ => suite("script", "Test script", TestKind::Unit, command),
        });
    }
    out
}

/// The shortest script that runs all the tests once.
fn test_script(json: &Value, t: &Tester) -> Option<String> {
    let mut cli = t.cli.split(' ');
    let (bin, verb) = (cli.next()?, cli.next());
    let once = |words: &[String]| {
        words.iter().enumerate().any(|(i, w)| {
            let next = words.get(i + 1).map(String::as_str);
            // `vitest` alone waits for changes; a folder or a file is a part of the tests.
            name(w) == bin
                && match verb {
                    Some(v) => next == Some(v),
                    None => next.is_none_or(|n| n.starts_with('-') || "&|;".contains(n)),
                }
        }) && !words.iter().any(|w| {
            let flag = w.split('=').next().unwrap_or("");
            matches!(
                flag,
                "--watch"
                    | "--watchAll"
                    | "--ui"
                    | "--headed"
                    | "--debug"
                    | "--coverage"
                    | "-u"
                    | "--update"
                    | "--updateSnapshot"
                    | "--update-snapshots"
                    | "--grep"
                    | "--project"
            )
        })
    };
    let scripts = json["scripts"].as_object()?;
    let fitting = scripts
        .iter()
        .filter(|(_, command)| command.as_str().is_some_and(|c| once(&shell::words(c))));
    fitting.map(|(n, _)| n).min_by_key(|n| n.len()).cloned()
}
