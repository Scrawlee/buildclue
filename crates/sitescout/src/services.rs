//! What runs beside a site on a developer's machine: the database, the API...
//! as the project's Docker Compose file says.

use crate::model::{Detection, Service};
use crate::path::{ancestors, join, normalize, strip};
use crate::shell::quote;
use crate::tree::Tree;
use crate::yaml;
use serde_json::Value;

/// In the order Docker looks for them.
pub const FILES: &[&str] = &[
    "compose.yaml",
    "compose.yml",
    "docker-compose.yaml",
    "docker-compose.yml",
];

/// The services of the closest file, without the site itself.
pub fn find(tree: &Tree, d: &Detection) -> Vec<Service> {
    let found = std::iter::once(d.project_dir.as_str())
        .chain(ancestors(&d.project_dir))
        .find_map(|dir| tree.first(dir, FILES).map(|(file, text)| (dir, file, text)));
    let Some((dir, file, text)) = found else {
        return Vec::new();
    };
    let compose = yaml::parse(text);
    let Some(services) = compose["services"].as_object() else {
        return Vec::new();
    };
    let docker = match (dir == d.root_dir, strip(dir, &d.root_dir)) {
        (true, _) => "docker compose".to_string(),
        (_, Some(below)) => format!("docker compose -f {}", quote(&join(below, file))),
        _ => {
            let up = strip(&d.root_dir, dir).unwrap_or("").split('/').count();
            format!("docker compose -f {}{file}", "../".repeat(up))
        }
    };
    services
        .iter()
        .filter(|(_, s)| s.is_object())
        // Not started unless asked for.
        .filter(|(_, s)| s["profiles"].as_array().is_none_or(Vec::is_empty))
        .filter(|(_, s)| !is_site(s, dir, d))
        .map(|(name, s)| Service {
            name: name.clone(),
            image: s["image"].as_str().map(variables),
            port: s["ports"].as_array().and_then(|p| p.iter().find_map(port)),
            command: format!("{docker} up -d {}", quote(name)),
            file: join(dir, file),
        })
        .collect()
}

/// Built from the folder of the site.
fn is_site(service: &Value, dir: &str, d: &Detection) -> bool {
    let build = &service["build"];
    let context = build.as_str().or_else(|| match build {
        Value::Object(b) => Some(b.get("context").and_then(Value::as_str).unwrap_or(".")),
        _ => None,
    });
    context.is_some_and(|c| {
        normalize(&join(dir, c)).is_some_and(|c| {
            // The whole repository, but another project's Dockerfile.
            let file = build["dockerfile"].as_str().unwrap_or("");
            let other = file.contains('/')
                && normalize(&join(&c, file)).is_some_and(|f| strip(&f, &d.project_dir).is_none());
            (c == d.project_dir || c == d.root_dir) && !other
        })
    })
}

/// The port of the machine: `8080:80`, `127.0.0.1:8080:80/tcp`, `published: 8080`.
fn port(raw: &Value) -> Option<u16> {
    let published = match raw {
        // Alone, it is the port of the container: the machine's is random.
        Value::String(s) => {
            let s = variables(s);
            let (before, _) = s.rsplit_once(':')?;
            before.rsplit(':').next()?.to_string()
        }
        Value::Object(o) => match o.get("published")? {
            Value::String(s) => variables(s),
            other => other.to_string(),
        },
        _ => return None,
    };
    // A range: its first one.
    published.split('-').next()?.parse().ok()
}

/// `${PORT:-5432}` is 5432 when nothing else is said.
fn variables(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once("${") {
        out.push_str(before);
        let Some((inside, after)) = after.split_once('}') else {
            return out;
        };
        let default = inside.split_once(":-").or_else(|| inside.split_once('-'));
        out.push_str(default.map_or("", |(_, d)| d));
        rest = after;
    }
    out + rest
}
