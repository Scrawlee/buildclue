//! Redirects and headers. Each host has a file and a syntax of its own: they
//! come out in one, the one of `_redirects` files.
//!
//! In an address, `:name` is one folder or file and `*` is everything, `/`
//! included; `:splat` puts back what `*` was.

use crate::model::{Detection, HeaderRule, Redirect, WarningCode};
use crate::path::{join, parent};
use crate::text;
use crate::tree::Tree;
use serde_json::Value;
use std::collections::BTreeMap;

/// Published with the site.
pub const FILES: &[&str] = &["_redirects", "_headers"];

/// Where the files that are published as they are usually wait.
pub const FOLDERS: &[&str] = &["public", "static", "src"];

/// `(js|css)` makes one rule each: not more than this.
const MAX_CHOICES: usize = 50;

#[derive(Default)]
struct Rules {
    /// The one being read last.
    files: Vec<String>,
    redirects: Vec<Redirect>,
    headers: Vec<HeaderRule>,
    /// Where the first ones were.
    redirects_file: Option<String>,
    headers_file: Option<String>,
    /// How many rules of each file have no equivalent.
    ignored: BTreeMap<String, usize>,
}

/// Adds the rules of the host the project is written for.
pub fn read(tree: &Tree, d: &mut Detection) {
    let host = d.hosting_file.clone().unwrap_or_default();
    let mut dirs = vec![parent(&host), d.project_dir.as_str()];
    if host.is_empty() {
        dirs.remove(0);
    }
    dirs.dedup();
    let mut found: Vec<Rules> = Vec::new();
    for dir in dirs {
        let readers = [netlify, vercel, firebase];
        found.extend(readers.iter().filter_map(|read| read(tree, dir, d)));
    }
    found.retain(|r| !r.redirects.is_empty() || !r.headers.is_empty() || !r.ignored.is_empty());
    // Stable: without a hosting file, the order above.
    found.sort_by_key(|r| !r.files.contains(&host));
    let Some(rules) = found.into_iter().next() else {
        return;
    };
    if let Some(file) = rules.redirects_file {
        d.source("redirects", file);
    }
    if let Some(file) = rules.headers_file {
        d.source("headers", file);
    }
    for (file, count) in rules.ignored {
        let message = match count {
            1 => format!("One rule of {file} is left out: only that host can follow it."),
            n => format!("{n} rules of {file} are left out: only that host can follow them."),
        };
        d.warn(WarningCode::RuleIgnored, message);
    }
    d.redirects = rules.redirects;
    d.headers = rules.headers;
}

impl Rules {
    /// What comes next is in this file.
    fn open(&mut self, file: String) {
        self.files.push(file);
    }

    fn file(&self) -> String {
        self.files.last().cloned().unwrap_or_default()
    }

    fn ignore(&mut self, count: usize) {
        if count > 0 {
            *self.ignored.entry(self.file()).or_default() += count;
        }
    }

    /// Keeps the rules, or counts one that has no equivalent.
    fn redirect(&mut self, rules: Option<Vec<Redirect>>) {
        let file = self.file();
        match rules {
            Some(rules) => {
                self.redirects.extend(rules);
                self.redirects_file.get_or_insert(file);
            }
            None => self.ignore(1),
        }
    }

    fn header(&mut self, paths: Option<Vec<String>>, values: BTreeMap<String, String>) {
        let (file, all) = (self.file(), values.len());
        let values: BTreeMap<String, String> =
            values.into_iter().filter(|(n, _)| !is_secret(n)).collect();
        match paths {
            Some(_) if all == 0 => {}
            Some(paths) if all == values.len() => {
                self.headers_file.get_or_insert(file);
                self.headers
                    .extend(paths.into_iter().map(|path| HeaderRule {
                        path,
                        values: values.clone(),
                    }));
            }
            _ => self.ignore(1),
        }
    }
}

/// Passwords of protected pages: not headers of an answer, and not to be shown.
fn is_secret(header: &str) -> bool {
    ["basic-auth", "authorization", "cookie"].contains(&header.to_ascii_lowercase().as_str())
}

/// Netlify and Cloudflare: `_redirects`, `_headers` and `netlify.toml`.
fn netlify(tree: &Tree, dir: &str, d: &Detection) -> Option<Rules> {
    let mut rules = Rules::default();
    let output = d.output_dir.as_deref().unwrap_or("");
    let published = |file: &str| {
        std::iter::once(join(&d.root_dir, output))
            .chain(FOLDERS.iter().map(|f| join(&d.project_dir, f)))
            .chain([d.project_dir.clone()])
            .find_map(|folder| Some((join(&folder, file), tree.text(&folder, file)?)))
    };
    // Cloudflare applies every redirect, Netlify only where there is no file.
    let cloudflare = wrangler(tree, dir);
    if let Some((file, text)) = published("_redirects") {
        rules.open(file);
        for line in text.lines() {
            redirect_line(line, cloudflare.is_some(), &mut rules);
        }
    }
    if let Some((file, text)) = published("_headers") {
        rules.open(file);
        header_lines(text, &mut rules);
    }
    if let Some((file, config)) = cloudflare
        && config["assets"]["not_found_handling"] == "single-page-application"
    {
        rules.open(join(dir, file));
        rules.redirect(Some(vec![rewrite("/*", "/index.html")]));
    }
    if let Some(t) = tree.text(dir, "netlify.toml").and_then(text::toml) {
        rules.open(join(dir, "netlify.toml"));
        for r in list(&t["redirects"]) {
            rules.redirect(netlify_redirect(r));
        }
        for h in list(&t["headers"]) {
            let path = h["for"].as_str().and_then(address).map(|p| vec![p]);
            let values = h["values"].as_object().into_iter().flatten();
            let values = values.map(|(name, v)| {
                let text = v.as_str().map_or_else(|| v.to_string(), str::to_string);
                // On several lines, for long ones.
                let lines: Vec<&str> = text.split('\n').map(str::trim).collect();
                (name.clone(), lines.join(" ").trim().to_string())
            });
            rules.header(path, values.collect());
        }
    }
    Some(rules)
}

fn wrangler(tree: &Tree, dir: &str) -> Option<(&'static str, Value)> {
    ["wrangler.jsonc", "wrangler.json"]
        .into_iter()
        .find_map(|f| Some((f, tree.json(dir, f)?)))
        .or_else(|| {
            let t = text::toml(tree.text(dir, "wrangler.toml")?)?;
            Some(("wrangler.toml", t))
        })
}

fn rewrite(from: &str, to: &str) -> Redirect {
    Redirect {
        from: from.into(),
        to: to.into(),
        status: 200,
        force: false,
    }
}

/// `from to`, `from to 302!`, `from id=:id to 301 Country=fr`
fn redirect_line(line: &str, always: bool, rules: &mut Rules) {
    let line = line.split(" #").next().unwrap_or("").trim();
    if line.is_empty() || line.starts_with('#') {
        return;
    }
    let mut words = line.split_whitespace();
    let from = words.next().unwrap_or("");
    let mut read = || {
        let to = words.next().filter(|to| is_target(to))?;
        let (status, force) = match words.next() {
            None => (301, always),
            Some(s) => (
                s.trim_end_matches('!').parse().ok()?,
                always || s.ends_with('!'),
            ),
        };
        // For some visitors only: a country, a language, a role.
        if words.next().is_some() {
            return None;
        }
        redirect(address(from)?, to.into(), status, force)
    };
    let rule = read();
    rules.redirect(rule.map(|r| vec![r]));
}

fn netlify_redirect(r: &Value) -> Option<Vec<Redirect>> {
    let depends = ["query", "conditions", "headers", "signed"];
    if depends.iter().any(|k| !r[*k].is_null()) {
        return None;
    }
    let status = match &r["status"] {
        Value::Null => 301,
        s => s.as_u64()?.try_into().ok()?,
    };
    let from = address(r["from"].as_str()?)?;
    let force = r["force"].as_bool().unwrap_or(false);
    let to = r["to"].as_str()?.to_string();
    Some(vec![redirect(from, to, status, force)?])
}

/// A page of the site or another address, not a function of the host.
fn is_target(to: &str) -> bool {
    (to.starts_with('/') || to.starts_with("https://") || to.starts_with("http://"))
        && !to.starts_with("/.netlify/")
}

fn redirect(from: String, to: String, status: u16, force: bool) -> Option<Redirect> {
    // What `*` stands for goes to the end of the address.
    let ends = from.find('*').is_none_or(|at| at + 1 == from.len());
    (ends && is_target(&to) && (200..600).contains(&status)).then_some(Redirect {
        from,
        to,
        status,
        force,
    })
}

/// An address of the site, not of another domain.
fn address(from: &str) -> Option<String> {
    from.starts_with('/').then(|| from.to_string())
}

/// An address on a line, its headers indented below.
fn header_lines(text: &str, rules: &mut Rules) {
    let mut current: Option<(String, BTreeMap<String, String>)> = None;
    for line in text.lines().chain(["/"]) {
        let said = line.trim();
        if said.is_empty() || said.starts_with('#') {
            continue;
        }
        if line.starts_with([' ', '\t']) {
            let Some((_, values)) = &mut current else {
                continue;
            };
            let Some((name, value)) = said.split_once(':') else {
                // `! Name` takes a header away.
                rules.ignore(1);
                continue;
            };
            // The same name twice: both values.
            values
                .entry(name.trim().into())
                .and_modify(|v| {
                    v.push_str(", ");
                    v.push_str(value.trim());
                })
                .or_insert_with(|| value.trim().into());
        } else if let Some((path, values)) = current.replace((said.into(), BTreeMap::new()))
            && !values.is_empty()
        {
            rules.header(address(&path).map(|p| vec![p]), values);
        }
    }
}

fn list(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

/// `[{ "key": "X-Frame-Options", "value": "DENY" }]`
fn pairs(value: &Value) -> BTreeMap<String, String> {
    list(value)
        .filter_map(|h| Some((h["key"].as_str()?.into(), h["value"].as_str()?.into())))
        .collect()
}

fn vercel(tree: &Tree, dir: &str, _: &Detection) -> Option<Rules> {
    let v = tree.json(dir, "vercel.json")?;
    let mut rules = Rules::default();
    rules.open(join(dir, "vercel.json"));
    // The syntax before `redirects` and `rewrites`.
    rules.ignore(list(&v["routes"]).count());
    let everyone = |r: &Value| r["has"].is_null() && r["missing"].is_null();
    let read = |r: &Value, status: u16, force: bool| {
        let to = r["destination"].as_str().filter(|_| everyone(r))?;
        vercel_paths(r["source"].as_str()?)?
            .into_iter()
            .map(|p| redirect(p.path.clone(), p.fill(to)?, status, force))
            .collect()
    };
    for r in list(&v["redirects"]) {
        let usual = match r["permanent"].as_bool() {
            Some(false) => 307,
            _ => 308,
        };
        let status = r["statusCode"].as_u64().and_then(|s| s.try_into().ok());
        rules.redirect(read(r, status.unwrap_or(usual), true));
    }
    // By moment: `{ "beforeFiles": [], "afterFiles": [], "fallback": [] }`.
    let groups = ["beforeFiles", "afterFiles", "fallback"];
    for r in list(&v["rewrites"]) {
        rules.redirect(read(r, 200, false));
    }
    for (group, r) in groups
        .iter()
        .flat_map(|g| list(&v["rewrites"][*g]).map(move |r| (*g, r)))
    {
        rules.redirect(read(r, 200, group == "beforeFiles"));
    }
    for h in list(&v["headers"]) {
        let paths = h["source"]
            .as_str()
            .filter(|_| everyone(h))
            .and_then(vercel_paths);
        let paths = paths.map(|p| p.into_iter().map(|p| p.path).collect());
        rules.header(paths, pairs(&h["headers"]));
    }
    Some(rules)
}

/// An address in the common syntax, and what its parts are called in the one
/// it comes from.
#[derive(Clone, Default)]
struct Path {
    path: String,
    /// `$1` → `:splat`
    names: Vec<(String, String)>,
    groups: usize,
}

impl Path {
    /// The destination, with the names of the common syntax.
    fn fill(&self, to: &str) -> Option<String> {
        let mut out = String::new();
        let mut rest = to;
        while let Some(at) = rest.find([':', '$']) {
            out.push_str(&rest[..at]);
            rest = &rest[at..];
            let end = rest[1..]
                .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                .map_or(rest.len(), |i| i + 1);
            let word = &rest[..end];
            rest = &rest[end..];
            // `https://` and `:8080` are not names.
            if word.len() == 1 || word[..2].starts_with(':') && word.as_bytes()[1].is_ascii_digit()
            {
                out.push_str(word);
                continue;
            }
            let (_, value) = self.names.iter().find(|(n, _)| n == word)?;
            out.push_str(value);
            rest = rest.strip_prefix(['*', '+']).unwrap_or(rest);
        }
        Some(out + rest)
    }

    fn part(&mut self, called: String, unnamed: bool, everything: bool) {
        let now = match (everything, unnamed) {
            (true, _) => ":splat".to_string(),
            (_, true) => format!(":part{}", self.groups),
            _ => called.clone(),
        };
        self.path.push_str(if everything { "*" } else { &now });
        self.names.push((called, now));
    }
}

/// `/blog/:slug`, `/docs/:path*`, `/(.*)`, `/(a|b)/:id`. `None`: a pattern
/// that has no equivalent, such as `/((?!api).*)`.
fn vercel_paths(source: &str) -> Option<Vec<Path>> {
    if !source.starts_with('/') {
        return None;
    }
    let mut out = vec![Path::default()];
    let mut rest = source;
    while let Some(c) = rest.chars().next() {
        let mut called = None;
        if c == ':' {
            let end = rest[1..]
                .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                .map_or(rest.len(), |i| i + 1);
            called = Some(rest[..end].to_string()).filter(|n| n.len() > 1);
            called.as_ref()?;
            rest = &rest[end..];
        }
        let mut pattern = None;
        if rest.starts_with('(') {
            let end = rest.find(')')?;
            pattern = Some(&rest[1..end]);
            rest = &rest[end + 1..];
        }
        if called.is_none() && pattern.is_none() {
            let skip = if c == '\\' { 1 } else { 0 };
            if matches!(c, '{' | '}' | '*' | '+' | '?' | '[' | '|' | '^' | '$') {
                return None;
            }
            let c = rest[skip..].chars().next()?;
            out.iter_mut().for_each(|p| p.path.push(c));
            rest = &rest[skip + c.len_utf8()..];
            continue;
        }
        let many = rest.starts_with(['*', '+']);
        if many {
            rest = &rest[1..];
        }
        if rest.starts_with('?') {
            return None;
        }
        out.iter_mut().for_each(|p| p.groups += 1);
        let unnamed = called.is_none();
        let called = |p: &Path| called.clone().unwrap_or(format!("${}", p.groups));
        match pattern {
            None | Some(".*" | ".+") => {
                let everything = many || pattern.is_some();
                for p in &mut out {
                    p.part(called(p), unnamed, everything);
                }
            }
            Some("[^/]+" | "[^/]*") if !many => {
                for p in &mut out {
                    p.part(called(p), unnamed, false);
                }
            }
            Some(choices) if !many => {
                let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '|' | '-' | '_');
                if !choices.chars().all(plain) {
                    return None;
                }
                let choices: Vec<&str> = choices.split('|').collect();
                out = out
                    .iter()
                    .flat_map(|p| {
                        choices.iter().map(move |choice| {
                            let mut p = p.clone();
                            p.path.push_str(choice);
                            let called = called(&p);
                            p.names.push((called, choice.to_string()));
                            p
                        })
                    })
                    .take(MAX_CHOICES + 1)
                    .collect();
            }
            Some(_) => return None,
        }
    }
    (out.len() <= MAX_CHOICES).then_some(out)
}

fn firebase(tree: &Tree, dir: &str, _: &Detection) -> Option<Rules> {
    let v = tree.json(dir, "firebase.json")?;
    let hosting = match &v["hosting"] {
        // One entry per site.
        Value::Array(sites) => sites.first()?,
        one => one,
    };
    let mut rules = Rules::default();
    rules.open(join(dir, "firebase.json"));
    let read = |r: &Value, status: u16, force: bool| {
        // Without a destination: a function, a container.
        let to = r["destination"].as_str()?;
        firebase_paths(r["source"].as_str()?)?
            .into_iter()
            .map(|p| redirect(p.path.clone(), p.fill(to)?, status, force))
            .collect()
    };
    for r in list(&hosting["redirects"]) {
        let status = r["type"].as_u64().and_then(|s| s.try_into().ok());
        rules.redirect(read(r, status.unwrap_or(301), true));
    }
    for r in list(&hosting["rewrites"]) {
        rules.redirect(read(r, 200, false));
    }
    for h in list(&hosting["headers"]) {
        let paths = h["source"].as_str().and_then(firebase_paths);
        let paths = paths.map(|p| p.into_iter().map(|p| p.path).collect());
        rules.header(paths, pairs(&h["headers"]));
    }
    Some(rules)
}

/// `**`, `/blog/*`, `/post/:id`, `/old/:rest*`, `**/*.@(jpg|png)`, `/a{,/**}`
fn firebase_paths(source: &str) -> Option<Vec<Path>> {
    choices(source)?
        .into_iter()
        .map(|glob| {
            // `**/*.js`: a file of any folder.
            let glob = glob.trim_start_matches('/').replace("**/*", "**");
            let mut p = Path::default();
            for part in glob.split('/') {
                p.path.push('/');
                p.groups += 1;
                let named = part.strip_prefix(':');
                let word = |n: &str| n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
                match (part, named) {
                    ("*", _) => p.part(format!("${}", p.groups), true, false),
                    (_, Some(n)) if n.ends_with('*') && word(&n[..n.len() - 1]) => {
                        p.part(part[..part.len() - 1].into(), false, true);
                    }
                    (_, Some(n)) if word(n) => p.part(part.into(), false, false),
                    _ => {
                        let text = part.replace("**", "\0");
                        if text.contains(['*', '?', '[', ']', '(', ')', '!', '+', '|', ':']) {
                            return None;
                        }
                        p.path.push_str(&text.replace('\0', "*"));
                    }
                }
            }
            Some(p)
        })
        .collect()
}

/// `a.@(b|c)` and `a.{b,c}` → `a.b`, `a.c`.
fn choices(glob: &str) -> Option<Vec<String>> {
    let mut out = Vec::new();
    let mut left = vec![glob.to_string()];
    while let Some(glob) = left.pop() {
        if out.len() + left.len() > MAX_CHOICES {
            return None;
        }
        let at = ["@(", "{"].iter().filter_map(|o| Some((glob.find(o)?, *o)));
        let Some((start, open)) = at.min() else {
            out.push(glob);
            continue;
        };
        let (close, between) = if open == "{" { ('}', ',') } else { (')', '|') };
        let inside = start + open.len();
        let end = inside + glob[inside..].find(close)?;
        // The last one is taken first.
        for choice in glob[inside..end].split(between).rev() {
            left.push(format!("{}{choice}{}", &glob[..start], &glob[end + 1..]));
        }
    }
    Some(out)
}
