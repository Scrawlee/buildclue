//! What goes in and what comes out.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// What the machine that will run the build offers. The default assumes
/// every tool and the Node versions in use today.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Options {
    /// Look at this folder only, instead of searching for the project.
    pub root: Option<String>,
    /// Node majors available, the preferred ones first.
    pub node_versions: Vec<u64>,
    /// Tools installed. `None`: no limit. A project that needs another one
    /// gets [`WarningCode::ToolUnavailable`].
    pub tools: Option<BTreeSet<Tool>>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            root: None,
            node_versions: vec![24, 26, 22, 20, 18],
            tools: None,
        }
    }
}

impl Options {
    pub(crate) fn has_tool(&self, tool: Tool) -> bool {
        self.tools.as_ref().is_none_or(|t| t.contains(&tool))
    }
}

/// How to build one project.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Detection {
    pub framework: Framework,
    /// Folder of the project's own files (`""`: the top).
    pub project_dir: String,
    /// Folder to run the commands in: `project_dir`, or the workspace root
    /// above it in a monorepo.
    pub root_dir: String,
    pub install_command: Option<String>,
    pub build_command: Option<String>,
    /// Where the static site lands, relative to `root_dir`. `None` with a
    /// build command: could not be told. Without one: the files are the site,
    /// in `root_dir`.
    pub output_dir: Option<String>,
    /// The site expects to be served under this path (`/docs/`), not at the
    /// root of a domain.
    pub base_path: Option<String>,
    pub package_manager: Option<PackageManager>,
    /// Node major to use, among [`Options::node_versions`].
    pub node_version: Option<u64>,
    /// What the commands need installed.
    pub tools: BTreeSet<Tool>,
    /// How to work on it, or try it, on one's own machine.
    pub dev: Option<Dev>,
    pub tests: Vec<TestSuite>,
    /// The environment variables its example file lists.
    pub env: Vec<EnvVariable>,
    /// What runs beside it, from the project's Docker Compose file.
    pub services: Vec<Service>,
    /// Redirects and rewrites, in one syntax whatever the host. The first
    /// that fits an address wins.
    pub redirects: Vec<Redirect>,
    /// Headers to add to the answers, in the same syntax.
    pub headers: Vec<HeaderRule>,
    /// The hosting file (`netlify.toml`, `vercel.json`...) some values come from.
    pub hosting_file: Option<String>,
    /// The file each value was read in, by its name in the JSON:
    /// `outputDir` → `apps/web/vite.config.ts`. A value that is not here is
    /// the usual one of the framework.
    pub sources: BTreeMap<String, String>,
    pub confidence: Confidence,
    pub warnings: Vec<Warning>,
    #[serde(skip)]
    pub(crate) score: i32,
}

impl Detection {
    pub(crate) fn new(id: &str, name: &str, dir: &str) -> Self {
        Self {
            framework: Framework {
                id: id.into(),
                name: name.into(),
            },
            project_dir: dir.into(),
            root_dir: dir.into(),
            install_command: None,
            build_command: None,
            output_dir: None,
            base_path: None,
            package_manager: None,
            node_version: None,
            tools: BTreeSet::new(),
            dev: None,
            tests: Vec::new(),
            env: Vec::new(),
            services: Vec::new(),
            redirects: Vec::new(),
            headers: Vec::new(),
            hosting_file: None,
            sources: BTreeMap::new(),
            confidence: Confidence::Low,
            warnings: Vec::new(),
            score: 0,
        }
    }

    pub(crate) fn install(mut self, command: impl Into<String>) -> Self {
        self.install_command = Some(command.into());
        self
    }

    pub(crate) fn build(mut self, command: impl Into<String>, out: impl Into<String>) -> Self {
        self.build_command = Some(command.into());
        self.output_dir = Some(out.into());
        self
    }

    pub(crate) fn tool(mut self, tool: Tool) -> Self {
        self.tools.insert(tool);
        self
    }

    pub(crate) fn score(mut self, score: i32) -> Self {
        self.score = score;
        self
    }

    pub(crate) fn warn(&mut self, code: WarningCode, message: impl Into<String>) {
        self.warnings.push(Warning {
            code,
            message: message.into(),
            fix: None,
        });
    }

    pub(crate) fn source(&mut self, field: &str, file: impl Into<String>) {
        self.sources.insert(field.into(), file.into());
    }

    /// Its development server, on `port` unless that cannot be told.
    pub(crate) fn serve(mut self, command: impl Into<String>, port: Option<u16>) -> Self {
        self.dev = Some(Dev {
            command: command.into(),
            url: port.map(|p| format!("http://localhost:{p}/")),
        });
        self
    }

    pub(crate) fn warned(mut self, code: WarningCode, message: impl Into<String>) -> Self {
        self.warn(code, message);
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Framework {
    /// Stable, for code: `vite`, `sveltekit`, `hugo`, `static`...
    pub id: String,
    /// For people: `Vite`, `SvelteKit`...
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PackageManager {
    pub name: PackageManagerName,
    /// The version the project asks for, or the major its lockfile needs.
    pub version: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PackageManagerName {
    Npm,
    Pnpm,
    Yarn,
    Bun,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum Tool {
    Node,
    Bun,
    Deno,
    Python,
    Ruby,
    Go,
    Rust,
    Hugo,
    Zola,
    Quarto,
    Flutter,
    Dotnet,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Confidence {
    /// Something is there, but how to build it is a guess.
    Low,
    /// The project is recognised, a value may need a look.
    Medium,
    /// The framework, the commands and the output folder are all known.
    High,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Warning {
    pub code: WarningCode,
    /// In English, for the person who owns the project.
    pub message: String,
    pub fix: Option<Fix>,
}

/// What to change in a project to solve a warning.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Fix {
    /// A command to run first.
    pub command: Option<String>,
    /// The file to change, which may not exist yet.
    pub file: Option<String>,
    /// What to have in that file: the setting, not the whole file.
    pub code: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Dev {
    /// Starts the development server, from `root_dir`, once installed.
    pub command: String,
    /// Where it answers. `None`: could not be told.
    pub url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TestSuite {
    /// Stable, for code: `vitest`, `playwright`...
    pub id: String,
    /// For people: `Vitest`, `Playwright`...
    pub name: String,
    pub kind: TestKind,
    /// Runs every test once, from `root_dir`, once installed.
    pub command: String,
    /// To run once before, such as the download of Playwright's browsers.
    pub setup_command: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum TestKind {
    Unit,
    /// In a browser, on the whole site.
    EndToEnd,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvVariable {
    pub name: String,
    /// The example gives a value; without one, the variable has to be filled in.
    pub has_example: bool,
    /// The example file.
    pub file: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum WarningCode {
    /// The project renders on a server: a setting must change to get static files.
    NeedsStaticConfig,
    /// The site has no `index.html`: another file must answer every address.
    NoIndex,
    /// The output folder is set by code that cannot be read.
    OutputUnclear,
    /// Nothing tells how to build the project.
    BuildUnclear,
    /// The project must be exported from its own editor first.
    ExportFirst,
    /// The Node version the project pins is not available, or its
    /// dependencies refuse it: another one was chosen.
    NodePinIgnored,
    /// No available Node version suits the project.
    NodeUnavailable,
    /// The project needs a tool missing from [`Options::tools`].
    ToolUnavailable,
    /// Redirects or headers of the hosting file have no equivalent elsewhere:
    /// they depend on the visitor, on a pattern, or run code.
    RuleIgnored,
}

/// A database, an API... that the project expects to find running.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Service {
    pub name: String,
    /// The Docker image, such as `postgres:18`. `None`: built by the project.
    pub image: Option<String>,
    /// The port on the machine, when it has one that is known.
    pub port: Option<u16>,
    /// Starts it, from `root_dir`.
    pub command: String,
    /// The Docker Compose file.
    pub file: String,
}

/// Another answer for some addresses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Redirect {
    /// `/old/*`, `/blog/:slug`: `*` is the whole end of the address, `/`
    /// included, and `:name` one part of it.
    pub from: String,
    /// `/new/:splat`, where `:splat` is what `*` was, or another site.
    pub to: String,
    /// 200 shows `to` without changing the address (a rewrite), 3xx sends there.
    pub status: u16,
    /// Even where the site has a file. Otherwise, the file wins.
    pub force: bool,
}

/// Headers of the answers for some addresses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HeaderRule {
    /// `/assets/*`, `/*.js`: `*` is any text, `/` included.
    pub path: String,
    pub values: BTreeMap<String, String>,
}
