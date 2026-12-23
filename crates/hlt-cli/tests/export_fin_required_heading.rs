//! `export-fin` 필수 표제 관문: 명세서에 필수 식별항목(E-245)이 빠지면 제출파일을 만들지 않는다.
//! 원문에 그 절이 정말 없을 때만 `--allow-missing-heading "표제=사유"` 로 지나가고, 사유는 결과에 남는다.
//! E-249(묶음 표제 바로 아래 본문)는 접수된 실물이 있어 막지 않고 경고만.

use std::process::Command;

fn cli(arguments: &[&str]) -> (Option<i32>, serde_json::Value) {
    let output = Command::new(env!("CARGO_BIN_EXE_hlt-cli"))
        .args(arguments)
        .output()
        .unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    (
        output.status.code(),
        serde_json::from_str(stdout.trim_end()).unwrap(),
    )
}

const SUMMARY: &str = "<summary-of-invention><tech-solution><p num=\"0003\">해결 문단이다.</p></tech-solution></summary-of-invention>";

/// 국내 명세서 필수 표제를 다 갖춘 합성 XML — `summary` 가 비면 【발명의 내용】이 없다.
fn spec_xml(summary: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<KIPO><PatentCAFDOC>
<description><invention-title>시험 장치{{TEST APPARATUS}}</invention-title>
<technical-field><p num="0001">본 발명은 시험 장치에 관한 것이다.</p></technical-field>
<background-art><p num="0002">배경 문단이다.</p></background-art>
{summary}
<description-of-embodiments><p num="0004">구체 문단이다.</p></description-of-embodiments>
</description>
<claims><claim num="1"><claim-text>몸체를 포함하는 장치.</claim-text></claim></claims>
<abstract><summary><p num="0001a">시험 장치.</p></summary></abstract>
</PatentCAFDOC></KIPO>"#
    )
}

struct Case {
    dir: tempfile::TempDir,
}

impl Case {
    fn new(xml: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let case = Case { dir };
        std::fs::write(case.path("spec.xml"), xml).unwrap();
        let (code, value) = cli(&[
            "generate-hlt",
            &case.path("spec.xml"),
            &case.path("spec.HLT"),
            "--dialect",
            "patent-specification-ko",
        ]);
        assert_eq!(code, Some(0), "{value}");
        case
    }

    fn path(&self, name: &str) -> String {
        self.dir.path().join(name).to_str().unwrap().to_string()
    }

    fn export(&self, input: &str, extra: &[&str]) -> (Option<i32>, serde_json::Value) {
        let (hlt, fin) = (self.path(input), self.path("spec.fin"));
        let mut args = vec![
            "export-fin",
            hlt.as_str(),
            fin.as_str(),
            "--hlz-name",
            "spec.hlz",
            "--app-date",
            "2026-11-09",
            "--app-time",
            "1762650000",
        ];
        args.extend_from_slice(extra);
        cli(&args)
    }
}

#[test]
fn refuses_a_specification_without_a_required_heading() {
    let case = Case::new(&spec_xml(""));
    let (code, value) = case.export("spec.HLT", &[]);
    assert_ne!(code, Some(0), "{value}");
    assert_eq!(
        value["error"]["details"]["reason"],
        "required_heading_missing"
    );
    assert_eq!(
        value["error"]["details"]["missing"], "발명의 내용",
        "{value}"
    );
    assert!(!std::path::Path::new(&case.path("spec.fin")).exists());
}

/// 번역하다 남은 영문 표제(【FIG. 1】) 하나가 관문을 끄지 않는다.
#[test]
fn an_english_heading_does_not_switch_the_gate_off() {
    let case = Case::new(&spec_xml(""));
    let session =
        hlt_core::EditorSession::open(std::path::Path::new(&case.path("spec.HLT"))).unwrap();
    let last = session
        .paragraphs()
        .into_iter()
        .rfind(|p| p.text == "시험 장치.")
        .unwrap()
        .id;
    std::fs::write(
        case.path("ops.json"),
        serde_json::json!({"operations": [{"paragraph_id": last, "text": "시험 장치.\n【FIG. 1】\n그림 자리."}]})
            .to_string(),
    )
    .unwrap();
    let (code, value) = cli(&[
        "edit-as-new",
        &case.path("spec.HLT"),
        &case.path("fig.HLT"),
        "--operations",
        &case.path("ops.json"),
    ]);
    assert_eq!(code, Some(0), "{value}");
    let (code, value) = case.export("fig.HLT", &[]);
    assert_ne!(code, Some(0), "{value}");
    assert_eq!(
        value["error"]["details"]["missing"], "발명의 내용",
        "{value}"
    );
    assert!(!std::path::Path::new(&case.path("spec.fin")).exists());
}

#[test]
fn passes_when_the_missing_heading_is_allowed_with_a_reason() {
    let case = Case::new(&spec_xml(""));
    let (code, value) = case.export(
        "spec.HLT",
        &["--allow-missing-heading", "발명의 내용=원문에 없음"],
    );
    assert_eq!(code, Some(0), "{value}");
    assert_eq!(
        value["result"]["allowed_missing"],
        serde_json::json!([{"heading": "발명의 내용", "reason": "원문에 없음"}])
    );
}

#[test]
fn allowing_another_heading_does_not_let_this_one_through() {
    let case = Case::new(&spec_xml(""));
    let (code, value) = case.export(
        "spec.HLT",
        &["--allow-missing-heading", "기술분야=원문에 없음"],
    );
    assert_ne!(code, Some(0), "{value}");
    assert_eq!(value["error"]["details"]["missing"], "발명의 내용");
}

#[test]
fn allow_needs_a_heading_and_a_reason() {
    let case = Case::new(&spec_xml(""));
    for bad in ["발명의 내용", "발명의 내용=", "=사유"] {
        let (hlt, fin) = (case.path("spec.HLT"), case.path("spec.fin"));
        let status = Command::new(env!("CARGO_BIN_EXE_hlt-cli"))
            .args([
                "export-fin",
                &hlt,
                &fin,
                "--hlz-name",
                "spec.hlz",
                "--app-date",
                "2026-11-09",
                "--app-time",
                "1762650000",
                "--allow-missing-heading",
                bad,
            ])
            .output()
            .unwrap()
            .status;
        assert_ne!(status.code(), Some(0), "{bad}");
        assert!(!std::path::Path::new(&fin).exists(), "{bad}");
    }
}

#[test]
fn a_complete_specification_passes_unchanged() {
    let case = Case::new(&spec_xml(SUMMARY));
    let (code, value) = case.export("spec.HLT", &[]);
    assert_eq!(code, Some(0), "{value}");
    assert_eq!(value["result"]["allowed_missing"], serde_json::json!([]));
}

#[test]
fn body_right_under_a_container_heading_only_warns() {
    let case = Case::new(&spec_xml(SUMMARY));
    let session =
        hlt_core::EditorSession::open(std::path::Path::new(&case.path("spec.HLT"))).unwrap();
    let sub = session
        .paragraphs()
        .into_iter()
        .find(|p| p.text.trim() == "【과제의 해결 수단】")
        .unwrap()
        .id;
    std::fs::write(
        case.path("ops.json"),
        serde_json::json!({"operations": [{"paragraph_id": sub, "text": "묶음 바로 아래 본문."}]})
            .to_string(),
    )
    .unwrap();
    let (code, value) = cli(&[
        "edit-as-new",
        &case.path("spec.HLT"),
        &case.path("e249.HLT"),
        "--operations",
        &case.path("ops.json"),
    ]);
    assert_eq!(code, Some(0), "{value}");
    let (code, value) = case.export("e249.HLT", &[]);
    assert_eq!(code, Some(0), "{value}");
    let warnings = value["warnings"].as_array().unwrap();
    assert!(
        warnings
            .iter()
            .any(|w| w.as_str().unwrap().contains("E-249")),
        "{value}"
    );
}

/// 제출파일에 제자리가 없는 표제(내용이 앞 항목에 붙는다)는 만들되 경고로 이름을 댄다 — 말없이 합쳐졌다.
#[test]
fn a_heading_without_a_place_in_the_submission_file_warns() {
    let case = Case::new(&spec_xml(SUMMARY));
    let body = hlt_core::EditorSession::open(std::path::Path::new(&case.path("spec.HLT")))
        .unwrap()
        .paragraphs()
        .into_iter()
        .find(|p| p.text == "구체 문단이다.")
        .unwrap()
        .id;
    let text = "구체 문단이다.\n【표 1】\n\n표로 쓰려던 글이다.\n【산업상 이용가능성】\n산업에 쓴다.\n【실시예 1】\n실시예 글이다.";
    std::fs::write(
        case.path("ops.json"),
        serde_json::json!({"operations": [{"paragraph_id": body, "text": text}]}).to_string(),
    )
    .unwrap();
    let (code, value) = cli(&[
        "edit-as-new",
        &case.path("spec.HLT"),
        &case.path("industrial.HLT"),
        "--operations",
        &case.path("ops.json"),
    ]);
    assert_eq!(code, Some(0), "{value}");
    for (input, count) in [("spec.HLT", 0), ("industrial.HLT", 3)] {
        let xml = case.path(&format!("{input}.xml"));
        for (code, value) in [
            case.export(input, &["--overwrite"]),
            cli(&["export-kipo-xml", &case.path(input), &xml]),
        ] {
            assert_eq!(code, Some(0), "{value}");
            let warnings = value["warnings"].as_array().unwrap();
            assert_eq!(warnings.len(), count, "{value}");
            // 표 없는 【표 1】 은 바로 아래가 빈 줄이라 글은 남고 표제만 빠진다.
            for (warning, heading) in
                warnings
                    .iter()
                    .zip(["【표 1】", "【산업상 이용가능성】", "【실시예 1】"])
            {
                assert!(warning.as_str().unwrap().starts_with(heading), "{value}");
            }
        }
        // 글은 그대로 실린다(표제만 빠진다).
        let xml = std::fs::read_to_string(xml).unwrap();
        for text in ["산업에 쓴다.", "표로 쓰려던 글이다.", "실시예 글이다."] {
            assert_eq!(xml.matches(text).count(), count / 3, "{xml}");
        }
        assert!(!xml.contains("실시예 1"), "{xml}");
    }
}

/// 사유를 받고 지나간 표제는 경고에서 빼지만, 청구항이 하나도 없다는 E-245 는 남긴다 — 청구항 없는 제출파일이 말없이 나갔다.
#[test]
fn a_filing_without_any_claim_warns_even_when_a_heading_is_allowed() {
    let case = Case::new(&spec_xml(""));
    let claim = hlt_core::EditorSession::open(std::path::Path::new(&case.path("spec.HLT")))
        .unwrap()
        .paragraphs()
        .into_iter()
        .find(|p| p.text.trim() == "【청구항 1】")
        .unwrap()
        .id;
    let body = claim.replace(
        claim.rsplit(':').next().unwrap(),
        &(claim.rsplit(':').next().unwrap().parse::<u32>().unwrap() + 1).to_string(),
    );
    std::fs::write(
        case.path("ops.json"),
        serde_json::json!({"operations": [
            {"paragraph_id": claim, "text": ""}, {"paragraph_id": body, "text": ""},
        ]})
        .to_string(),
    )
    .unwrap();
    let (code, value) = cli(&[
        "edit-as-new",
        &case.path("spec.HLT"),
        &case.path("none.HLT"),
        "--operations",
        &case.path("ops.json"),
    ]);
    assert_eq!(code, Some(0), "{value}");
    let (code, value) = case.export(
        "none.HLT",
        &["--allow-missing-heading", "발명의 내용=원문에 없음"],
    );
    assert_eq!(code, Some(0), "{value}");
    let warnings: Vec<&str> = value["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|warning| warning.as_str())
        .collect();
    assert_eq!(
        warnings,
        ["E-245 【청구범위】 아래 【청구항 1】이 없습니다"]
    );
    assert_eq!(
        value["result"]["allowed_missing"].as_array().unwrap().len(),
        1
    );
}
