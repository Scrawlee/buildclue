//! Compares a machine with what a project needs to run on it.

#[cfg(feature = "fs")]
mod machine;

use crate::check::Severity;
use crate::detect::detect;
use crate::env;
use crate::model::{Detection, Fix, Options, PackageManagerName, Tool};
use crate::node::version::{self, Refusal};
use crate::path::{join, parent, strip};
use crate::tree::Tree;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// What to look at on the machine, before calling [`diagnose`]. Paths are
/// relative to the top of the project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Needs {
    /// The folder of the project the commands run in.
    pub root_dir: String,
    pub commands: Vec<VersionCommand>,
    /// Files and folders that may exist.
    pub paths: Vec<String>,
    /// Files with the values of the environment variables.
    pub env_files: Vec<String>,
    /// Ports of this machine to try.
    pub ports: Vec<u16>,
}

/// A command that prints its version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionCommand {
    /// The key in [`Machine::versions`]. When two commands have the same, the
    /// first that exists counts.
    pub name: String,
    pub program: String,
    pub args: Vec<String>,
    /// To run in [`Needs::root_dir`], where version managers read which one
    /// the project wants. The others run anywhere else: there, they would
    /// download the version of the project, or run a file of it.
    pub in_project: bool,
}

/// What was found on the machine.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Machine {
    /// What each command of [`Needs::commands`] printed, by name. Empty when
    /// it failed, absent when it does not exist.
    pub versions: BTreeMap<String, String>,
    /// Those of [`Needs::paths`] that exist.
    pub paths: BTreeSet<String>,
    /// The contents of [`Needs::env_files`]. No value is in the answer.
    pub env_files: BTreeMap<String, String>,
    /// Names of the environment variables that are set.
    pub variables: BTreeSet<String>,
    /// Those of [`Needs::ports`] where something answers.
    pub ports: BTreeSet<u16>,
}

/// A difference between the machine and what the project needs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Finding {
    pub code: FindingCode,
    /// An error stops the project from running here.
    pub severity: Severity,
    /// In English, for the person who works on the project.
    pub message: String,
    pub fix: Option<Fix>,
    /// The tools, variables, services or ports it is about.
    pub names: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum FindingCode {
    /// A tool is not installed.
    ToolMissing,
    /// A tool is there, but does not start.
    ToolBroken,
    /// The project, or one of its dependencies, refuses this version.
    WrongVersion,
    /// The dependencies are not installed.
    NotInstalled,
    /// Environment variables have no value.
    EnvMissing,
    /// A database, an API... does not answer.
    ServiceDown,
    /// Something else already uses the port of the development server.
    PortBusy,
}

/// What to look at on the machine for the best site of a project.
pub fn needs(tree: &Tree, options: &Options) -> Option<Needs> {
    let site = detect(tree, options)?;
    let command = |name: &str, program: &str, args: &str, in_project| VersionCommand {
        name: name.into(),
        program: program.into(),
        args: args.split(' ').map(str::to_string).collect(),
        in_project,
    };
    let mut commands = Vec::new();
    for tool in &site.tools {
        let name = tool_name(*tool);
        match tool {
            Tool::Python => {
                commands.push(command(name, "python3", "--version", true));
                commands.push(command(name, "python", "--version", true));
            }
            Tool::Node | Tool::Ruby => commands.push(command(name, name, "--version", true)),
            Tool::Hugo => commands.push(command(name, name, "version", true)),
            Tool::Go => commands.push(command(name, name, "version", false)),
            Tool::Rust => commands.push(command(name, "cargo", "--version", false)),
            _ => commands.push(command(name, name, "--version", false)),
        }
    }
    if let Some(name @ ("pnpm" | "yarn" | "bun")) = manager(&site).map(|(name, _)| name)
        && !commands.iter().any(|c| c.name == name)
    {
        commands.push(command(name, name, "--version", false));
    }
    if site.services.iter().any(|s| s.port.is_some()) {
        commands.push(command("docker", "docker", "--version", false));
    }
    let dev = site.dev.as_ref().and_then(|d| port(d.url.as_deref()?));
    let mut ports: Vec<u16> = site.services.iter().filter_map(|s| s.port).collect();
    ports.extend(dev);
    ports.sort_unstable();
    ports.dedup();
    let mut env_files: Vec<String> = Vec::new();
    for variable in &site.env {
        let dir = parent(&variable.file);
        for file in env::REAL {
            let file = join(dir, file);
            if !env_files.contains(&file) {
                env_files.push(file);
            }
        }
    }
    Some(Needs {
        root_dir: site.root_dir.clone(),
        commands,
        paths: dependencies(&site),
        env_files,
        ports,
    })
}

/// What keeps the best site of a project from running on a machine, errors
/// first. `None` when nothing looks like a site.
pub fn diagnose(tree: &Tree, options: &Options, machine: &Machine) -> Option<Vec<Finding>> {
    let site = detect(tree, options)?;
    let mut out = Vec::new();
    tools(&site, machine, &mut out);
    node(tree, &site, machine, &mut out);
    package_manager(tree, &site, machine, &mut out);
    installed(&site, machine, &mut out);
    services(&site, machine, &mut out);
    variables(&site, machine, &mut out);
    dev_port(&site, machine, &mut out);
    out.sort_by_key(|f| f.severity);
    Some(out)
}

fn tools(site: &Detection, machine: &Machine, out: &mut Vec<Finding>) {
    for tool in &site.tools {
        let name = tool_name(*tool);
        let label = tool_label(*tool);
        let (code, message) = match machine.versions.get(name) {
            None => (
                FindingCode::ToolMissing,
                match (tool, site.node_version) {
                    (Tool::Node, Some(v)) => {
                        format!("Node is not installed. The project runs on Node {v}.")
                    }
                    _ => format!("{label} is not installed."),
                },
            ),
            Some(v) if v.trim().is_empty() => (
                FindingCode::ToolBroken,
                format!("{label} is installed, but does not start in this folder."),
            ),
            Some(_) => continue,
        };
        out.push(finding(code, Severity::Error, message, [name]));
    }
}

fn node(tree: &Tree, site: &Detection, machine: &Machine, out: &mut Vec<Finding>) {
    let Some(installed) = machine.versions.get("node").and_then(|v| number(v)) else {
        return;
    };
    if !site.tools.contains(&Tool::Node) {
        return;
    }
    let mut homes = vec![site.project_dir.as_str()];
    if site.root_dir != site.project_dir {
        homes.push(&site.root_dir);
    }
    let Some(refusal) = version::refusal(tree, &homes, installed) else {
        return;
    };
    let suits = site
        .node_version
        .filter(|v| installed.split('.').next() != Some(v.to_string().as_str()))
        .map_or(String::new(), |v| format!(" Node {v} suits it."));
    let (severity, message) = match refusal {
        Refusal::Project(range, file) => (
            Severity::Error,
            format!("{file} asks for Node {range}, and this is Node {installed}.{suits}"),
        ),
        Refusal::Pin(pin, file) => (
            Severity::Warning,
            format!("{file} asks for Node {pin}, and this is Node {installed}."),
        ),
        Refusal::Dependency(range) => (
            Severity::Warning,
            format!("A dependency asks for Node {range}, and this is Node {installed}.{suits}"),
        ),
    };
    out.push(finding(
        FindingCode::WrongVersion,
        severity,
        message,
        ["node"],
    ));
}

fn package_manager(tree: &Tree, site: &Detection, machine: &Machine, out: &mut Vec<Finding>) {
    let Some((name @ ("pnpm" | "yarn" | "bun"), wanted)) = manager(site) else {
        return;
    };
    let major = |v: &str| number(v)?.split('.').next()?.parse::<u64>().ok();
    let wanted = wanted.and_then(major);
    // Yarn 2 and later come with the project, or through Corepack.
    let berry = name == "yarn" && wanted.is_some_and(|v| v >= 2);
    let corepack = if machine.versions.get("node").and_then(|v| major(v)) >= Some(25) {
        "npm install -g corepack && corepack enable"
    } else {
        "corepack enable"
    };
    let package = match wanted {
        Some(v) if !berry => format!("npm install -g {name}@{v}"),
        _ => format!("npm install -g {name}"),
    };
    let fix = command(if berry { corepack } else { &package });
    let Some(installed) = machine.versions.get(name) else {
        // Without Node, it would not install either; Bun may be a tool already.
        if site.tools.contains(&Tool::Bun) && name == "bun" {
            return;
        }
        let message = format!("{name} is not installed, and the project uses it.");
        let mut missing = finding(FindingCode::ToolMissing, Severity::Error, message, [name]);
        missing.fix = Some(fix);
        out.push(missing);
        return;
    };
    let (Some(installed), Some(wanted)) = (major(installed), wanted) else {
        return;
    };
    let own = tree
        .under(&site.root_dir)
        .any(|p| p.contains(".yarn/releases/"));
    let differs = match name {
        // Since version 10, pnpm runs the version of the project by itself.
        "pnpm" => installed != wanted && installed < 10,
        "yarn" => (installed >= 2) != berry && !own,
        _ => false,
    };
    if differs {
        let message = format!("The project uses {name} {wanted}, and this is {name} {installed}.");
        let mut wrong = finding(
            FindingCode::WrongVersion,
            Severity::Warning,
            message,
            [name],
        );
        wrong.fix = Some(fix);
        out.push(wrong);
    }
}

fn installed(site: &Detection, machine: &Machine, out: &mut Vec<Finding>) {
    let expected = dependencies(site);
    if expected.is_empty() || expected.iter().any(|p| machine.paths.contains(p)) {
        return;
    }
    let message = "The dependencies are not installed.";
    let mut missing = finding(FindingCode::NotInstalled, Severity::Error, message, []);
    missing.fix = site.install_command.as_deref().map(command);
    out.push(missing);
}

fn services(site: &Detection, machine: &Machine, out: &mut Vec<Finding>) {
    let down = site.services.iter().filter_map(|s| {
        let port = s.port.filter(|p| !machine.ports.contains(p))?;
        Some((s, port))
    });
    let mut docker = machine.versions.contains_key("docker");
    for (service, port) in down {
        if !docker {
            let message = "Docker is not installed. The project uses it for its services.";
            out.push(finding(
                FindingCode::ToolMissing,
                Severity::Warning,
                message,
                ["docker"],
            ));
            // Said once.
            docker = true;
        }
        let name = service.name.as_str();
        let message = format!("Nothing answers on port {port}, where {name} should be.");
        let mut down = finding(FindingCode::ServiceDown, Severity::Error, message, [name]);
        down.fix = Some(command(&service.command));
        out.push(down);
    }
}

fn variables(site: &Detection, machine: &Machine, out: &mut Vec<Finding>) {
    let filled = |name: &str| {
        machine.variables.contains(name)
            || machine.env_files.values().any(|text| {
                let mut lines = env::lines(text);
                lines.any(|(n, value)| n == name && !value.is_empty())
            })
    };
    let missing: Vec<_> = site.env.iter().filter(|v| !filled(&v.name)).collect();
    // The example's value is the usual one: without it, the code often has the same.
    let to_fill: Vec<&str> = missing
        .iter()
        .filter(|v| !v.has_example)
        .map(|v| v.name.as_str())
        .collect();
    let Some(first) = missing.first() else {
        return;
    };
    let real = join(parent(&first.file), ".env");
    if !to_fill.is_empty() {
        let (verb, pronoun) = if to_fill.len() == 1 {
            ("has", "it")
        } else {
            ("have", "them")
        };
        let list = to_fill.join(", ");
        let message = format!("{list} {verb} no value: set {pronoun} in {real}.");
        let mut empty = finding(FindingCode::EnvMissing, Severity::Warning, message, to_fill);
        if machine.env_files.is_empty() {
            empty.fix = Some(command(&copy(&first.file, &real)));
        }
        out.push(empty);
    } else if machine.env_files.is_empty() {
        let message = format!("There is no {real}, and the project gives an example of it.");
        let names = missing.iter().map(|v| v.name.as_str());
        let mut none = finding(FindingCode::EnvMissing, Severity::Warning, message, names);
        none.fix = Some(command(&copy(&first.file, &real)));
        out.push(none);
    }
}

fn copy(example: &str, real: &str) -> String {
    use crate::shell::quote;
    format!("cp {} {}", quote(example), quote(real))
}

fn dev_port(site: &Detection, machine: &Machine, out: &mut Vec<Finding>) {
    let url = site.dev.as_ref().and_then(|d| d.url.as_deref());
    let Some(port) = url.and_then(port).filter(|p| machine.ports.contains(p)) else {
        return;
    };
    let message = format!(
        "Something already answers on port {port}, the one of the development server: it may be running already."
    );
    let port = port.to_string();
    out.push(finding(
        FindingCode::PortBusy,
        Severity::Warning,
        message,
        [port.as_str()],
    ));
}

/// Where the dependencies land: one of them is enough.
fn dependencies(site: &Detection) -> Vec<String> {
    if !site.tools.contains(&Tool::Node) && site.package_manager.is_none()
        || site.install_command.is_none()
    {
        return Vec::new();
    }
    let mut out: Vec<String> = ["node_modules", ".pnp.cjs"]
        .iter()
        .map(|p| join(&site.root_dir, p))
        .collect();
    let own = join(&site.project_dir, "node_modules");
    if strip(&own, &site.root_dir).is_some() && !out.contains(&own) {
        out.push(own);
    }
    out
}

fn manager(site: &Detection) -> Option<(&'static str, Option<&str>)> {
    let manager = site.package_manager.as_ref()?;
    let name = match manager.name {
        PackageManagerName::Npm => "npm",
        PackageManagerName::Pnpm => "pnpm",
        PackageManagerName::Yarn => "yarn",
        PackageManagerName::Bun => "bun",
    };
    Some((name, manager.version.as_deref()))
}

fn finding<'a>(
    code: FindingCode,
    severity: Severity,
    message: impl Into<String>,
    names: impl IntoIterator<Item = &'a str>,
) -> Finding {
    Finding {
        code,
        severity,
        message: message.into(),
        fix: None,
        names: names.into_iter().map(str::to_string).collect(),
    }
}

fn command(command: &str) -> Fix {
    Fix {
        command: Some(command.into()),
        file: None,
        code: None,
    }
}

/// `http://localhost:5173/docs/` → 5173
fn port(url: &str) -> Option<u16> {
    let rest = url.strip_prefix("http://localhost:")?;
    rest.split('/').next()?.parse().ok()
}

/// `v22.24.0`, `Python 3.14.1`, `go version go1.27.0 linux/amd64`
fn number(output: &str) -> Option<&str> {
    output.split_whitespace().find_map(|word| {
        let word = word.trim_start_matches(|c: char| c.is_ascii_alphabetic());
        let end = word.find(|c: char| !c.is_ascii_digit() && c != '.');
        let word = &word[..end.unwrap_or(word.len())];
        word.starts_with(|c: char| c.is_ascii_digit())
            .then_some(word)
    })
}

fn tool_name(tool: Tool) -> &'static str {
    match tool {
        Tool::Node => "node",
        Tool::Bun => "bun",
        Tool::Deno => "deno",
        Tool::Python => "python",
        Tool::Ruby => "ruby",
        Tool::Go => "go",
        Tool::Rust => "rust",
        Tool::Hugo => "hugo",
        Tool::Zola => "zola",
        Tool::Quarto => "quarto",
        Tool::Flutter => "flutter",
        Tool::Dotnet => "dotnet",
    }
}

fn tool_label(tool: Tool) -> &'static str {
    match tool {
        Tool::Node => "Node",
        Tool::Bun => "Bun",
        Tool::Deno => "Deno",
        Tool::Python => "Python",
        Tool::Ruby => "Ruby",
        Tool::Go => "Go",
        Tool::Rust => "Rust",
        Tool::Hugo => "Hugo",
        Tool::Zola => "Zola",
        Tool::Quarto => "Quarto",
        Tool::Flutter => "Flutter",
        Tool::Dotnet => ".NET",
    }
}
