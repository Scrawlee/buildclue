//! `sitescout [folder]`: how to build the project of a folder.

use sitescout::{Detection, Options, Tree, detect_all};
use std::process::ExitCode;

const HELP: &str = "\
Finds how to build a web project. Nothing is executed.

Usage: sitescout [options] [folder]

Options:
  --json           Print JSON (an object, or a list with --all)
  --all            Every site found, not only the best one
  --root <folder>  Look at this folder of the project only
  --node <list>    Node majors available, preferred first (24,26,22)
  -h, --help       This help
  -V, --version    The version

Exits with 1 when no site is found.";

fn main() -> ExitCode {
    match run() {
        Ok(found) => ExitCode::from(u8::from(!found)),
        Err(message) => {
            eprintln!("sitescout: {message}");
            ExitCode::from(2)
        }
    }
}

fn run() -> Result<bool, String> {
    let mut options = Options::default();
    let (mut json, mut all, mut folder) = (false, false, None);
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "--json" => json = true,
            "--all" => all = true,
            "--root" => options.root = Some(value()?),
            "--node" => {
                options.node_versions = value()?
                    .split(',')
                    .map(|v| {
                        v.trim()
                            .parse()
                            .map_err(|_| format!("not a Node major: {v}"))
                    })
                    .collect::<Result<_, _>>()?;
            }
            "-h" | "--help" => {
                println!("{HELP}");
                return Ok(true);
            }
            "-V" | "--version" => {
                println!("{}", env!("CARGO_PKG_VERSION"));
                return Ok(true);
            }
            a if a.starts_with('-') => return Err(format!("unknown option {a} (see --help)")),
            _ if folder.is_some() => return Err("one folder at a time (see --help)".into()),
            _ => folder = Some(arg),
        }
    }
    let folder = folder.unwrap_or_else(|| ".".into());
    let tree = Tree::read_dir(&folder).map_err(|e| format!("{folder}: {e}"))?;
    let mut found = detect_all(&tree, &options);
    if !all {
        found.truncate(1);
    }
    if json {
        let out = if all {
            serde_json::to_string_pretty(&found)
        } else {
            serde_json::to_string_pretty(&found.first())
        };
        println!("{}", out.map_err(|e| e.to_string())?);
    } else if found.is_empty() {
        println!("No site found.");
    } else {
        let texts: Vec<String> = found.iter().map(describe).collect();
        println!("{}", texts.join("\n"));
    }
    Ok(!found.is_empty())
}

fn describe(d: &Detection) -> String {
    let folder = |f: &str| if f.is_empty() { "." } else { f }.to_string();
    let mut out = format!("{}\n", d.framework.name);
    let mut line = |label: &str, value: Option<String>| {
        if let Some(v) = value {
            out.push_str(&format!("  {label:<9}{v}\n"));
        }
    };
    line("folder", Some(folder(&d.root_dir)));
    line("install", d.install_command.clone());
    line("build", d.build_command.clone());
    line("output", d.output_dir.as_deref().map(folder));
    line("node", d.node_version.map(|v| v.to_string()));
    line("base", d.base_path.clone());
    let address = |d: &sitescout::Dev| match &d.url {
        Some(url) => format!("{}  ({url})", d.command),
        None => d.command.clone(),
    };
    line("dev", d.dev.as_ref().map(address));
    for t in &d.tests {
        line("test", Some(format!("{}  ({})", t.command, t.name)));
    }
    let missing: Vec<&str> = d
        .env
        .iter()
        .filter(|v| !v.has_example)
        .map(|v| v.name.as_str())
        .collect();
    line("env", (!missing.is_empty()).then(|| missing.join(", ")));
    line("from", d.hosting_file.clone());
    for w in &d.warnings {
        line("warning", Some(w.message.clone()));
        if let Some(fix) = &w.fix {
            line("fix", fix.command.clone());
            if let (Some(file), Some(code)) = (&fix.file, &fix.code) {
                line("fix", Some(format!("{file}: {}", code.replace('\n', "; "))));
            }
        }
    }
    out
}
