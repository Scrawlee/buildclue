//! `fixtures/cases.json` holds projects and their answers, `checks.json` built
//! sites and their problems, `logs.json` failed builds and their causes,
//! `machines.json` what is missing on a machine. The tests of every language
//! read them, so that all of them say the same.
//!
//! After a change of the detection: `UPDATE_FIXTURES=1 cargo test`, then read
//! the difference.

use serde_json::Value;

#[test]
fn answers_of_the_shared_cases() {
    answers("cases", |input| {
        let all = ok(buildclue_json::detect_all(input));
        let first = ok(buildclue_json::detect(input));
        assert_eq!(first, all.get(0).cloned().unwrap_or(Value::Null));
        all
    });
    answers("checks", |input| ok(buildclue_json::check(input)));
    answers("machines", |input| ok(buildclue_json::diagnose(input)));
    answers("logs", |input| ok(buildclue_json::explain(input)));
}

fn ok(answer: String) -> Value {
    serde_json::from_str::<Value>(&answer).unwrap()["ok"].take()
}

fn answers(file: &str, run: impl Fn(&[u8]) -> Value) {
    let path = format!("{}/../../fixtures/{file}.json", env!("CARGO_MANIFEST_DIR"));
    let mut cases: Vec<Value> =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let update = std::env::var_os("UPDATE_FIXTURES").is_some();
    for case in &mut cases {
        let mut input = case.clone();
        let given = input.as_object_mut().unwrap();
        given.retain(|key, _| key != "name" && key != "expected");
        let answer = run(input.to_string().as_bytes());
        if update {
            case["expected"] = answer;
        } else {
            assert_eq!(case["expected"], answer, "{}", case["name"]);
        }
    }
    if update {
        let text = serde_json::to_string_pretty(&cases).unwrap();
        std::fs::write(path, text + "\n").unwrap();
    }
}

#[test]
fn a_bad_input_is_an_error() {
    assert!(buildclue_json::detect(b"{").starts_with(r#"{"error":"#));
    assert!(buildclue_json::detect(br#"{"options":{"nope":1}}"#).contains("nope"));
}
