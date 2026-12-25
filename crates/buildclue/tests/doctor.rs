//! `needs`, and what the answers never hold. The findings themselves are in
//! `fixtures/machines.json`.

use buildclue::{Machine, Options, Tree, diagnose, needs};

fn project() -> Tree {
    let mut tree = Tree::new();
    tree.insert("web/package.json", r#"{"devDependencies":{"vite":"8"}}"#);
    tree.insert("web/yarn.lock", "");
    tree.insert("web/.env.example", "API_KEY=\nMODE=");
    tree.insert(
        "web/compose.yaml",
        "services: {db: {image: postgres, ports: ['5433:5432']}}",
    );
    tree
}

#[test]
fn what_to_look_at() {
    let needs = needs(&project(), &Options::default()).unwrap();
    assert_eq!(needs.root_dir, "web");
    let commands: Vec<_> = needs
        .commands
        .iter()
        .map(|c| (c.name.as_str(), c.in_project))
        .collect();
    assert_eq!(
        commands,
        [("node", true), ("yarn", false), ("docker", false)]
    );
    assert_eq!(needs.paths, ["web/node_modules", "web/.pnp.cjs"]);
    assert_eq!(needs.env_files[0], "web/.env");
    assert_eq!(needs.ports, [5173, 5433]);
}

#[test]
fn values_stay_out_of_the_answer() {
    let mut machine = Machine::default();
    machine
        .env_files
        .insert("web/.env".into(), "API_KEY=hunter2\nMODE=".into());
    let findings = diagnose(&project(), &Options::default(), &machine).unwrap();
    let text = serde_json::to_string(&findings).unwrap();
    assert!(
        text.contains("MODE has no value: set it in web/.env."),
        "{text}"
    );
    assert!(!text.contains("hunter2"));
}
