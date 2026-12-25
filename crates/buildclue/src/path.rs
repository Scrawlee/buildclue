//! Paths of a tree: relative, `/` between folders, `""` for the top.

pub fn name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

pub fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(dir, _)| dir)
}

pub fn depth(dir: &str) -> usize {
    dir.split('/').filter(|s| !s.is_empty()).count()
}

/// The folders above `dir`, the closest first, down to `""`.
pub fn ancestors(dir: &str) -> impl Iterator<Item = &str> {
    std::iter::successors(above(dir), |d| above(d))
}

fn above(dir: &str) -> Option<&str> {
    (!dir.is_empty()).then(|| parent(dir))
}

/// `a/b` and `./c/` → `a/b/c`.
pub fn join(dir: &str, rel: &str) -> String {
    let rel = rel.trim_start_matches("./").trim_end_matches('/');
    match (dir, rel) {
        ("", _) => rel.to_string(),
        (_, "" | ".") => dir.to_string(),
        _ => format!("{dir}/{rel}"),
    }
}

/// `a/./b/../c` → `a/c`; `None` when it leaves the top.
pub fn normalize(path: &str) -> Option<String> {
    let mut out: Vec<&str> = Vec::new();
    for segment in path.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                out.pop()?;
            }
            s => out.push(s),
        }
    }
    Some(out.join("/"))
}

/// The same, keeping the `..` that leave the top: `./a/../../b/` → `../b`.
pub fn tidy(path: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    for segment in path.split('/') {
        match segment {
            "" | "." => {}
            ".." if out.last().is_some_and(|s| *s != "..") => {
                out.pop();
            }
            s => out.push(s),
        }
    }
    out.join("/")
}

/// `path` seen from `dir`, when it is inside.
pub fn strip<'a>(path: &'a str, dir: &str) -> Option<&'a str> {
    if dir.is_empty() {
        return Some(path);
    }
    let rest = path.strip_prefix(dir)?;
    if rest.is_empty() {
        Some("")
    } else {
        rest.strip_prefix('/')
    }
}

/// Workspace globs: `packages/*`, `apps/**`, `{a,b}/*`, `web`.
pub fn glob(pattern: &str, path: &str) -> bool {
    if let Some((before, rest)) = pattern.split_once('{')
        && let Some((choices, after)) = rest.split_once('}')
    {
        return choices
            .split(',')
            .any(|c| glob(&format!("{before}{c}{after}"), path));
    }
    let pattern: Vec<&str> = pattern
        .trim_start_matches("./")
        .trim_end_matches('/')
        .split('/')
        .collect();
    let path: Vec<&str> = path.split('/').collect();
    segments(&pattern, &path)
}

fn segments(pattern: &[&str], path: &[&str]) -> bool {
    match (pattern.split_first(), path.split_first()) {
        (None, None) => true,
        (Some((&"**", rest)), _) => {
            segments(rest, path)
                || path
                    .split_first()
                    .is_some_and(|(_, p)| segments(pattern, p))
        }
        (Some((p, rest)), Some((s, path))) => segment(p, s) && segments(rest, path),
        _ => false,
    }
}

fn segment(pattern: &str, text: &str) -> bool {
    match pattern.split_once('*') {
        None => pattern == text,
        Some((before, after)) => text.strip_prefix(before).is_some_and(|rest| {
            (0..=rest.len())
                .filter(|i| rest.is_char_boundary(*i))
                .any(|i| segment(after, &rest[i..]))
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths() {
        assert_eq!(join("a", "./b/"), "a/b");
        assert_eq!(join("a", "."), "a");
        assert_eq!(normalize("a/b/../c").as_deref(), Some("a/c"));
        assert_eq!(normalize("../c"), None);
        assert_eq!(tidy("./a/../../b/"), "../b");
        assert_eq!(tidy("a/../b"), "b");
        assert_eq!(strip("a/b", "a"), Some("b"));
        assert_eq!(strip("ab/c", "a"), None);
        assert_eq!(ancestors("a/b/c").collect::<Vec<_>>(), ["a/b", "a", ""]);
        assert_eq!(ancestors("").count(), 0);
    }

    #[test]
    fn globs() {
        assert!(glob("packages/*", "packages/web"));
        assert!(!glob("packages/*", "packages/web/demo"));
        assert!(glob("apps/**", "apps/a/b"));
        assert!(glob("./site", "site"));
        assert!(glob("{apps,libs}/*", "libs/x"));
        assert!(glob("packages/app-*", "packages/app-web"));
        assert!(!glob("packages/app-*", "packages/lib"));
    }
}
