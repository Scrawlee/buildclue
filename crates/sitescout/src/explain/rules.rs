//! The failures that are known, the ones that cause others first.

use super::log::{Log, after, between, quoted, run};
use super::{Cause, CauseCode as Code};

pub const ALL: &[fn(&Log) -> Option<Cause>] = &[
    memory,
    disk,
    package_manager,
    lockfile_outdated,
    lockfile_missing,
    access,
    conflict,
    version,
    package_not_found,
    version_not_found,
    project_file,
    platform_package,
    native_build,
    openssl,
    script,
    command,
    hugo,
    python,
    mkdocs,
    ruby,
    env_variable,
    module_format,
    import,
    export,
    types,
    lint,
    warnings_as_errors,
    browser_only,
    not_static,
    links,
    syntax,
    network,
    permission,
    page,
];

fn memory(log: &Log) -> Option<Cause> {
    let heap = ["heap out of memory", "Reached heap limit"];
    if let Some(at) = log.any(&heap) {
        let message = "Node ran out of memory. Give it more, if the machine has it.";
        let mut cause = log.cause(at, Code::OutOfMemory, message);
        cause.fix = Some(run("export NODE_OPTIONS=--max-old-space-size=4096"));
        return Some(cause);
    }
    let (at, ()) = log.find(|l| {
        let killed = l.trim() == "Killed" || l.trim_end().ends_with(" Killed");
        let codes = [
            "exit 137",
            "code 137",
            "code: 137",
            "status 137",
            "SIGKILL",
            "OOMKilled",
        ];
        (killed || codes.iter().any(|c| l.contains(c))).then_some(())
    })?;
    let message = "The machine stopped the build, almost always because it ran out of memory: use one with more, or build fewer things at once.";
    Some(log.cause(at, Code::OutOfMemory, message))
}

fn disk(log: &Log) -> Option<Cause> {
    let (at, ()) = log.find(|l| {
        let full = l.contains("ENOSPC") || l.contains("No space left on device");
        (full && !l.contains("watch")).then_some(())
    })?;
    Some(log.cause(at, Code::DiskFull, "The disk is full."))
}

fn package_manager(log: &Log) -> Option<Cause> {
    let texts = [
        "This project is configured to use ",
        "ERR_PNPM_OTHER_PM_EXPECTED",
        "ERR_PNPM_BAD_PM_VERSION",
        "Unsupported URL Type \"workspace:\"",
        "Cannot find matching keyid",
    ];
    let at = log.any(&texts)?;
    let line = &log.lines[at];
    let message = if line.contains("workspace:") {
        "The project uses workspace: versions, which npm does not know: install it with pnpm, Yarn or Bun.".to_string()
    } else if line.contains("keyid") {
        "This Corepack is too old to trust recent versions of package managers: update it.".into()
    } else {
        match after(line, "configured to use ").and_then(|r| r.split([' ', '.']).next()) {
            Some(name) if !name.is_empty() => {
                format!("The project is made for {name}: install it with that package manager.")
            }
            _ => "The packageManager field of package.json asks for another package manager, or another version of it.".into(),
        }
    };
    let mut cause = log.cause(at, Code::WrongPackageManager, message);
    if line.contains("keyid") {
        cause.fix = Some(run("npm install -g corepack@latest"));
    }
    Some(cause)
}

fn lockfile_outdated(log: &Log) -> Option<Cause> {
    let known = [
        ("json are in sync", "package-lock.json", "npm install"),
        (
            "ERR_PNPM_OUTDATED_LOCKFILE",
            "pnpm-lock.yaml",
            "pnpm install --no-frozen-lockfile",
        ),
        (
            "Your lockfile needs to be updated",
            "yarn.lock",
            "yarn install",
        ),
        ("YN0028", "yarn.lock", "yarn install --no-immutable"),
        (
            "lockfile had changes, but lockfile is frozen",
            "bun.lock",
            "bun install",
        ),
    ];
    let (at, (file, command)) = log.find(|l| {
        let found = known.iter().find(|(text, _, _)| l.contains(text));
        found.map(|(_, file, command)| (*file, *command))
    })?;
    let message = format!(
        "{file} is not up to date with package.json. Run {command} on your machine and commit {file}."
    );
    let mut cause = log.cause(at, Code::LockfileOutdated, message);
    cause.fix = Some(run(command));
    Some(cause)
}

fn lockfile_missing(log: &Log) -> Option<Cause> {
    let known = [
        (
            "can only install with an existing package-lock.json",
            "package-lock.json",
            "npm install",
        ),
        ("ERR_PNPM_NO_LOCKFILE", "pnpm-lock.yaml", "pnpm install"),
    ];
    let (at, (file, command)) = log.find(|l| {
        let found = known.iter().find(|(text, _, _)| l.contains(text));
        found.map(|(_, file, command)| (*file, *command))
    })?;
    let message = format!("There is no {file}. Run {command} on your machine and commit {file}.");
    let mut cause = log.cause(at, Code::LockfileMissing, message);
    cause.fix = Some(run(command));
    Some(cause)
}

fn access(log: &Log) -> Option<Cause> {
    let git = [
        "Permission denied (publickey",
        "could not read Username for",
        "Authentication failed for 'http",
    ];
    if let Some(at) = log.any(&git) {
        let message = "Git cannot read a private repository from here: give the build a key or a token for it.";
        return Some(log.cause(at, Code::AccessDenied, message));
    }
    let registry = [
        "npm error code E401",
        "npm ERR! code E401",
        "npm error code E403",
        "npm ERR! code E403",
        "ERR_PNPM_FETCH_401",
        "ERR_PNPM_FETCH_403",
        "npm error code ENEEDAUTH",
    ];
    let at = log.any(&registry)?;
    let message = "The package registry refuses access: a token is missing, wrong or out of date.";
    Some(log.cause(at, Code::AccessDenied, message))
}

fn conflict(log: &Log) -> Option<Cause> {
    let at = log.any(&["code ERESOLVE", "ERR_PNPM_PEER_DEP_ISSUES"])?;
    // `peer react@"^18.3.1" from react-dom@18.3.1`, `Found: react@17.0.2`
    let wanted = log.lines[at..].iter().find_map(|l| {
        let (what, by) = after(l, " peer ")?.split_once(" from ")?;
        let by = by.split_whitespace().next()?;
        Some((what.replace('"', ""), by.to_string()))
    });
    let found = log.lines[at..].iter().find_map(|l| {
        let found = after(l, "Found: ")?;
        found.split_whitespace().next()
    });
    let message = match (wanted, found) {
        (Some((what, by)), Some(found)) => format!(
            "{by} needs {what}, but the project has {found}: choose versions that go together."
        ),
        _ => "Two packages need different versions of the same one: choose versions that go together.".into(),
    };
    Some(log.cause(at, Code::DependencyConflict, message))
}

fn version(log: &Log) -> Option<Cause> {
    let (at, (tool, wanted, has)) = log.find(|l| {
        if l.contains("warn") || l.contains("WARN") {
            return None;
        }
        let plain = |s: &str| s.trim().trim_matches(['"', '.', '`', '\'']).to_string();
        // npm: `Required: {"node":">=90"}`, then `Actual: {"npm":"10","node":"v22"}`
        if l.contains("notsup Required:") {
            return Some(("Node", between(l, "\"node\":\"", "\"").map(plain), None));
        }
        if l.contains("ERR_PNPM_UNSUPPORTED_ENGINE") {
            return Some(("Node", None, None));
        }
        if let Some(rest) = after(l, "The engine \"node\" is incompatible") {
            let has = between(rest, "Got \"", "\"").map(plain);
            return Some((
                "Node",
                between(rest, "Expected version \"", "\"").map(plain),
                has,
            ));
        }
        // Next.js, Vite, Astro, Angular
        if l.contains("Node.js") {
            let next = between(l, "Node.js version \"", "\" is required");
            let vite = after(l, "requires Node.js version ");
            let astro = l.contains("is not supported by Astro");
            let angular = after(l, "requires a minimum Node.js version of ");
            if next.is_some() || vite.is_some() || astro || angular.is_some() {
                let wanted = next.or(vite).or(angular).map(plain);
                let has = after(l, "You are using Node.js ").and_then(|r| r.split(". ").next());
                return Some(("Node", wanted, has.map(plain)));
            }
        }
        let ruby = after(l, "Your Ruby version is ")?;
        let (has, rest) = ruby.split_once(',')?;
        Some((
            "Ruby",
            after(rest, "specified ").map(plain),
            Some(plain(has)),
        ))
    })?;
    let below = &log.lines[at..(at + 6).min(log.lines.len())];
    let line = |start: &str| below.iter().find_map(|l| after(l, start)).map(str::trim);
    let wanted = wanted.or_else(|| line("Expected version: ").map(str::to_string));
    let has = has.or_else(|| {
        let actual = line("Actual:").and_then(|l| between(l, "\"node\":\"", "\""));
        actual.or(line("Got: ")).map(str::to_string)
    });
    let is = has.map_or(String::new(), |v| {
        format!(", and this one is {}", v.trim_start_matches('v'))
    });
    let message = match wanted {
        Some(v) => format!("The project needs {tool} {v}{is}: build with another version."),
        None => format!("The project refuses this version of {tool}: build with another one."),
    };
    Some(log.cause(at, Code::WrongVersion, message))
}

fn package_not_found(log: &Log) -> Option<Cause> {
    let (at, (name, registry)) = log.find(|l| {
        let npm = l
            .contains("is not in this registry")
            .then(|| quoted(l).map(without_version))
            .flatten();
        let pnpm = l
            .split_once(" is not in the npm registry")
            .map(|(name, _)| name.trim());
        let yarn = between(l, "registry.yarnpkg.com/", ": Not found");
        let bun = l
            .contains(" - 404")
            .then(|| between(l, "registry.npmjs.org/", " - 404"));
        if let Some(name) = npm.or(pnpm).or(yarn).or(bun.flatten()) {
            // npm says it on a line that starts with the address too.
            let name = name.replace("%2f", "/").replace("%2F", "/");
            return (!name.contains(' ')).then_some((name, "npm"));
        }
        let pip = l.contains("(from versions: none)");
        let name = pip.then(|| between(l, "requirement ", " (from"))??;
        Some((name.to_string(), "PyPI"))
    })?;
    let message = format!(
        "The package {name} is not on {registry}: its name is wrong, or it is private and the build has no token for it."
    );
    Some(log.cause(at, Code::PackageNotFound, message))
}

/// `@a/b@1.0` → `@a/b`
fn without_version(name: &str) -> &str {
    match name.rfind('@') {
        Some(at) if at > 0 => &name[..at],
        _ => name,
    }
}

fn version_not_found(log: &Log) -> Option<Cause> {
    let (at, what) = log.find(|l| {
        if let Some(rest) = after(l, "No matching version found for ") {
            let what = rest.split_whitespace().next()?;
            return Some(what.trim_end_matches('.').to_string());
        }
        if let Some(rest) = after(l, "Couldn't find any versions for ") {
            let wanted = after(rest, "that matches ").and_then(quoted)?;
            return Some(format!("{}@{wanted}", quoted(rest)?));
        }
        if let Some(rest) = after(l, "No version matching ") {
            let name = after(rest, "specifier ").and_then(quoted)?;
            return Some(format!("{name}@{}", quoted(rest)?));
        }
        let pip = between(l, "satisfies the requirement ", " (from versions: ")?;
        Some(pip.to_string())
    })?;
    let message = format!("The version {what} does not exist: choose another one.");
    Some(log.cause(at, Code::VersionNotFound, message))
}

fn project_file(log: &Log) -> Option<Cause> {
    let (at, file) = log.find(|l| {
        if l.contains("ERR_PNPM_NO_PKG_MANIFEST")
            || l.contains("Couldn't find a package.json file")
            || l.contains("ENOENT") && l.contains("package.json'") && l.contains("no such file")
        {
            return Some("package.json".to_string());
        }
        if let Some(rest) = after(l, "Could not open requirements file:") {
            return quoted(rest).map(str::to_string);
        }
        l.contains("Could not locate Gemfile")
            .then(|| "Gemfile".into())
    })?;
    let message = format!("There is no {file} where the command runs: it may be the wrong folder.");
    Some(log.cause(at, Code::ProjectFileMissing, message))
}

fn platform_package(log: &Log) -> Option<Cause> {
    let systems = ["linux-", "darwin-", "win32-", "linuxmusl-"];
    let (at, name) = log.find(|l| {
        if l.contains("Could not load the \"sharp\" module") {
            return Some("sharp".to_string());
        }
        let missing = [
            "Cannot find module",
            "Cannot find package",
            "could not be found",
        ];
        let name = missing.iter().any(|m| l.contains(m)).then(|| quoted(l))??;
        // `@rollup/rollup-linux-x64-gnu`, `../lightningcss.linux-x64-gnu.node`
        let made_for = systems.iter().any(|s| name.contains(s)) && !name.contains("/src/");
        made_for.then(|| name.to_string())
    })?;
    let message = format!(
        "{name}, the part made for this system, was not installed: npm forgets it when the lockfile comes from another one. Delete node_modules and package-lock.json, install again and commit the new lockfile."
    );
    let mut cause = log.cause(at, Code::PlatformPackageMissing, message);
    cause.fix = Some(run("rm -rf node_modules package-lock.json && npm install"));
    Some(cause)
}

fn native_build(log: &Log) -> Option<Cause> {
    let at = log.any(&[
        "gyp ERR! build error",
        "gyp ERR! configure error",
        "gyp ERR! stack",
    ])?;
    let message = if log.has("gyp ERR! find Python") {
        "A package has to be compiled here, which takes Python: install python3, make and a C++ compiler, or a version of the package made for this Node."
    } else if log.has("not found: make") || log.has("g++: not found") {
        "A package has to be compiled here, which takes make and a C++ compiler."
    } else {
        "A package could not be compiled here. It often has no ready version for this Node: update the package, or build with an older Node."
    };
    Some(log.cause(at, Code::NativeBuildFailed, message))
}

fn openssl(log: &Log) -> Option<Cause> {
    let at = log.any(&[
        "ERR_OSSL_EVP_UNSUPPORTED",
        "digital envelope routines::unsupported",
    ])?;
    let message = "An old tool, often webpack 4, needs an OpenSSL that Node 17 and later do not have: update it. Until then, Node can allow it.";
    let mut cause = log.cause(at, Code::OldOpenssl, message);
    cause.fix = Some(run("export NODE_OPTIONS=--openssl-legacy-provider"));
    Some(cause)
}

fn script(log: &Log) -> Option<Cause> {
    let (at, name) = log.find(|l| {
        if let Some(rest) = after(l, "Missing script: ").or(after(l, "issing script: ")) {
            return Some(rest.trim().trim_matches(['"', '\'']).to_string());
        }
        let yarn = l.contains("error Command \"") && l.contains("\" not found");
        let berry = l.contains("Couldn't find a script named");
        let bun = l.contains("Script not found");
        (yarn || berry || bun).then(|| quoted(l).map(str::to_string))?
    })?;
    let message = format!("package.json has no script named {name}.");
    let mut cause = log.cause(at, Code::MissingScript, message);
    cause.file = Some("package.json".into());
    Some(cause)
}

fn command(log: &Log) -> Option<Cause> {
    let (at, name) = log.find(|l| {
        let l = l.trim();
        let name = if let Some(before) = l.strip_suffix(": command not found") {
            before.rsplit([' ', ':']).next()
        } else if let Some(rest) = after(l, "command not found: ") {
            rest.split_whitespace().next()
        } else if let Some(before) = l.strip_suffix(": not found") {
            // `sh: 1: vite: not found`, not `https://...: Not found`
            l.contains("sh: ")
                .then(|| before.rsplit([' ', ':']).next())?
        } else if l.contains("is not recognized as an internal") {
            quoted(l)
        } else {
            None
        };
        name.filter(|n| !n.is_empty()).map(str::to_string)
    })?;
    let system = [
        "node", "npm", "npx", "pnpm", "yarn", "bun", "deno", "python", "python3", "pip", "hugo",
        "zola", "git", "make", "ruby", "bundle", "gem", "cargo", "go", "java", "quarto", "flutter",
        "dotnet", "corepack",
    ];
    let message = if system.contains(&name.as_str()) {
        format!("{name} is not installed on this machine.")
    } else {
        format!(
            "{name} is not installed: install the dependencies first, and those for development too (NODE_ENV=production leaves them out)."
        )
    };
    Some(log.cause(at, Code::CommandNotFound, message))
}

fn hugo(log: &Log) -> Option<Cause> {
    let extended = [
        "you need the extended version",
        "TOCSS: failed to transform",
        "this feature is not available in your current Hugo version",
    ];
    if let Some(at) = log.any(&extended) {
        let message = "The theme needs the extended edition of Hugo, which knows Sass.";
        return Some(log.cause(at, Code::HugoExtended, message));
    }
    let (at, name) = log.find(|l| {
        let hugo = l.contains("failed to load modules") || l.contains("not found in \"");
        let theme = between(l, "module \"", "\" not found")?;
        hugo.then(|| theme.to_string())
    })?;
    let message = format!(
        "The Hugo theme {name} is not there. When it is a Git submodule, the build has to fetch it."
    );
    let mut cause = log.cause(at, Code::ThemeMissing, message);
    cause.fix = Some(run("git submodule update --init --recursive"));
    Some(cause)
}

fn python(log: &Log) -> Option<Cause> {
    let (at, (name, package)) = log.find(|l| {
        if let Some(rest) = after(l, "ModuleNotFoundError: No module named ") {
            let name = quoted(rest)?.split('.').next()?;
            return Some((name.to_string(), None));
        }
        // MkDocs
        if let Some((before, _)) = l.split_once("\" plugin is not installed") {
            let name = before.rsplit('"').next()?;
            return Some((
                format!("The plugin {name}"),
                Some(format!("mkdocs-{name}-plugin")),
            ));
        }
        let theme = after(l, "Unrecognised theme name: ").and_then(quoted)?;
        Some((
            format!("The theme {theme}"),
            Some(format!("mkdocs-{theme}")),
        ))
    })?;
    let message = match &package {
        Some(package) => format!(
            "{name} is not installed: add its package to requirements.txt, often {package}."
        ),
        None => format!(
            "The Python module {name} is not installed: add its package to requirements.txt."
        ),
    };
    let mut cause = log.cause(at, Code::MissingPackage, message);
    cause.fix = package.map(|p| run(format!("pip install {p}")));
    Some(cause)
}

fn mkdocs(log: &Log) -> Option<Cause> {
    // `ERROR - Config value 'docs_dir': The path '...' isn't an existing directory.`
    let (at, (name, said)) = log.find(|l| {
        let rest = after(l, "ERROR ").and_then(|l| after(l, "Config value "))?;
        let name = quoted(rest)?;
        let said = after(rest, ": ")?;
        Some((name.to_string(), said.to_string()))
    })?;
    let message = format!("{name} is wrong in the settings of MkDocs: {said}");
    let mut cause = log.cause(at, Code::ConfigError, message);
    cause.file = Some("mkdocs.yml".into());
    Some(cause)
}

fn ruby(log: &Log) -> Option<Cause> {
    let (at, name) = log.find(|l| {
        if let Some(rest) = after(l, "Could not find gem ") {
            return quoted(rest)?.split_whitespace().next().map(str::to_string);
        }
        let name = between(l, "Could not find ", " in any of the sources")
            .or_else(|| between(l, "Could not find ", " in locally installed gems"))?;
        Some(name.to_string())
    })?;
    let message = format!(
        "The gem {name} is not installed: run bundle install, and check that it is in the Gemfile."
    );
    let mut cause = log.cause(at, Code::MissingPackage, message);
    cause.fix = Some(run("bundle install"));
    Some(cause)
}

fn is_variable(name: &str) -> bool {
    let valid = |c: char| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_';
    name.len() > 3 && name.contains('_') && name.chars().all(valid)
}

fn env_variable(log: &Log) -> Option<Cause> {
    let (at, name) = log.find(|l| {
        let word = |text: &str| {
            let words = text.split(|c: char| !c.is_ascii_alphanumeric() && c != '_');
            words.map(str::to_string).find(|w| is_variable(w))
        };
        // SvelteKit
        let kit = ["env/static/", "env/dynamic/"]
            .iter()
            .any(|e| l.contains(e));
        if kit && l.contains("is not exported by") {
            return quoted(l).map(str::to_string);
        }
        let lower = l.to_lowercase();
        let missing = [
            "missing",
            "required",
            "not set",
            "not defined",
            "undefined",
            "not found",
            "must be",
        ];
        let says = lower.contains("environment variable")
            || lower.contains("env var")
            || lower.contains("process.env.")
            || lower.contains("import.meta.env.");
        if says && missing.iter().any(|m| lower.contains(m)) {
            return word(l);
        }
        // `Error: API_KEY is not defined`
        let before = [
            " is not defined",
            " is not set",
            " is required",
            " is missing",
        ];
        before.iter().find_map(|b| {
            let name = l.split_once(b)?.0.rsplit([' ', '`', '"', '\'']).next()?;
            is_variable(name).then(|| name.to_string())
        })
    })?;
    let message =
        format!("The environment variable {name} has no value here: set it for the build.");
    Some(log.cause(at, Code::MissingEnvVariable, message))
}

fn module_format(log: &Log) -> Option<Cause> {
    let import = [
        "Cannot use import statement outside a module",
        "Unexpected token 'export'",
    ];
    let require = [
        "require is not defined in ES module scope",
        "module is not defined in ES module scope",
        "exports is not defined in ES module scope",
        "__dirname is not defined in ES module scope",
    ];
    if let Some(at) = log.any(&["ERR_REQUIRE_ESM"]) {
        let message = "A file calls a package with require(), but the package only accepts import: use import, or an older version of the package.";
        return Some(log.cause(at, Code::ModuleFormat, message));
    }
    let (at, message) = match log.any(&import) {
        Some(at) => (
            at,
            "Node reads this file as an old module (CommonJS), but it is written with import or export: name it .mjs, or set \"type\": \"module\" in package.json.",
        ),
        None => (
            log.any(&require)?,
            "Node reads this file as a modern module (ESM), but it is written with require or module.exports: name it .cjs, or write it with import and export.",
        ),
    };
    let mut cause = log.cause(at, Code::ModuleFormat, message);
    // Node names the file before the error.
    let before = log.lines[at.saturating_sub(6)..at].iter().rev();
    let named = before.filter_map(|l| {
        let l = l.trim().trim_start_matches("file://");
        let (file, line) = l.rsplit_once(':')?;
        Some((file.to_string(), line.parse().ok()?))
    });
    if let Some((file, line)) = named.into_iter().next() {
        cause.file = Some(file);
        cause.line = Some(line);
    }
    Some(cause)
}

fn import(log: &Log) -> Option<Cause> {
    let (at, (name, from)) = log.find(|l| {
        let texts = [
            "Could not resolve ",
            "failed to resolve import ",
            "Failed to resolve import ",
            "Can't resolve ",
            "Cannot find module ",
            "Cannot find package ",
            "module or type declarations for side-effect import of ",
        ];
        let rest = texts.iter().find_map(|t| after(l, t))?;
        let name = quoted(rest)?;
        // `in src/a.ts`, `from "src/a.ts"`, `imported from /app/a.mjs`
        let rest = &rest[rest.find(name)? + name.len()..];
        let from = [" from ", " in "].iter().find_map(|t| after(rest, t));
        let from = from.map(|f| quoted(f).unwrap_or(f.split_whitespace().next().unwrap_or("")));
        let from = from.filter(|f| f.rsplit('/').next().is_some_and(|n| n.contains('.')));
        let from = from.map(|f| f.trim_end_matches(['.', ':', ',']).to_string());
        Some((name.to_string(), from))
    })?;
    let place = log.place(at);
    let file = from.or(place.as_ref().map(|(f, _)| f.clone()));
    let by = file.clone().unwrap_or_else(|| "A file".into());
    let local = name.starts_with(['.', '/', '~', '$', '#'])
        || name.starts_with("@/")
        || name.starts_with("src/")
        || name.starts_with("file:");
    let mut cause = if local {
        let message = format!(
            "{by} imports {name}, which is not there. Check its name: capital letters count here, not on macOS or Windows."
        );
        log.cause(at, Code::MissingImport, message)
    } else {
        let parts = if name.starts_with('@') { 2 } else { 1 };
        let package: Vec<&str> = name.split('/').take(parts).collect();
        let package = package.join("/");
        let message = format!(
            "{by} uses the package {package}, which is not installed: add it to package.json."
        );
        let mut cause = log.cause(at, Code::MissingPackage, message);
        cause.fix = Some(log.add(&package));
        cause
    };
    cause.line = place
        .filter(|(f, _)| file.as_ref().is_some_and(|x| x.ends_with(f.as_str())))
        .and_then(|p| p.1);
    cause.file = file;
    Some(cause)
}

fn export(log: &Log) -> Option<Cause> {
    let (at, (name, from)) = log.find(|l| {
        let (before, rest) = l.split_once(" is not exported by ").or_else(|| {
            // Node: `does not provide an export named 'x'`
            let (before, rest) = l.split_once(" does not provide an export named ")?;
            Some((rest, before))
        })?;
        Some((quoted(before)?.to_string(), quoted(rest)?.to_string()))
    })?;
    let message = format!(
        "{name} is imported from {from}, which has no such export: check the name, or the version of the package."
    );
    Some(log.located(at, Code::MissingExport, message))
}

fn types(log: &Log) -> Option<Cause> {
    // `TS2322: Type 'string' is not...`
    let read = |l: &str| {
        let at = l.find("TS").filter(|at| {
            let code: String = l[at + 2..]
                .chars()
                .take_while(char::is_ascii_digit)
                .collect();
            (4..=6).contains(&code.len()) && l[at + 2 + code.len()..].starts_with(':')
        })?;
        let (_, message) = l[at..].split_once(": ")?;
        Some(
            message
                .split(" [")
                .next()
                .unwrap_or(message)
                .trim()
                .to_string(),
        )
    };
    let older = |l: &str| after(l, "Type error: ").map(|m| m.trim().to_string());
    let (at, first) = log.find(|l| read(l).or_else(|| older(l)))?;
    let count = log.lines.iter().filter(|l| read(l).is_some()).count();
    let mut cause = log.located(at, Code::TypeError, "");
    let place = match (&cause.file, cause.line) {
        (Some(file), Some(line)) => format!(" in {file}, line {line}"),
        (Some(file), None) => format!(" in {file}"),
        _ => String::new(),
    };
    cause.message = match count {
        0 | 1 => format!("TypeScript finds an error{place}: {first}"),
        n => format!("TypeScript finds {n} errors. The first{place}: {first}"),
    };
    Some(cause)
}

fn lint(log: &Log) -> Option<Cause> {
    // `✖ 3 problems (2 errors, 1 warning)`
    let (at, count) = log.find(|l| {
        let inside = after(l, " problem")?;
        let count = between(inside, "(", " error")?;
        count.parse::<usize>().ok().filter(|n| *n > 0)
    })?;
    let s = if count == 1 { "" } else { "s" };
    let message = format!("ESLint finds {count} error{s}, listed above.");
    Some(log.cause(at, Code::LintError, message))
}

fn warnings_as_errors(log: &Log) -> Option<Cause> {
    let at = log.any(&["Treating warnings as errors because process.env.CI = true"])?;
    let message = "The build stops at the first warning because CI is true: fix the warnings below, or build with CI=false.";
    Some(log.cause(at, Code::WarningsAsErrors, message))
}

fn browser_only(log: &Log) -> Option<Cause> {
    let names = [
        "window",
        "document",
        "localStorage",
        "sessionStorage",
        "navigator",
        "location",
        "self",
    ];
    let (at, name) = log.find(|l| {
        let (before, _) = l.split_once(" is not defined")?;
        let name = before.rsplit([' ', '"', '`', '\'']).next()?;
        names.contains(&name).then(|| name.to_string())
    })?;
    let page = page_of(log);
    let who = page.map_or("A page".to_string(), |p| format!("The page {p}"));
    let message = format!(
        "{who} uses {name}, which only exists in a browser, while the site is built: use it once the page is open, in an effect or an event."
    );
    Some(log.located(at, Code::BrowserOnly, message))
}

/// The page being made when it failed.
fn page_of(log: &Log) -> Option<String> {
    let next = log.find(|l| {
        after(l, "Error occurred prerendering page ")
            .and_then(quoted)
            .map(str::to_string)
    });
    let astro = || log.find(|l| between(l, "Caught error rendering ", ": ").map(str::to_string));
    next.or_else(astro).map(|(_, page)| page)
}

fn not_static(log: &Log) -> Option<Cause> {
    let (at, page) = log.find(|l| {
        let next = l.contains("generateStaticParams()") && l.contains("missing")
            || l.contains("couldn't be rendered statically because it used")
            || l.contains("getServerSideProps") && l.contains("export");
        let kit = l.contains("all routes must be fully prerenderable");
        (next || kit).then(|| quoted(l).filter(|p| p.starts_with('/')).map(str::to_string))
    })?;
    let what = page.map_or("Some pages need".to_string(), |p| {
        format!("The page {p} needs")
    });
    let message = format!(
        "{what} a server when someone opens them, and the site is made of files only: say which pages to make, or make them in the browser."
    );
    Some(
        log.cause(
            at,
            Code::NotStatic,
            message
                .replace("opens them", "opens it")
                .replace("make them in", "make it in"),
        ),
    )
}

fn links(log: &Log) -> Option<Cause> {
    let (at, (link, page)) = log.find(|l| {
        // VitePress
        if let Some((link, file)) =
            after(l, "Found dead link ").and_then(|r| r.split_once(" in file "))
        {
            return Some((link.trim().to_string(), Some(file.trim().to_string())));
        }
        // SvelteKit: `/nope` was linked from `/`
        if let Some((link, page)) = l.split_once(" was linked from ") {
            return Some((quoted(link)?.to_string(), quoted(page).map(str::to_string)));
        }
        if let Some((link, page)) = l.split_once(" (linked from ") {
            let link = link.rsplit(' ').next()?;
            return Some((
                link.to_string(),
                Some(page.trim_end_matches(')').to_string()),
            ));
        }
        // Docusaurus, whose page is on another line
        let link = after(l, "-> linking to ")?.split_whitespace().next()?;
        Some((link.to_string(), None))
    })?;
    let above = || {
        let mut lines = log.lines[..at].iter().rev();
        lines
            .find_map(|l| after(l, "source page path = "))
            .map(|p| p.trim_end_matches(':').to_string())
    };
    let page = page
        .or_else(above)
        .map_or("A page".to_string(), |p| format!("The page {p}"));
    let message = format!(
        "{page} links to {link}, which does not exist, and the build stops at broken links."
    );
    Some(log.cause(at, Code::BrokenLink, message))
}

fn syntax(log: &Log) -> Option<Cause> {
    let (at, what) = log.find(|l| {
        let texts = [
            "SyntaxError: ",
            "[PARSE_ERROR] ",
            "transform] Unexpected ",
            "Parse error",
        ];
        if let Some(text) = texts.iter().find(|t| l.contains(**t)) {
            let what = l[l.find(text)?..].trim_start_matches("transform] ");
            return Some(
                what.trim_start_matches("SyntaxError: ")
                    .trim_start_matches("[PARSE_ERROR] ")
                    .to_string(),
            );
        }
        // esbuild
        let esbuild = after(l, "ERROR: ").or(after(l, "[ERROR] "))?;
        let known = [
            "Expected ",
            "Unexpected ",
            "Unterminated ",
            "The character ",
        ];
        known
            .iter()
            .any(|k| esbuild.starts_with(k))
            .then(|| esbuild.to_string())
    })?;
    let mut cause = log.located(at, Code::SyntaxError, "");
    let place = match (&cause.file, cause.line) {
        (Some(file), Some(line)) => format!("{file} cannot be read, line {line}"),
        (Some(file), None) => format!("{file} cannot be read"),
        _ => "A file cannot be read".into(),
    };
    cause.message = format!("{place}: {}", what.trim());
    Some(cause)
}

fn network(log: &Log) -> Option<Cause> {
    let (at, (host, refused)) = log.find(|l| {
        for code in [
            "ECONNREFUSED",
            "ENOTFOUND",
            "EAI_AGAIN",
            "ETIMEDOUT",
            "ECONNRESET",
        ] {
            if let Some(rest) = after(l, code) {
                let host = rest
                    .trim_start_matches([' ', ':', '\'', ','])
                    .split_whitespace()
                    .next();
                let host = host.map(|h| h.trim_end_matches([',', '\'', ')']).to_string());
                let host = host.filter(|h| h.contains(['.', ':']) || h == "localhost");
                return Some((host, code == "ECONNREFUSED"));
            }
        }
        if let Some(host) = after(l, "Could not resolve host: ") {
            return Some((Some(host.trim().to_string()), false));
        }
        l.contains("fetch failed").then_some((None, false))
    })?;
    let message = match (host, refused) {
        (Some(host), true) => {
            format!("Nothing answers at {host}: the build calls a server that is not running here.")
        }
        (Some(host), false) => format!(
            "{host} cannot be reached from here: check its name, then the network of the build."
        ),
        _ => "The build asks a server for something, and it does not answer.".into(),
    };
    Some(log.cause(at, Code::Network, message))
}

fn permission(log: &Log) -> Option<Cause> {
    let (at, file) = log.find(|l| {
        let denied = l.contains("EACCES") || l.ends_with(": Permission denied");
        denied.then(|| {
            let sh = l
                .strip_suffix(": Permission denied")
                .and_then(|b| b.rsplit([' ', ':']).next());
            quoted(l).or(sh).map(str::to_string)
        })
    })?;
    let what = file.unwrap_or_else(|| "a file".into());
    let message = format!(
        "The build may not read, write or run {what}: check its permissions and its owner."
    );
    Some(log.cause(at, Code::PermissionDenied, message))
}

fn page(log: &Log) -> Option<Cause> {
    let name = page_of(log)?;
    let start = log.any(&["Error occurred prerendering page", "Caught error rendering"])?;
    let error = log.lines[start..].iter().enumerate().find_map(|(i, l)| {
        let said = l.find("Error: ").map(|at| &l[at + 7..])?;
        Some((start + i, said.trim().to_string()))
    });
    let (at, said) = error.unwrap_or((start, "see the lines below".into()));
    let message = format!("The page {name} fails while it is made: {said}");
    Some(log.located(at, Code::PageError, message))
}

/// The first line that calls itself an error.
pub fn unknown(log: &Log) -> Option<Cause> {
    let (at, said) = log.find(|l| {
        let l = l.trim();
        let starts = [
            "error: ",
            "Error: ",
            "ERROR: ",
            "[ERROR] ",
            "fatal: ",
            "error ",
            "FATAL ",
            "✘ [ERROR] ",
            "npm error ",
        ];
        if let Some(rest) = starts.iter().find_map(|s| l.strip_prefix(s)) {
            return Some(rest.trim().to_string()).filter(|r| r.len() > 3);
        }
        // `TypeError: x is not a function`
        let (kind, rest) = l.split_once(": ")?;
        let is_error = kind.ends_with("Error") && !kind.contains(' ');
        (is_error && !rest.is_empty()).then(|| l.to_string())
    })?;
    let message = format!("The first error is: {said}");
    Some(log.located(at, Code::Unknown, message))
}
