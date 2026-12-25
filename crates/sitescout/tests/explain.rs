//! `explain`, on outputs of builds that failed. Whole ones are in
//! `fixtures/logs.json`.

use sitescout::{CauseCode as Code, explain};

/// The first cause, and what it says.
fn first(output: &str) -> (Code, String) {
    let causes = explain(output);
    let cause = causes
        .first()
        .unwrap_or_else(|| panic!("nothing in {output}"));
    (cause.code, cause.message.clone())
}

#[test]
fn known_failures() {
    let cases = [
        (
            "write EIO: ENOSPC: no space left on device",
            Code::DiskFull,
            "disk",
        ),
        (
            "npm error code EUNSUPPORTEDPROTOCOL\nnpm error Unsupported URL Type \"workspace:\": workspace:*",
            Code::WrongPackageManager,
            "workspace:",
        ),
        (
            "error This project's package.json defines \"packageManager\": \"yarn@4.9.1\".\nThis project is configured to use yarn",
            Code::WrongPackageManager,
            "made for yarn",
        ),
        (
            "Error: Cannot find matching keyid: {\"signatures\"",
            Code::WrongPackageManager,
            "Corepack",
        ),
        (
            "➤ YN0028: │ The lockfile would have been modified by this install, which is explicitly forbidden.",
            Code::LockfileOutdated,
            "yarn.lock",
        ),
        (
            "git@github.com: Permission denied (publickey).",
            Code::AccessDenied,
            "private repository",
        ),
        (
            "npm error code E401\nnpm error Incorrect or missing password.",
            Code::AccessDenied,
            "token",
        ),
        (
            "You are using Node.js 18.20.8. For Next.js, Node.js version \">=20.9.0\" is required.",
            Code::WrongVersion,
            "needs Node >=20.9.0, and this one is 18.20.8",
        ),
        (
            "You are using Node.js 18.20.8. Vite requires Node.js version 20.19+ or 22.12+. Please upgrade",
            Code::WrongVersion,
            "20.19+ or 22.12+",
        ),
        (
            "Your Ruby version is 3.1.2, but your Gemfile specified 3.4.1",
            Code::WrongVersion,
            "needs Ruby 3.4.1, and this one is 3.1.2",
        ),
        (
            "Error: Cannot find module @rollup/rollup-linux-x64-gnu. npm has a bug\nError: Cannot find module '@rollup/rollup-linux-x64-gnu'",
            Code::PlatformPackageMissing,
            "made for this system",
        ),
        (
            "Error: Cannot find module '../lightningcss.linux-x64-gnu.node'",
            Code::PlatformPackageMissing,
            "lightningcss",
        ),
        (
            "npm error enoent Could not read package.json: Error: ENOENT: no such file or directory, open '/app/package.json'",
            Code::ProjectFileMissing,
            "package.json",
        ),
        (
            "ERROR TOCSS: failed to transform \"main.scss\"",
            Code::HugoExtended,
            "extended",
        ),
        (
            "Error: module \"ananke\" not found in \"/app/themes/ananke\"",
            Code::ThemeMissing,
            "ananke",
        ),
        (
            "ModuleNotFoundError: No module named 'pelican.plugins'",
            Code::MissingPackage,
            "pelican",
        ),
        (
            "ERROR   -  Config value 'plugins': The \"awesome-pages\" plugin is not installed",
            Code::MissingPackage,
            "mkdocs-awesome-pages-plugin",
        ),
        (
            "Could not find gem 'jekyll-seo-tag' in locally installed gems.",
            Code::MissingPackage,
            "jekyll-seo-tag",
        ),
        (
            "Could not locate Gemfile or .bundle/ directory",
            Code::ProjectFileMissing,
            "Gemfile",
        ),
        (
            "Error: Missing required environment variable: DATABASE_URL",
            Code::MissingEnvVariable,
            "DATABASE_URL",
        ),
        (
            "Error [ERR_REQUIRE_ESM]: require() of ES Module /app/a.js not supported.",
            Code::ModuleFormat,
            "require()",
        ),
        (
            "Treating warnings as errors because process.env.CI = true.\nMost CI servers set it automatically.",
            Code::WarningsAsErrors,
            "CI",
        ),
        (
            "✖ 3 problems (2 errors, 1 warning)",
            Code::LintError,
            "2 errors",
        ),
        (
            "Error: Page \"/blog/[slug]\" is missing \"generateStaticParams()\" so it cannot be used with \"output: export\" config.",
            Code::NotStatic,
            "/blog/[slug]",
        ),
        (
            "Error: connect ECONNREFUSED 127.0.0.1:5432",
            Code::Network,
            "127.0.0.1:5432",
        ),
        (
            "Error: getaddrinfo ENOTFOUND cms.shop.test",
            Code::Network,
            "cms.shop.test",
        ),
        (
            "sh: 1: ./build.sh: Permission denied",
            Code::PermissionDenied,
            "./build.sh",
        ),
        (
            "src/a.js:4:9\nSyntaxError: Unexpected end of input",
            Code::SyntaxError,
            "src/a.js cannot be read, line 4",
        ),
        (
            "Error: the moon is not full",
            Code::Unknown,
            "the moon is not full",
        ),
    ];
    for (output, code, said) in cases {
        let (found, message) = first(output);
        assert_eq!(found, code, "{output}: {message}");
        assert!(message.contains(said), "{message}");
    }
}

#[test]
fn colors_and_times_are_not_read() {
    let output = "2026-12-25T08:00:01.123Z \u{1b}[31msh: 1: vite: not found\u{1b}[39m\r\n";
    let causes = explain(output);
    assert_eq!(causes[0].code, Code::CommandNotFound);
    assert_eq!(causes[0].excerpt, "sh: 1: vite: not found");
}

#[test]
fn secrets_are_hidden() {
    let address = concat!("postgres://app:Zk29", "fjwQ@db.shop.test/app");
    let causes = explain(&format!("Error: cannot use {address}"));
    assert!(!causes[0].excerpt.contains("fjwQ"), "{:?}", causes[0]);
    assert!(!causes[0].message.contains("fjwQ"));
}

#[test]
fn the_command_is_the_one_of_the_package_manager() {
    let error = "Error: Cannot find module 'clsx'";
    for (start, command) in [
        ("", "npm install clsx"),
        ("yarn run v1.22.22\n", "yarn add clsx"),
        (" ELIFECYCLE  Command failed\n", "pnpm add clsx"),
    ] {
        let causes = explain(&format!("{start}{error}"));
        let fix = causes[0].fix.clone().unwrap();
        assert_eq!(fix.command.as_deref(), Some(command));
    }
}

#[test]
fn a_build_that_works_has_no_cause() {
    for output in [
        "",
        "\n\n",
        "✓ built in 412ms\n",
        "0 errors, 0 warnings",
        "found 0 vulnerabilities",
    ] {
        assert_eq!(explain(output), []);
    }
}
