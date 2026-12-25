//! Which Node version a project runs on.

use crate::model::WarningCode;
use crate::path::join;
use crate::text;
use crate::tree::Tree;
use nodejs_semver::{Range, Version};
use serde_json::Value;

/// Versions the project names for itself in `dir` (version files, tool
/// managers), with the file of each.
pub fn pins(tree: &Tree, dir: &str) -> Vec<(String, String)> {
    let mut out: Vec<(Option<String>, &str)> = Vec::new();
    for file in [".nvmrc", ".node-version"] {
        let line = tree.text(dir, file).and_then(|t| {
            t.lines()
                .filter_map(|l| l.split('#').next())
                .map(str::trim)
                .find(|l| !l.is_empty())
        });
        out.push((line.map(str::to_string), file));
    }
    let tools = tree.text(dir, ".tool-versions").unwrap_or("");
    for line in tools.lines() {
        let mut words = line.split_whitespace();
        if matches!(words.next(), Some("nodejs" | "node")) {
            out.push((words.next().map(str::to_string), ".tool-versions"));
        }
    }
    for file in ["mise.toml", ".mise.toml"] {
        if let Some(t) = tree.text(dir, file).and_then(text::toml) {
            let node = &t["tools"]["node"];
            let version = node
                .as_str()
                .or(node["version"].as_str())
                .or(node[0].as_str())
                .map(str::to_string);
            out.push((version.or(node.as_u64().map(|v| v.to_string())), file));
        }
    }
    let npmrc = tree.text(dir, ".npmrc").unwrap_or("");
    let npmrc = npmrc
        .lines()
        .find_map(|l| l.trim().strip_prefix("use-node-version="));
    out.push((npmrc.map(|v| v.trim().to_string()), ".npmrc"));
    let volta = &tree.package(dir)["volta"]["node"];
    out.push((volta.as_str().map(str::to_string), "package.json"));
    out.into_iter()
        .filter_map(|(version, file)| {
            let version = pinned(&version?)?;
            range(&version)?;
            Some((version, join(dir, file)))
        })
        .collect()
}

/// `lts/jod` → `22`; `lts/*`, `node`, `latest` name no version.
fn pinned(raw: &str) -> Option<String> {
    let v = raw.trim_start_matches("lts/").trim_start_matches("lts-");
    Some(
        match v.to_ascii_lowercase().as_str() {
            "" | "*" | "node" | "latest" | "stable" | "lts" | "system" | "current" => return None,
            "hydrogen" => "18",
            "iron" => "20",
            "jod" => "22",
            "krypton" => "24",
            _ => v,
        }
        .to_string(),
    )
}

/// Ranges a package.json requires.
pub fn engines(package: &Value) -> Vec<String> {
    let runtime = &package["devEngines"]["runtime"];
    let runtimes = match runtime.as_array() {
        Some(list) => list.iter().collect(),
        None => vec![runtime],
    };
    let runtimes = runtimes
        .into_iter()
        .filter(|r| r["name"] == "node")
        .map(|r| &r["version"]);
    std::iter::once(&package["engines"]["node"])
        .chain(runtimes)
        .filter_map(|v| v.as_str().map(str::to_string))
        .collect()
}

/// Ranges the locked dependencies require. Optional ones are left out: the
/// binaries of other platforms are never installed.
pub fn lock_engines(tree: &Tree, dir: &str) -> Vec<String> {
    let mut out = Vec::new();
    for file in ["package-lock.json", "npm-shrinkwrap.json"] {
        let Some(lock) = tree.json(dir, file) else {
            continue;
        };
        for (path, package) in lock["packages"].as_object().into_iter().flatten() {
            if !path.is_empty() && package["optional"] != true {
                out.extend(package["engines"]["node"].as_str().map(str::to_string));
            }
        }
    }
    if let Some(lock) = tree.text(dir, "pnpm-lock.yaml") {
        // Since version 9 of the lockfile, `optional` is in `snapshots`,
        // away from the engines; the packages of one platform have an `os`.
        for package in lock.split("\n\n") {
            if package.contains("optional: true")
                || package.contains("\n    os:")
                || package.contains("\n    cpu:")
            {
                continue;
            }
            let engines = package.lines().filter_map(|l| {
                let inside = l.trim().strip_prefix("engines:")?.trim();
                let node = inside
                    .trim_matches(['{', '}'])
                    .split("node:")
                    .nth(1)?
                    .trim();
                Some(match node.chars().next()? {
                    q @ ('\'' | '"') => node[1..].split(q).next()?,
                    _ => node.split(',').next()?.trim(),
                })
            });
            out.extend(engines.map(str::to_string));
        }
    }
    out.sort();
    out.dedup();
    out
}

fn range(raw: &str) -> Option<Range> {
    let raw = raw.trim().trim_start_matches('v');
    if raw.is_empty() || raw.len() > 256 {
        return None;
    }
    Range::parse(raw).ok()
}

/// Who does not want a version of Node.
pub enum Refusal {
    /// `engines` of the project, and its file.
    Project(String, String),
    /// Another major than the pinned one, and the file of the pin.
    Pin(String, String),
    Dependency(String),
}

/// The first requirement that an exact version does not meet.
pub fn refusal(tree: &Tree, homes: &[&str], installed: &str) -> Option<Refusal> {
    let installed = Version::parse(installed).ok()?;
    let refused = |raw: &String| range(raw).is_some_and(|r| !r.satisfies(&installed));
    let required = homes.iter().find_map(|dir| {
        let found = engines(&tree.package(dir)).into_iter().find(refused)?;
        Some(Refusal::Project(found, join(dir, "package.json")))
    });
    let pin = || {
        let (pin, file) = homes.iter().flat_map(|dir| pins(tree, dir)).next()?;
        // Another release of the same major is fine.
        let major = range(&installed.major().to_string())?;
        let same = range(&pin)?.intersect(&major).is_some();
        (!same).then_some(Refusal::Pin(pin, file))
    };
    let dependency = || {
        let mut locked = homes.iter().flat_map(|dir| lock_engines(tree, dir));
        locked.find(refused).map(Refusal::Dependency)
    };
    required.or_else(pin).or_else(dependency)
}

/// The one of `available` that the project pins, else the first, among those
/// that every requirement accepts. Majors only: a machine runs the latest release of each.
pub fn choose(
    pin: Option<&str>,
    engines: &[String],
    available: &[u64],
) -> (Option<u64>, Option<(WarningCode, String)>) {
    let required = engines
        .iter()
        .filter_map(|e| range(e))
        .try_fold(Range::any(), |all, one| all.intersect(&one));
    let accepted = |major: u64| {
        let common =
            range(&major.to_string()).and_then(|major| required.as_ref()?.intersect(&major));
        common.is_some_and(|common| {
            // A range that only a pre-release meets does not count.
            common.min_version().is_some_and(|min| {
                common.satisfies(&Version::from((min.major(), min.minor(), min.patch())))
            })
        })
    };
    let fitting: Vec<u64> = available.iter().copied().filter(|v| accepted(*v)).collect();
    let pin = pin.and_then(|p| Some((p, range(p)?)));
    if let Some((_, pin)) = &pin
        && let Some(v) = fitting
            .iter()
            .find(|v| range(&v.to_string()).is_some_and(|major| pin.intersect(&major).is_some()))
    {
        return (Some(*v), None);
    }
    match (fitting.first(), pin) {
        (Some(v), None) => (Some(*v), None),
        (Some(v), Some((pin, _))) => (
            Some(*v),
            Some((
                WarningCode::NodePinIgnored,
                format!("The project asks for Node {pin}, which is not available or not accepted by its dependencies: Node {v} suits them."),
            )),
        ),
        (None, _) => (
            None,
            Some((
                WarningCode::NodeUnavailable,
                "No available Node version suits both the project and its dependencies: check their \"engines\".".into(),
            )),
        ),
    }
}
