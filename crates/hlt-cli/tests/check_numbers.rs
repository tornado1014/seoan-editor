//! `check-numbers`: 원문과 짝지은 문장마다 수를 견준다.

use std::{path::Path, process::Command};

use serde_json::Value;

fn run(args: &[&str]) -> (i32, Value) {
    let output = Command::new(env!("CARGO_BIN_EXE_hlt-cli"))
        .args(args)
        .output()
        .unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    (
        output.status.code().unwrap(),
        serde_json::from_str(stdout.trim_end()).unwrap(),
    )
}

fn xliff(units: &[(&str, &str)]) -> String {
    let body: String = units
        .iter()
        .enumerate()
        .map(|(index, (source, target))| {
            format!("<trans-unit id=\"{index}\"><source>{source}</source><target>{target}</target></trans-unit>")
        })
        .collect();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><xliff version=\"1.2\"><file original=\"a\" source-language=\"en\" target-language=\"ko\" datatype=\"x\"><body>{body}</body></file></xliff>"
    )
}

/// 본문 세 줄짜리 의견서(합성).
fn document(dir: &Path) -> String {
    let body = dir.join("body.txt");
    std::fs::write(
        &body,
        "두께는 25 mm이다.\n폭은 40 mm이다.\n온도는 250도이다.\n",
    )
    .unwrap();
    let hlt = dir.join("doc.HLT").to_str().unwrap().to_string();
    let (code, made) = run(&["new-opinion", &hlt, "--body", body.to_str().unwrap()]);
    assert_eq!(code, 0, "{made}");
    hlt
}

#[test]
fn a_number_that_differs_from_the_source_is_reported() {
    let dir = tempfile::tempdir().unwrap();
    let hlt = document(dir.path());
    let source = dir.path().join("source.xlf");
    std::fs::write(
        &source,
        xliff(&[
            ("The thickness is 25 mm.", "두께는 25 mm이다."),
            ("The width is 44 mm.", "폭은 40 mm이다."),
            ("The temperature is 250 degrees.", "온도는 250도이다."),
        ]),
    )
    .unwrap();

    let (code, envelope) = run(&["check-numbers", &hlt, source.to_str().unwrap()]);
    assert_eq!(code, 0, "{envelope}");
    assert_eq!(envelope["command"], "check-numbers");
    let result = &envelope["result"];
    assert_eq!(result["source_kind"], "xliff");
    assert_eq!(result["pairs"], 3);
    // 표제 문단은 원문에 짝이 없다 — 대조하지 못한 문단으로 드러난다.
    assert_eq!(result["target_paragraphs"], 4);
    assert_eq!(result["unpaired"].as_array().unwrap().len(), 1);
    let found = result["mismatches"].as_array().unwrap();
    assert_eq!(found.len(), 1, "{result}");
    assert_eq!(found[0]["only_in_target"], serde_json::json!(["40"]));
    assert_eq!(found[0]["only_in_source"], serde_json::json!(["44"]));
    assert!(
        found[0]["target_id"]
            .as_str()
            .unwrap()
            .starts_with("paragraph:")
    );
    assert_eq!(envelope["warnings"], serde_json::json!([]));
}

#[test]
fn nothing_paired_is_said_out_loud_not_passed_as_clean() {
    let dir = tempfile::tempdir().unwrap();
    let hlt = document(dir.path());
    let source = dir.path().join("other.xlf");
    std::fs::write(&source, xliff(&[("Unrelated 99.", "아무 상관 없는 99.")])).unwrap();

    let (code, envelope) = run(&["check-numbers", &hlt, source.to_str().unwrap()]);
    assert_eq!(code, 0, "{envelope}");
    assert_eq!(envelope["result"]["pairs"], 0);
    assert_eq!(envelope["result"]["unpaired"].as_array().unwrap().len(), 4);
    assert_eq!(envelope["result"]["mismatches"], serde_json::json!([]));
    assert_eq!(envelope["warnings"].as_array().unwrap().len(), 1);
}

#[test]
fn an_unknown_source_kind_and_bad_arguments_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let hlt = document(dir.path());
    let text = dir.path().join("source.txt");
    std::fs::write(&text, "x").unwrap();
    let (code, envelope) = run(&["check-numbers", &hlt, text.to_str().unwrap()]);
    assert_eq!(code, 2);
    assert_eq!(envelope["error"]["code"], "unsupported_format");

    let (code, envelope) = run(&["check-numbers", &hlt]);
    assert_eq!(code, 64);
    assert_eq!(envelope["error"]["phase"], "usage");
}
