//! `fixtures/cases.json` holds projects and their answers. The tests of every
//! language read it, so that all of them say the same.
//!
//! After a change of the detection: `UPDATE_FIXTURES=1 cargo test`, then read
//! the difference.

use serde_json::{Value, json};

#[test]
fn answers_of_the_shared_cases() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/cases.json");
    let mut cases: Vec<Value> =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let update = std::env::var_os("UPDATE_FIXTURES").is_some();
    for case in &mut cases {
        let input =
            json!({ "files": case["files"], "paths": case["paths"], "options": case["options"] });
        let input = input.to_string();
        let ok = |answer: String| serde_json::from_str::<Value>(&answer).unwrap()["ok"].take();
        let all = ok(sitescout_json::detect_all(input.as_bytes()));
        let first = ok(sitescout_json::detect(input.as_bytes()));
        assert_eq!(first, all.get(0).cloned().unwrap_or(Value::Null));
        if update {
            case["expected"] = all;
        } else {
            assert_eq!(case["expected"], all, "{}", case["name"]);
        }
    }
    if update {
        let text = serde_json::to_string_pretty(&cases).unwrap();
        std::fs::write(path, text + "\n").unwrap();
    }
}

#[test]
fn a_bad_input_is_an_error() {
    assert!(sitescout_json::detect(b"{").starts_with(r#"{"error":"#));
    assert!(sitescout_json::detect(br#"{"options":{"nope":1}}"#).contains("nope"));
}
