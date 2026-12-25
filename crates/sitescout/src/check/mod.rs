//! Looks at the folder a build made: is the site complete, and is everything
//! in it meant to be public?

mod links;
mod secrets;

use crate::path::{join, name, parent};
use crate::text;
use crate::tree::{FileRequest, clean};
use links::{Kind, Link};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct CheckOptions {
    /// The path the site will be served under (`/docs/`), when it is not the
    /// top of a domain.
    pub base_path: Option<String>,
}

/// Something wrong with a site that is about to be published.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Problem {
    pub code: ProblemCode,
    pub severity: Severity,
    /// In English, for the person who owns the project.
    pub message: String,
    /// Where it is, the first time.
    pub file: Option<String>,
    pub line: Option<usize>,
    /// The address that is wrong, or the start of the secret.
    pub target: Option<String>,
    /// How many files have it.
    pub files: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    /// Visitors see something broken, or something that should be private.
    Error,
    /// It may be meant.
    Warning,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ProblemCode {
    /// There is no `index.html` at the top.
    NoIndex,
    /// The pages look for their files under another path than the site's.
    WrongBasePath,
    /// A script, a style, an image... that a page uses is not there.
    MissingFile,
    /// The file is there with other capital letters: it opens on Windows and
    /// macOS, not on a web server.
    WrongCase,
    /// A link to a page that is not there.
    BrokenLink,
    /// The site calls the machine it was built on.
    LocalAddress,
    /// An `https://` page cannot use a file in `http://`.
    InsecureFile,
    /// A key or a password that everyone can read.
    PublishedSecret,
    /// A file that is never meant to be public, such as `.env`.
    PrivateFile,
}

/// Not more files than this are read.
const MAX_READS: usize = 5000;
const MAX_BYTES: usize = 4 * 1024 * 1024;

/// The folder made by a build: every path, and the contents that matter.
#[derive(Debug, Clone, Default)]
pub struct Build {
    paths: BTreeSet<String>,
    files: BTreeMap<String, String>,
}

impl Build {
    pub fn new() -> Self {
        Self::default()
    }

    /// Every path, contents to be added with [`Build::insert`].
    pub fn from_paths<P: AsRef<str>>(paths: impl IntoIterator<Item = P>) -> Self {
        Self {
            paths: paths.into_iter().map(|p| clean(p.as_ref())).collect(),
            files: BTreeMap::new(),
        }
    }

    pub fn insert(&mut self, path: &str, contents: impl Into<String>) {
        let path = clean(path);
        self.paths.insert(path.clone());
        self.files.insert(path, contents.into());
    }

    /// The files whose contents [`check`] uses, the most useful first.
    pub fn files_to_read(&self) -> Vec<FileRequest> {
        let mut out: Vec<(usize, &String)> = self
            .paths
            .iter()
            .filter_map(|p| Some((interest(p)?, p)))
            .collect();
        out.sort();
        out.truncate(MAX_READS);
        out.into_iter()
            .map(|(_, path)| FileRequest {
                path: path.clone(),
                max_bytes: MAX_BYTES,
            })
            .collect()
    }

    /// Reads a folder from the disk. Links are not followed.
    #[cfg(feature = "fs")]
    pub fn read_dir(dir: impl AsRef<std::path::Path>) -> std::io::Result<Self> {
        use std::io::Read;
        const MAX_PATHS: usize = 100_000;
        let dir = dir.as_ref();
        let mut build = Self::new();
        let mut folders = vec![String::new()];
        while let Some(folder) = folders.pop() {
            let entries = match std::fs::read_dir(dir.join(&folder)) {
                Ok(e) => e,
                Err(e) if folder.is_empty() => return Err(e),
                Err(_) => continue,
            };
            for entry in entries.flatten() {
                let Ok(file) = entry.file_name().into_string() else {
                    continue;
                };
                let path = join(&folder, &file);
                match entry.file_type() {
                    Ok(t) if t.is_dir() => folders.push(path),
                    Ok(t) if t.is_file() => {
                        build.paths.insert(path);
                    }
                    _ => {}
                }
            }
            if build.paths.len() > MAX_PATHS {
                break;
            }
        }
        for request in build.files_to_read() {
            let mut bytes = Vec::new();
            if let Ok(file) = std::fs::File::open(dir.join(&request.path))
                && file
                    .take(request.max_bytes as u64)
                    .read_to_end(&mut bytes)
                    .is_ok()
            {
                build
                    .files
                    .insert(request.path, String::from_utf8_lossy(&bytes).into_owned());
            }
        }
        Ok(build)
    }

    /// How many files there are.
    pub fn len(&self) -> usize {
        self.paths.len()
    }

    pub fn is_empty(&self) -> bool {
        self.paths.is_empty()
    }

    fn text(&self, path: &str) -> Option<&str> {
        self.files.get(path).map(String::as_str)
    }
}

/// The lower, the sooner it is read. `None`: images, videos...
fn interest(path: &str) -> Option<usize> {
    let file = name(path);
    if secrets::is_private(path) || matches!(file, "_redirects" | "CNAME") {
        return Some(0);
    }
    Some(match extension(file)? {
        "html" | "htm" => 1,
        "css" | "webmanifest" => 2,
        "js" | "mjs" | "cjs" => 3,
        "json" | "txt" | "md" | "xml" | "yml" | "yaml" | "toml" | "map" | "svg" => 4,
        _ => return None,
    })
}

fn extension(file: &str) -> Option<&str> {
    let (_, extension) = file.rsplit_once('.')?;
    let short = (1..=11).contains(&extension.len());
    (short && extension.chars().all(|c| c.is_ascii_alphanumeric())).then_some(extension)
}

/// What is wrong with the site, errors first.
pub fn check(build: &Build, options: &CheckOptions) -> Vec<Problem> {
    let mut found = Found::default();
    index(build, &mut found);
    for path in &build.paths {
        if let Some(message) = secrets::private(path, build.text(path)) {
            found.add(ProblemCode::PrivateFile, message, Some(path), None);
        }
    }
    for (path, text) in &build.files {
        for secret in secrets::find(text) {
            let message = format!(
                "{} can be read by everyone. Revoke it, then keep the new one on a server.",
                secret.what
            );
            let line = Some(line(text, secret.at));
            let target = Some(secret.shown.as_str());
            found.at(ProblemCode::PublishedSecret, message, path, line, target);
        }
    }
    let site = Site::new(build, options, &mut found);
    for link in &site.links {
        site.follow(link, &mut found);
    }
    found.finish()
}

fn index(build: &Build, found: &mut Found) {
    if build.paths.contains("index.html") || build.paths.contains("index.htm") {
        return;
    }
    let mut below: Vec<&str> = build
        .paths
        .iter()
        .filter(|p| name(p) == "index.html")
        .map(|p| parent(p))
        .collect();
    below.sort_by_key(|d| d.matches('/').count());
    let message = match below.first() {
        _ if build.is_empty() => "The folder is empty.".to_string(),
        Some(dir) => format!("There is no index.html at the top. The closest one is in {dir}/."),
        None => "There is no index.html: the site has no home page.".to_string(),
    };
    found.add(ProblemCode::NoIndex, message, None, None);
}

/// Problems, the same one only once.
#[derive(Default)]
struct Found {
    problems: Vec<Problem>,
    /// Where each one is in `problems`, and the last file that had it.
    seen: BTreeMap<(ProblemCode, String), (usize, String)>,
}

impl Found {
    fn add(&mut self, code: ProblemCode, message: String, file: Option<&str>, line: Option<usize>) {
        let severity = match code {
            ProblemCode::LocalAddress | ProblemCode::InsecureFile => Severity::Warning,
            _ => Severity::Error,
        };
        self.problems.push(Problem {
            code,
            severity,
            message,
            file: file.map(str::to_string),
            line,
            target: None,
            files: usize::from(file.is_some()),
        });
    }

    fn at(
        &mut self,
        code: ProblemCode,
        message: String,
        file: &str,
        line: Option<usize>,
        target: Option<&str>,
    ) {
        let key = (code, target.unwrap_or_default().to_string());
        if let Some((at, last)) = self.seen.get_mut(&key) {
            if last != file {
                self.problems[*at].files += 1;
                *last = file.into();
            }
            return;
        }
        self.seen.insert(key, (self.problems.len(), file.into()));
        self.add(code, message, Some(file), line);
        if let Some(problem) = self.problems.last_mut() {
            problem.target = target.map(str::to_string);
        }
    }

    fn finish(mut self) -> Vec<Problem> {
        // Stable: inside each, the order they were found in.
        self.problems.sort_by_key(|p| (p.severity, p.code));
        self.problems
    }
}

fn line(text: &str, at: usize) -> usize {
    text.as_bytes()[..at]
        .iter()
        .filter(|b| **b == b'\n')
        .count()
        + 1
}

/// The site as visitors reach it.
struct Site<'a> {
    build: &'a Build,
    /// Real names by their name in lower case.
    lower: BTreeMap<String, &'a str>,
    links: Vec<Link<'a>>,
    /// `docs`: the folder is served there.
    base: String,
    /// The base the pages were made for, when it is another one.
    made_for: Option<String>,
    /// Addresses without a file show a page all the same.
    fallback: bool,
    /// Those `_redirects` answers.
    redirects: Vec<String>,
}

impl<'a> Site<'a> {
    fn new(build: &'a Build, options: &CheckOptions, found: &mut Found) -> Self {
        let mut links = Vec::new();
        for (path, text) in &build.files {
            match extension(name(path)) {
                Some("html" | "htm") => links::html(path, text, &mut links),
                Some("css") => links::css(path, text, 0, &mut links),
                Some("webmanifest") => links::manifest(path, text, &mut links),
                Some("json") if name(path) == "manifest.json" => {
                    links::manifest(path, text, &mut links);
                }
                Some("js" | "mjs") => links::local(path, text, &mut links),
                _ => {}
            }
        }
        let redirects: Vec<String> = build
            .text("_redirects")
            .into_iter()
            .flat_map(str::lines)
            .filter_map(|l| l.split_whitespace().next())
            .filter(|from| from.starts_with('/'))
            .map(str::to_string)
            .collect();
        let mut site = Self {
            build,
            lower: build
                .paths
                .iter()
                .map(|p| (p.to_lowercase(), p.as_str()))
                .collect(),
            links,
            base: String::new(),
            made_for: None,
            fallback: is_app(build),
            redirects,
        };
        let made_for = site.made_for();
        match &options.base_path {
            None => {
                // The host may well be set for it: worth a word, no more.
                if !made_for.is_empty() {
                    let message = format!(
                        "The pages look for their files under /{made_for}/: the site works at that path only."
                    );
                    found.at(
                        ProblemCode::WrongBasePath,
                        message,
                        "index.html",
                        None,
                        None,
                    );
                    if let Some(p) = found.problems.last_mut() {
                        p.severity = Severity::Warning;
                        p.target = Some(format!("/{made_for}/"));
                        p.file = None;
                        p.files = 0;
                    }
                }
                site.base = made_for;
            }
            Some(base) => {
                site.base = clean(base);
                if made_for != site.base && site.uses_absolute() {
                    let slashed = |b: &str| match b {
                        "" => "/".to_string(),
                        b => format!("/{b}/"),
                    };
                    let message = format!(
                        "The pages look for their files under {}, the site will be under {}: set the base path of the framework, then build again.",
                        slashed(&made_for),
                        slashed(&site.base)
                    );
                    found.add(ProblemCode::WrongBasePath, message, None, None);
                    if let Some(p) = found.problems.last_mut() {
                        p.target = Some(slashed(&made_for));
                    }
                    // Said once is enough: the rest is checked as it was made.
                    site.made_for = Some(made_for);
                }
            }
        }
        site
    }

    /// Files asked from the top of the domain.
    fn absolute(&self) -> impl Iterator<Item = String> {
        let files = self.links.iter().filter(|l| l.kind == Kind::File);
        files.filter_map(from_top)
    }

    fn uses_absolute(&self) -> bool {
        self.absolute().next().is_some()
    }

    /// The path most files are asked under, though it is not in the folder.
    fn made_for(&self) -> String {
        let mut votes: BTreeMap<String, usize> = BTreeMap::new();
        for path in self.absolute() {
            let whole = clean(&path);
            if self.build.paths.contains(&whole) {
                *votes.entry(String::new()).or_default() += 1;
                continue;
            }
            let mut rest = whole.as_str();
            while let Some((_, below)) = rest.split_once('/') {
                rest = below;
                if self.build.paths.contains(rest) {
                    let prefix = whole[..whole.len() - rest.len() - 1].to_string();
                    *votes.entry(prefix).or_default() += 1;
                    break;
                }
            }
        }
        let most = votes.into_iter().max_by_key(|(_, n)| *n);
        most.map_or(String::new(), |(prefix, _)| prefix)
    }

    fn follow(&self, link: &Link, found: &mut Found) {
        let url = link.url.as_str();
        let text = self.build.text(link.from).unwrap_or("");
        let mut say = |code, message: String| {
            found.at(
                code,
                message,
                link.from,
                Some(line(text, link.at)),
                Some(url),
            );
        };
        if let Some(rest) = url.split_once("://").map(|(_, r)| r) {
            let host = rest.split(['/', ':', '?', '#']).next().unwrap_or("");
            if matches!(host, "localhost" | "127.0.0.1" | "0.0.0.0" | "[") {
                // Shown to be read, in documentation: not something to call.
                if link.kind == Kind::Code && self.is_shown(url) {
                    return;
                }
                // Once for all its pages.
                let end = url.len() - rest.len() + rest.find('/').unwrap_or(rest.len());
                let url = &url[..end];
                let message =
                    format!("{url} is an address of your own machine: visitors cannot reach it.");
                found.at(
                    ProblemCode::LocalAddress,
                    message,
                    link.from,
                    Some(line(text, link.at)),
                    Some(url),
                );
            } else if link.kind == Kind::File && url.starts_with("http://") {
                say(
                    ProblemCode::InsecureFile,
                    format!("{url} is not in https: browsers block it, or try https instead."),
                );
            }
            return;
        }
        if link.kind == Kind::Code {
            return;
        }
        let Some(path) = self.resolve(link) else {
            return;
        };
        if self.exists(&path) {
            return;
        }
        let page = link.kind == Kind::Page && extension(name(&path)).is_none_or(|e| e == "html");
        if page && self.fallback || self.redirected(&path) {
            return;
        }
        let real = [
            path.clone(),
            format!("{path}.html"),
            join(&path, "index.html"),
        ]
        .iter()
        .find_map(|p| self.lower.get(&p.to_lowercase()).copied());
        if let Some(real) = real {
            let message = format!("{url} is named {real}: capital letters count on a web server.");
            say(ProblemCode::WrongCase, message);
        } else if link.kind == Kind::Page {
            say(
                ProblemCode::BrokenLink,
                format!("A link goes to {url}, which is not in the site."),
            );
        } else {
            say(
                ProblemCode::MissingFile,
                format!("{url} is used but is not in the site."),
            );
        }
    }

    fn is_shown(&self, text: &str) -> bool {
        let mut pages = self.build.files.iter();
        pages.any(|(p, t)| p.ends_with(".html") && t.contains(text))
    }

    /// The file an address of the site means, seen from the page it is in.
    /// `None`: out of this site, or known by the host only.
    fn resolve(&self, link: &Link) -> Option<String> {
        let path = links::path(&link.url);
        let base = self.made_for.as_ref().unwrap_or(&self.base);
        let full = match from_top(link) {
            Some(full) => full,
            None => join(&join(base, parent(link.from)), &path),
        };
        let (full, above) = links::flat(&full);
        // `../other/`: the site is made to be next to another one.
        if above && link.kind == Kind::Page {
            return None;
        }
        const HOSTS: &[&str] = &[".netlify", "_vercel", "cdn-cgi", "api", "__", ".well-known"];
        let first = full.split('/').next().unwrap_or("");
        if HOSTS.contains(&first) {
            return None;
        }
        if base.is_empty() {
            return Some(full);
        }
        // Above the base: another site of the same domain.
        crate::path::strip(&full, base).map(str::to_string)
    }

    fn exists(&self, path: &str) -> bool {
        let paths = &self.build.paths;
        paths.contains(path)
            || paths.contains(&join(path, "index.html"))
            || paths.contains(&join(path, "index.htm"))
            || paths.contains(&format!("{path}.html"))
    }

    fn redirected(&self, path: &str) -> bool {
        let given: Vec<&str> = path.split('/').collect();
        self.redirects.iter().any(|from| {
            let from = clean(from);
            let mut parts = from.split('/');
            let mut given = given.iter();
            loop {
                match (parts.next(), given.next()) {
                    (Some("*"), _) | (None, None) => return true,
                    (Some(p), Some(g)) if p == *g || p.starts_with(':') => {}
                    _ => return false,
                }
            }
        })
    }
}

/// The path from the top of the domain, when the page says it: `/a/b.js`, or
/// `b.js` after `<base href="/a/">`.
fn from_top(link: &Link) -> Option<String> {
    let path = links::path(&link.url);
    if link.url.contains("://") {
        return None;
    }
    if let Some(full) = path.strip_prefix('/') {
        return Some(full.to_string());
    }
    let base = links::path(link.base.as_deref()?);
    let folder = parent(base.strip_prefix('/')?);
    // `/a/` is a folder, `/a` a file at the top.
    Some(join(folder, &path))
}

/// One page that shows every address itself, once its code runs.
fn is_app(build: &Build) -> bool {
    let pages = build.paths.iter().filter(|p| {
        extension(name(p)).is_some_and(|e| e.starts_with("htm"))
            && !matches!(p.as_str(), "404.html" | "200.html")
    });
    let same = |a: &str| build.text(a).is_some() && build.text(a) == build.text("index.html");
    build.paths.contains("200.html") || same("404.html") || pages.count() == 1
}

/// A text to show, without what is secret in it.
pub fn hide_secrets(text: &str) -> String {
    let mut out = text.to_string();
    let mut found = secrets::find(text);
    // From the end, so that the places before stay right.
    found.sort_by_key(|s| std::cmp::Reverse(s.at));
    for secret in found {
        let end = secret.at + secret.length;
        if end <= out.len() {
            out.replace_range(secret.at..end, &secret.shown);
        }
    }
    out
}

/// `{ "icons": [{ "src": "/icon.png" }] }`
fn manifest_files(contents: &str) -> Vec<String> {
    let Some(manifest) = text::json(contents) else {
        return Vec::new();
    };
    ["icons", "screenshots"]
        .iter()
        .filter_map(|k| manifest[*k].as_array())
        .flatten()
        .filter_map(|i| i["src"].as_str())
        .map(str::to_string)
        .collect()
}
