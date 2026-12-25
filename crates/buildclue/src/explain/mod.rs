//! Reads the output of a build that failed, and says why.

mod log;
mod rules;

use crate::model::Fix;
use log::Log;
use serde::Serialize;

/// Why a build failed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Cause {
    pub code: CauseCode,
    /// In English, for the person who owns the project.
    pub message: String,
    pub fix: Option<Fix>,
    /// The file of the project to look at, and the line in it.
    pub file: Option<String>,
    pub line: Option<usize>,
    /// The line of the output that says it, keys and passwords hidden.
    pub excerpt: String,
    /// Where that line is, from 1.
    pub log_line: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum CauseCode {
    OutOfMemory,
    DiskFull,
    /// The lockfile and `package.json` do not say the same.
    LockfileOutdated,
    LockfileMissing,
    /// Another package manager than the project's, or another version of it.
    WrongPackageManager,
    /// Two packages want different versions of a third one.
    DependencyConflict,
    PackageNotFound,
    VersionNotFound,
    /// The registry or the Git host refuses: a token is missing.
    AccessDenied,
    /// The project or a package refuses this version of Node, Ruby...
    WrongVersion,
    /// Code for an old OpenSSL, which Node 17 and later do not have.
    OldOpenssl,
    /// The part of a package made for this system was not installed.
    PlatformPackageMissing,
    /// A package has to be compiled here, and could not be.
    NativeBuildFailed,
    /// No `package.json`, no `requirements.txt`...: often the wrong folder.
    ProjectFileMissing,
    MissingScript,
    CommandNotFound,
    /// A package is used, but is not in the dependencies.
    MissingPackage,
    /// A file of the project imports another one that is not there.
    MissingImport,
    MissingExport,
    MissingEnvVariable,
    /// `import` where `require` is expected, or the reverse.
    ModuleFormat,
    TypeError,
    LintError,
    SyntaxError,
    /// `CI=true` makes errors of the warnings.
    WarningsAsErrors,
    /// `window`, `document`...: they do not exist while the site is built.
    BrowserOnly,
    /// The framework found links that go nowhere, and stops.
    BrokenLink,
    /// A page cannot be made before someone asks for it.
    NotStatic,
    ThemeMissing,
    HugoExtended,
    /// A setting of the site generator is wrong.
    ConfigError,
    /// A server did not answer.
    Network,
    PermissionDenied,
    /// The code of a page failed.
    PageError,
    /// The first error of the output, when it is not a known one.
    Unknown,
}

/// Why a build failed, the most likely cause first. Empty: nothing in the
/// output looks like an error.
///
/// ```
/// let causes = buildclue::explain("sh: 1: vite: not found");
/// assert_eq!(causes[0].code, buildclue::CauseCode::CommandNotFound);
/// ```
pub fn explain(output: &str) -> Vec<Cause> {
    let log = Log::new(output);
    let mut out: Vec<Cause> = rules::ALL.iter().filter_map(|rule| rule(&log)).collect();
    if out.is_empty() {
        out.extend(rules::unknown(&log));
    }
    // A page that failed for a reason already given.
    if out.len() > 1 {
        out.retain(|c| c.code != CauseCode::PageError);
    }
    // The same line said twice: the first rule knows better.
    let mut seen = Vec::new();
    out.retain(|c| {
        let new = !seen.contains(&c.log_line);
        seen.push(c.log_line);
        new
    });
    for cause in &mut out {
        let shown: String = cause.excerpt.chars().take(300).collect();
        cause.excerpt = crate::check::hide_secrets(&shown);
        cause.message = crate::check::hide_secrets(&cause.message);
    }
    out
}
