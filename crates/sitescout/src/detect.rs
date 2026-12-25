//! Puts the findings of each folder together.

use crate::model::{Confidence, Detection, Options, Tool, WarningCode};
use crate::tree::{Tree, clean};
use crate::{env, generators, hosting, node, rank, rules, services};

/// The site of a project: the folder [`Options::root`] names, or the best
/// one found. `None`: nothing that looks like a site.
pub fn detect(tree: &Tree, options: &Options) -> Option<Detection> {
    all(tree, options).into_iter().next()
}

/// Every site of a repository, the most likely first: the apps of a
/// monorepo, the documentation next to them.
pub fn detect_all(tree: &Tree, options: &Options) -> Vec<Detection> {
    let mut out = all(tree, options);
    // Keep what is hardly a site only when there is nothing better.
    if out.first().is_some_and(|best| best.score >= 50) {
        out.retain(|d| d.score >= 50);
    }
    out
}

fn all(tree: &Tree, options: &Options) -> Vec<Detection> {
    let mut out: Vec<Detection> = match &options.root {
        Some(root) => project(tree, &clean(root), options).into_iter().collect(),
        None => rank::candidates(tree)
            .iter()
            .filter_map(|dir| {
                let mut found = project(tree, dir, options)?;
                found.score += rank::presence(tree, dir).unwrap_or(0) / 4;
                Some(found)
            })
            .collect(),
    };
    // Stable: at equal scores, the order of the candidates stays.
    out.sort_by_key(|d| std::cmp::Reverse(d.score));
    let mut seen = std::collections::BTreeSet::new();
    out.retain(|d| seen.insert(d.project_dir.clone()));
    for d in &mut out {
        finish(tree, d, options);
    }
    out
}

/// The project in `dir`, a hosting file included.
fn project(tree: &Tree, dir: &str, options: &Options) -> Option<Detection> {
    hosting::detect(tree, dir, options).or_else(|| local(tree, dir, options))
}

/// The project in `dir` from its own files.
pub(crate) fn local(tree: &Tree, dir: &str, options: &Options) -> Option<Detection> {
    let generator = generators::detect(tree, dir);
    let node = node::detect(tree, dir, options);
    match (generator, node) {
        // A Hugo or MkDocs site with Node tooling (PostCSS, a theme's
        // assets): the generator, once the packages are installed.
        (Some(g), Some(n)) if node::is_bundler(&n.framework.id) => {
            Some(generators::with_packages(tree, g, n))
        }
        (_, Some(n)) => Some(n),
        (Some(g), None) => Some(g),
        (None, None) => generators::plain(tree, dir),
    }
}

/// What depends on the whole result: missing tools and the confidence.
fn finish(tree: &Tree, d: &mut Detection, options: &Options) {
    let mut homes = vec![d.project_dir.as_str(), d.root_dir.as_str()];
    homes.dedup();
    d.env = env::variables(tree, &homes);
    d.services = services::find(tree, d);
    rules::read(tree, d);
    let missing: Vec<Tool> = d
        .tools
        .iter()
        .filter(|t| !options.has_tool(**t))
        .copied()
        .collect();
    for tool in missing {
        d.warn(
            WarningCode::ToolUnavailable,
            format!(
                "{} needs {tool:?}, which is not available here.",
                d.framework.name
            ),
        );
    }
    let blocked = d
        .warnings
        .iter()
        .any(|w| matches!(w.code, WarningCode::BuildUnclear | WarningCode::ExportFirst));
    // How to build it does not depend on the rules of a host.
    let doubtful = d
        .warnings
        .iter()
        .any(|w| w.code != WarningCode::RuleIgnored);
    let static_files = d.build_command.is_none() && d.install_command.is_none();
    d.confidence = if blocked || (d.build_command.is_none() && !static_files) {
        Confidence::Low
    } else if !doubtful && (static_files || d.output_dir.is_some()) {
        Confidence::High
    } else {
        Confidence::Medium
    };
}
