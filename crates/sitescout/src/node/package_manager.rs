//! npm, pnpm, Yarn or Bun, and their commands.

use crate::model::{PackageManager, PackageManagerName as Name};
use crate::path::join;
use crate::shell::quote;
use crate::text;
use crate::tree::Tree;
use serde_json::Value;

#[derive(Debug, Clone, PartialEq)]
pub struct Pm {
    pub name: Name,
    pub locked: bool,
    /// The lockfile.
    pub lockfile: Option<String>,
    /// Yarn 2 and later.
    berry: bool,
    /// What the project asks for (`packageManager`).
    asked: Option<String>,
    /// The major to install when the project asks for none and the latest
    /// would refuse its lockfile.
    needed: Option<String>,
}

impl Pm {
    /// From the lockfile in one of `dirs` (the project's folder, then its
    /// workspace root), else from `packageManager`.
    pub fn detect(tree: &Tree, dirs: &[&str], bun: bool) -> Pm {
        let asked = dirs.iter().find_map(|d| {
            let pkg = tree.package(d);
            let field = pkg["packageManager"].as_str().map(str::to_string);
            field.or_else(|| {
                let dev = &pkg["devEngines"]["packageManager"];
                Some(format!(
                    "{}@{}",
                    dev["name"].as_str()?,
                    dev["version"].as_str().unwrap_or("")
                ))
            })
        });
        let (asked_name, asked_version) = match asked.as_deref().and_then(|a| a.split_once('@')) {
            // `pnpm@9.1.0+sha512.abc`
            Some((n, v)) => (n, v.split('+').next().filter(|v| !v.is_empty())),
            None => ("", None),
        };
        let mut found: Vec<(Name, &str, &str)> = Vec::new();
        for d in dirs {
            for (file, name) in [
                ("pnpm-lock.yaml", Name::Pnpm),
                ("yarn.lock", Name::Yarn),
                ("bun.lock", Name::Bun),
                ("bun.lockb", Name::Bun),
                ("package-lock.json", Name::Npm),
                ("npm-shrinkwrap.json", Name::Npm),
            ] {
                if tree.has(d, file) {
                    found.push((name, d, file));
                }
            }
            if !found.is_empty() {
                break;
            }
        }
        let named = match asked_name {
            "npm" => Some(Name::Npm),
            "pnpm" => Some(Name::Pnpm),
            "yarn" => Some(Name::Yarn),
            "bun" => Some(Name::Bun),
            _ => None,
        };
        // Several lockfiles: the one of the package manager the project names.
        let lock = found
            .iter()
            .find(|(n, ..)| Some(*n) == named)
            .or(found.first())
            .filter(|(n, ..)| bun || *n != Name::Bun)
            .copied();
        let mut name = lock.map(|(n, ..)| n).or(named).unwrap_or_else(|| {
            let pnpm = dirs.iter().any(|d| tree.has(d, "pnpm-workspace.yaml"));
            if pnpm { Name::Pnpm } else { Name::Npm }
        });
        if name == Name::Bun && !bun {
            name = Name::Npm;
        }
        let asked = asked_version
            .filter(|_| named == Some(name))
            .map(str::to_string);
        let lock_text = |file: &str| lock.and_then(|(_, d, _)| tree.text(d, file)).unwrap_or("");
        let berry = name == Name::Yarn
            && match &asked {
                Some(v) => !v.trim_start_matches(['^', '~']).starts_with("1."),
                None => {
                    lock_text("yarn.lock").contains("__metadata:")
                        || dirs.iter().any(|d| tree.has(d, ".yarnrc.yml"))
                }
            };
        let needed = match name {
            Name::Pnpm if asked.is_none() => {
                match text::yaml(lock_text("pnpm-lock.yaml"), "lockfileVersion") {
                    Some(v) if v.starts_with("5.") => Some("7".to_string()),
                    Some(v) if v.starts_with("6.") => Some("8".to_string()),
                    _ => None,
                }
            }
            // Corepack gives Yarn 1 to a project that names none.
            Name::Yarn if asked.is_none() && berry => {
                let bundled = dirs
                    .iter()
                    .filter_map(|d| tree.text(d, ".yarnrc.yml"))
                    .any(|t| text::yaml(t, "yarnPath").is_some());
                (!bundled).then(|| "stable".to_string())
            }
            _ => None,
        };
        Pm {
            name,
            locked: lock.is_some_and(|(n, ..)| n == name),
            lockfile: lock.map(|(_, d, file)| join(d, file)),
            berry,
            asked,
            needed,
        }
    }

    pub fn describe(&self) -> PackageManager {
        PackageManager {
            name: self.name,
            version: self.asked.clone().or_else(|| self.needed.clone()),
        }
    }

    /// Installs the dependencies, and the package manager itself through
    /// Corepack, which Node ships until version 24.
    pub fn install(&self, node: Option<u64>) -> String {
        let command = match (self.name, self.locked) {
            (Name::Npm, true) => return "npm ci".into(),
            (Name::Npm, false) => return "npm install".into(),
            (Name::Bun, true) => return "bun install --frozen-lockfile".into(),
            (Name::Bun, false) => return "bun install".into(),
            (Name::Pnpm, true) => "pnpm install --frozen-lockfile",
            (Name::Pnpm, false) => "pnpm install",
            (Name::Yarn, true) if self.berry => "yarn install --immutable",
            (Name::Yarn, true) => "yarn install --frozen-lockfile",
            (Name::Yarn, false) => "yarn install",
        };
        let mut out = String::new();
        if node.is_some_and(|n| n >= 25) {
            out.push_str("npm install -g corepack && ");
        }
        out.push_str("corepack enable && ");
        if let Some(v) = &self.needed {
            let pm = if self.name == Name::Pnpm {
                "pnpm"
            } else {
                "yarn"
            };
            out.push_str(&format!("corepack prepare {pm}@{v} --activate && "));
        }
        out + command
    }

    /// Runs a script of package.json.
    pub fn run(&self, script: &str) -> String {
        let script = quote(script);
        match self.name {
            Name::Npm => format!("npm run {script}"),
            Name::Pnpm => format!("pnpm run {script}"),
            Name::Yarn => format!("yarn run {script}"),
            Name::Bun => format!("bun run {script}"),
        }
    }

    /// Adds a development dependency.
    pub fn add(&self, dependency: &str) -> String {
        match self.name {
            Name::Npm => format!("npm install -D {dependency}"),
            Name::Pnpm => format!("pnpm add -D {dependency}"),
            Name::Yarn => format!("yarn add -D {dependency}"),
            Name::Bun => format!("bun add -d {dependency}"),
        }
    }

    /// Runs a program of a dependency.
    pub fn exec(&self, command: &str) -> String {
        match self.name {
            Name::Npm => format!("npx {command}"),
            Name::Pnpm => format!("pnpm exec {command}"),
            Name::Yarn => format!("yarn {command}"),
            Name::Bun => format!("bunx {command}"),
        }
    }

    /// Runs a script of a workspace member, from the workspace root.
    pub fn run_member(&self, dir: &str, package: &Value, script: &str) -> String {
        let script = quote(script);
        match (self.name, package["name"].as_str()) {
            // The `...` builds the members it depends on first.
            (Name::Pnpm, Some(n)) => {
                format!("pnpm --filter {} run {script}", quote(&format!("{n}...")))
            }
            (Name::Pnpm, None) => {
                format!("pnpm --filter {} run {script}", quote(&format!("./{dir}")))
            }
            (Name::Yarn, Some(n)) => format!("yarn workspace {} run {script}", quote(n)),
            (Name::Bun, Some(n)) => format!("bun run --filter {} {script}", quote(n)),
            (Name::Npm, _) => format!("npm run {script} --workspace={}", quote(dir)),
            _ => format!("cd {} && {}", quote(dir), self.run(&script)),
        }
    }
}
