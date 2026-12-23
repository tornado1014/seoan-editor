//! 명령 표 하나가 분기 · 도움말 · 사용법 오류 · 요청 스키마의 원천이다.

mod support;

use std::process::Command;

use serde_json::{Value, json};

fn run(args: &[&str]) -> (i32, Value) {
    let output = Command::new(env!("CARGO_BIN_EXE_hlt-cli"))
        .current_dir(support::repo_root())
        .args(args)
        .output()
        .unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert_eq!(stdout.lines().count(), 1, "stdout 은 JSON 한 줄: {stdout}");
    (
        output.status.code().unwrap(),
        serde_json::from_str(stdout.trim_end()).unwrap(),
    )
}

fn commands() -> Vec<Value> {
    let (code, help) = run(&["help"]);
    assert_eq!(code, 0);
    assert_eq!(help["ok"], true);
    let commands = help["result"]["commands"].as_array().unwrap().clone();
    assert!(commands.len() >= 35, "명령이 {} 개뿐이다", commands.len());
    commands
}

#[test]
fn every_listed_command_is_dispatched_to_its_own_handler() {
    for entry in commands() {
        let name = entry["name"].as_str().unwrap();
        let (code, envelope) = run(&[name]);
        assert_eq!(envelope["command"], name, "{name} 이 다른 처리기로 갔다");
        if envelope["ok"] == false {
            assert_eq!(code, 64, "{name}");
            assert_eq!(envelope["error"]["phase"], "usage", "{name}");
            assert_eq!(
                envelope["error"]["details"]["usage"], entry["usage"],
                "{name}"
            );
        }
    }
}

#[test]
fn help_flags_and_per_command_help_agree() {
    let (_, long) = run(&["--help"]);
    let (_, short) = run(&["-h"]);
    let (_, word) = run(&["help"]);
    assert_eq!(long["result"], word["result"]);
    assert_eq!(short["result"], word["result"]);

    let (code, by_word) = run(&["help", "inspect"]);
    let (_, by_flag) = run(&["inspect", "--help"]);
    assert_eq!(code, 0);
    assert_eq!(by_word["result"], by_flag["result"]);
    assert_eq!(by_word["result"]["name"], "inspect");
    assert!(
        by_word["result"]["usage"]
            .as_str()
            .unwrap()
            .starts_with("hlt-cli inspect ")
    );
}

#[test]
fn an_unknown_command_names_the_nearest_one() {
    let (code, envelope) = run(&["inspct", "x.HLT"]);
    assert_eq!(code, 64);
    support::validate_error_envelope(&envelope);
    assert_eq!(envelope["command"], "help");
    assert_eq!(envelope["error"]["phase"], "usage");
    assert_eq!(envelope["error"]["details"]["given"], "inspct");
    assert_eq!(envelope["error"]["details"]["did_you_mean"], "inspect");
    assert!(
        envelope["error"]["details"]["commands"]
            .as_str()
            .unwrap()
            .split(' ')
            .any(|name| name == "print-pdf")
    );

    let (_, far) = run(&["frobnicate"]);
    assert!(far["error"]["details"].get("did_you_mean").is_none());
    let (_, unknown_topic) = run(&["help", "inspct"]);
    assert_eq!(unknown_topic["error"]["details"]["did_you_mean"], "inspect");
}

#[test]
fn the_contract_schema_lists_exactly_the_commands_of_the_table() {
    let schema: Value = serde_json::from_slice(
        &std::fs::read(support::repo_root().join("contracts/command-v1.schema.json")).unwrap(),
    )
    .unwrap();
    let mut listed: Vec<String> = schema["properties"]["command"]["enum"]
        .as_array()
        .unwrap()
        .iter()
        .map(|name| name.as_str().unwrap().to_string())
        .collect();
    let mut table: Vec<String> = commands()
        .iter()
        .map(|entry| entry["name"].as_str().unwrap().to_string())
        .collect();
    table.push("help".into());
    listed.sort();
    table.sort();
    assert_eq!(listed, table);
}

/// 스킬 문서(`skills/seoan/SKILL.md`)가 모르는 명령은 하네스가 못 쓴다 — 명령을 더하면 문서에도 적는다.
#[test]
fn the_skill_document_mentions_every_command() {
    let skill =
        std::fs::read_to_string(support::repo_root().join("skills/seoan/SKILL.md")).unwrap();
    let words: std::collections::BTreeSet<&str> = skill
        .split(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '-'))
        .collect();
    let missing: Vec<String> = commands()
        .iter()
        .map(|entry| entry["name"].as_str().unwrap().to_string())
        .filter(|name| !words.contains(name.as_str()))
        .collect();
    assert!(missing.is_empty(), "SKILL.md 에 없는 명령: {missing:?}");
}

fn request_schema(command: &str) -> jsonschema::JSONSchema {
    let (_, help) = run(&["help", command]);
    let schema = help["result"]["request_schema"].clone();
    assert!(schema.is_object(), "{command} 에 요청 스키마가 없다");
    jsonschema::JSONSchema::compile(&schema).unwrap()
}

#[test]
fn request_schemas_accept_what_the_reader_accepts_and_refuse_what_it_refuses() {
    let text = request_schema("edit-plan-variable");
    let good = json!({
        "expected_revision": "42",
        "operations": [{ "paragraph_id": "paragraph:3", "expected_text_sha256": "AB", "replacement": "새 글" }],
    });
    assert!(text.is_valid(&good));
    let mut extra = good.clone();
    extra["operations"][0]["note"] = json!("x");
    assert!(!text.is_valid(&extra), "모르는 필드를 받았다");
    let mut number = good.clone();
    number["expected_revision"] = json!(42);
    assert!(!text.is_valid(&number), "판 번호는 글이어야 한다");

    let table = request_schema("table-plan");
    assert!(table.is_valid(&json!({
        "operations": [
            { "kind": "new_table", "paragraph_id": "paragraph:1", "rows": 2, "columns": 3 },
            { "kind": "merge", "table_id": "table:0", "row": 0, "column": 0, "row_end": 1, "column_end": 1 },
        ],
    })));
    assert!(
        !table.is_valid(&json!({ "operations": [{ "kind": "explode", "table_id": "table:0" }] }))
    );

    for command in [
        "save-variable-as-new",
        "format-plan",
        "cell-format-plan",
        "save-table-as-new",
        "set-paragraph-shapes-as-new",
        "edit-as-new",
    ] {
        request_schema(command);
    }
    let (_, plain) = run(&["help", "verify"]);
    assert!(plain["result"].get("request_schema").is_none());
}

#[test]
fn usage_errors_are_envelopes_for_every_command() {
    // 예전에는 이 다섯이 글 줄(`usage: …`)을 stdout 에 썼다.
    for name in [
        "export-kipo-xml",
        "export-fin",
        "export-amendment",
        "validate-kipo-xml",
        "check-claims",
    ] {
        let (code, envelope) = run(&[name]);
        assert_eq!(code, 64, "{name}");
        assert_eq!(envelope["error"]["phase"], "usage", "{name}");
    }
}
