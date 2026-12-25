//! `check`, on small sites.

use sitescout::{Build, CheckOptions, ProblemCode, Severity, check};

fn problems(files: &[(&str, &str)], base: Option<&str>) -> Vec<String> {
    let mut build = Build::new();
    for (path, contents) in files {
        build.insert(path, *contents);
    }
    let options = CheckOptions {
        base_path: base.map(str::to_string),
    };
    check(&build, &options)
        .iter()
        .map(|p| {
            let place = p.file.as_deref().unwrap_or("-");
            let line = p.line.map_or(String::new(), |l| format!(":{l}"));
            let target = p.target.as_deref().unwrap_or("-");
            let severity = if p.severity == Severity::Warning {
                "?"
            } else {
                ""
            };
            format!("{:?}{severity} {place}{line} {target} x{}", p.code, p.files)
        })
        .collect()
}

#[test]
fn a_good_site() {
    let index = r##"<!doctype html><base href="/">
<link rel="stylesheet" href="/a%20b.css?v=1"><link rel=canonical href=https://example.com/x>
<link rel="preconnect" href="http://fonts.example.com">
<script type="module" src="./app.js"></script>
<script>const t = '<img src="nope.png">';</script>
<!-- <img src="nope.png"> -->
<img src="img/1.png" srcset="img/1.png 1x, /img/2.png 2x">
<a href="about">About</a> <a href="/about/">About</a> <a href="blog/">Blog</a>
<a href="#top">Top</a> <a href="mailto:a@b.c">Mail</a> <a href="https://example.com/">Out</a>
<a href="../std/x.html">Next to it</a> <a href="/feed.xml?a=1&amp;b=2">Feed</a> <a href="/api/hello">API</a> <a href="/old/x/y">Old</a>
"##;
    let files = [
        ("index.html", index),
        (
            "about.html",
            "<a href='blog/first.html'>1</a><a href=/>Home</a>",
        ),
        (
            "blog/index.html",
            "<a href=first>1</a><a href=../about>A</a>",
        ),
        ("blog/first.html", ""),
        (
            "a b.css",
            "/* url(no.png) */ @import 'c.css'; a{b:url( \"img/1.png\" );c:url(data:x)}",
        ),
        ("c.css", "a{b:url(#x)}"),
        ("app.js", ""),
        ("img/1.png", ""),
        ("img/2.png", ""),
        ("feed.xml", ""),
        ("_redirects", "/old/* /new 301"),
    ];
    assert_eq!(problems(&files, None), [] as [&str; 0]);
}

#[test]
fn a_site_with_holes() {
    let page = "<a href=/Team>T</a>\n<a href=gone>G</a>\n<img src=/logo.png><img src=http://example.com/a.png><a href=http://example.com/>x</a>";
    let files = [
        ("index.html", page),
        ("team.html", page),
        ("js/app.js", "fetch('http://localhost:4000/items')"),
        ("css/a.css", "a{b:url(../fonts/a.woff2)}"),
        ("site.webmanifest", r#"{"icons":[{"src":"icon.png"}]}"#),
    ];
    assert_eq!(
        problems(&files, None),
        [
            "MissingFile css/a.css:1 ../fonts/a.woff2 x1",
            "MissingFile index.html:3 /logo.png x2",
            "MissingFile site.webmanifest:1 icon.png x1",
            "WrongCase index.html:1 /Team x2",
            "BrokenLink index.html:2 gone x2",
            "LocalAddress? js/app.js:1 http://localhost:4000 x1",
            "InsecureFile? index.html:3 http://example.com/a.png x2",
        ]
    );
    assert_eq!(problems(&[], None), ["NoIndex - - x0"]);
    let below = check(
        &Build::from_paths(["browser/index.html"]),
        &CheckOptions::default(),
    );
    assert_eq!(below[0].code, ProblemCode::NoIndex);
    assert!(below[0].message.contains("browser/"));
}

#[test]
fn one_page_apps() {
    let files = [
        (
            "index.html",
            "<a href=/settings>S</a><a href=/manual.pdf>M</a>",
        ),
        ("404.html", ""),
    ];
    assert_eq!(
        problems(&files, None),
        ["BrokenLink index.html:1 /manual.pdf x1"]
    );
}

#[test]
fn base_paths() {
    let page = "<script src=/docs/app.js></script><a href=/docs/guide>G</a><a href=/docs/gone>G</a><a href=/>Main site</a>";
    let files = [("index.html", page), ("guide.html", ""), ("app.js", "")];
    let gone = "BrokenLink index.html:1 /docs/gone x1";
    assert_eq!(problems(&files, None), [gone, "WrongBasePath? - /docs/ x0"]);
    assert_eq!(problems(&files, Some("/docs")), [gone]);
    assert_eq!(
        problems(&files, Some("/")),
        ["WrongBasePath - /docs/ x0", gone]
    );

    let files = [
        ("index.html", "<script src=/app.js></script>"),
        ("app.js", ""),
    ];
    assert_eq!(problems(&files, Some("/docs/")), ["WrongBasePath - / x0"]);
    let files = [
        ("index.html", "<script src=app.js></script>"),
        ("app.js", ""),
    ];
    assert_eq!(problems(&files, Some("/docs/")), [] as [&str; 0]);
}

#[test]
fn what_should_stay_private() {
    // Cut in two, so that no scanner takes them for real ones.
    let stripe = ["sk_live", "_9aZ4kQ7pLm2Xc8Vb3NtR6w"].concat();
    let aws = ["AKIA", "Q3EGZ7PLM4XWVB2T"].concat();
    let pem = [
        "-----BEGIN PRIVATE",
        " KEY-----\\nMIIEvQIBADANBgkqhkiG9w0BAQEFAASCBKcwggSjAgEAAoIB",
    ]
    .concat();
    // {"role":"service_role"} and {"role":"anon"}
    let service = "eyJhbGciOiJIUzI1NiJ9.eyJyb2xlIjoic2VydmljZV9yb2xlIn0.c2ln";
    let anon = "eyJhbGciOiJIUzI1NiJ9.eyJyb2xlIjoiYW5vbiJ9.c2ln";
    let database = "postgres://app:Zk29fjwQ@db.shop.test:5432/app";
    let js = format!("a='{stripe}';\nb='{aws}';c='{pem}';d='{service}';e='{database}'");
    let sample = ["sk_live", "_xxxxxxxxxxxxxxxxxxxxxxxx"].concat();
    let public = stripe.replace("sk_", "pk_");
    let fine = format!(
        "'{anon}' 'AKIAIOSFODNN7EXAMPLE' '{sample}' '-----BEGIN PRIVATE KEY-----' \
         'postgres://user:password@db.example.com/x' '{public}' 'sk-circle-fade-dot-loading-animation-2-inner'"
    );
    let files = [
        ("index.html", ""),
        ("app.js", js.as_str()),
        ("fine.js", fine.as_str()),
        (".env", "A=1"),
        (".env.example", "A="),
        ("ca.pem", "-----BEGIN CERTIFICATE-----"),
        (".git/HEAD", "ref: refs/heads/main"),
    ];
    let found = problems(&files, None);
    assert_eq!(
        found,
        [
            "PublishedSecret app.js:2 AKIAQ3... x1",
            "PublishedSecret app.js:1 sk_live_9a... x1",
            "PublishedSecret app.js:2 -----BEGIN PRIVATE KEY----- x1",
            "PublishedSecret app.js:2 eyJhbGciOiJI... x1",
            "PublishedSecret app.js:2 postgres://...@db.shop.test x1",
            "PrivateFile .env - x1",
            "PrivateFile .git/HEAD - x1",
        ]
    );
    assert!(!found.join("").contains("Zk29"));
}

#[test]
fn broken_pages_end() {
    for page in [
        "<",
        "<a",
        "<a ",
        "<a href",
        "<a href=",
        "<a href='",
        "<!--",
        "<script",
        "<script>",
        "<a =",
        "<é",
        "<a é=ü>",
        "<img srcset=','>",
        "<img srcset='a, b 2x,,c'>",
        "<style>a{b:url(",
        "<style>@import '",
        "<a href=%>",
        "<a href=%é>",
        "<a href='/%ff%2e%2e/../..'>",
        "<base href=é><a href=x>",
        "<base href=/é/ü><a href=x>",
        "</",
        "<style>é/*é",
    ] {
        problems(
            &[("index.html", page), ("b/é.html", page), ("a.css", page)],
            None,
        );
        problems(&[("index.html", page)], Some("/é/"));
    }
}
