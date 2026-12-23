//! `check-submission`: 앱의 제출 전 점검을 읽기만으로 낸다. `edit-as-new` 로 빈 서식을 채워 제출파일까지 가는 길도 함께 본다.

mod support;

use std::{path::Path, process::Command};

use serde_json::{Value, json};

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

fn ok(args: &[&str]) -> Value {
    let (code, envelope) = run(args);
    assert_eq!(code, 0, "{envelope}");
    envelope
}

fn paragraphs(hlt: &str) -> Vec<(String, String)> {
    hlt_core::EditorSession::open(Path::new(hlt))
        .unwrap()
        .paragraphs()
        .into_iter()
        .map(|paragraph| (paragraph.id, paragraph.text))
        .collect()
}

fn issues<'a>(envelope: &'a Value, kind: &str) -> Vec<&'a Value> {
    envelope["result"]["issues"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|issue| issue["kind"] == kind)
        .collect()
}

#[test]
fn reports_each_issue_with_its_grade_and_paragraph() {
    let temp = tempfile::tempdir().unwrap();
    let path = |name: &str| temp.path().join(name).to_str().unwrap().to_string();
    std::fs::write(
        path("spec.xml"),
        r#"<?xml version="1.0" encoding="UTF-8"?>
<KIPO><PatentCAFDOC>
<description><invention-title>시험 장치{TEST APPARATUS}</invention-title>
<technical-field><p num="0001">본 발명은  시험 장치에 관한 것이다.</p></technical-field>
</description>
<claims><claim num="1"><claim-text>몸체를 포함하는 장치.</claim-text></claim>
<claim num="2"><claim-text>제5항에 있어서, 덮개를 더 포함하는 장치.</claim-text></claim></claims>
<abstract><summary><p num="0001a">시험 장치.</p></summary></abstract>
</PatentCAFDOC></KIPO>"#,
    )
    .unwrap();
    ok(&[
        "generate-hlt",
        &path("spec.xml"),
        &path("spec.HLT"),
        "--dialect",
        "patent-specification-ko",
    ]);
    let before = std::fs::read(path("spec.HLT")).unwrap();
    let envelope = ok(&["check-submission", &path("spec.HLT")]);
    assert!(support::command_schema_accepts(&envelope), "{envelope}");
    assert_eq!(envelope["command"], "check-submission");

    // 없는 항을 인용한 청구항 2 = 오류 · 그 표제 문단을 가리킨다.
    let citation = issues(&envelope, "citation");
    assert_eq!(citation.len(), 1, "{envelope}");
    assert_eq!(citation[0]["severity"], "error");
    let texts = paragraphs(&path("spec.HLT"));
    let (_, at) = texts
        .iter()
        .find(|(id, _)| citation[0]["paragraph_id"] == *id)
        .unwrap();
    assert_eq!(at, "【청구항 2】");
    // 공백 두 칸 = 경고.
    let spacing = issues(&envelope, "spacing");
    assert_eq!(spacing.len(), 1, "{envelope}");
    assert_eq!(spacing[0]["severity"], "warning");

    let result = &envelope["result"];
    let all = result["issues"].as_array().unwrap().len();
    assert_eq!(
        result["errors"].as_u64().unwrap() + result["warnings"].as_u64().unwrap(),
        all as u64
    );
    assert_eq!(std::fs::read(path("spec.HLT")).unwrap(), before);
}

#[test]
fn an_opinion_is_said_to_be_unchecked_and_bad_input_is_refused() {
    let temp = tempfile::tempdir().unwrap();
    let path = |name: &str| temp.path().join(name).to_str().unwrap().to_string();
    ok(&["new-opinion", &path("opinion.HLT")]);
    let envelope = ok(&["check-submission", &path("opinion.HLT")]);
    assert_eq!(envelope["result"]["issues"], json!([]));
    assert_eq!(envelope["warnings"].as_array().unwrap().len(), 1);
    // 의견서에서 보는 것은 제출파일에 못 싣는 그림 · 표뿐이다.
    let heading = paragraphs(&path("opinion.HLT"))
        .into_iter()
        .find(|(_, text)| text.starts_with('【'))
        .unwrap()
        .0;
    image::RgbImage::from_pixel(120, 40, image::Rgb([0, 0, 0]))
        .save(path("그림.png"))
        .unwrap();
    std::fs::write(
        path("ops.json"),
        json!({"operations": [{"insert_picture_after": heading, "image": path("그림.png")}]})
            .to_string(),
    )
    .unwrap();
    ok(&[
        "edit-as-new",
        &path("opinion.HLT"),
        &path("picture.HLT"),
        "--operations",
        &path("ops.json"),
    ]);
    let envelope = ok(&["check-submission", &path("picture.HLT")]);
    assert_eq!(issues(&envelope, "opinion_object").len(), 1, "{envelope}");
    assert_eq!(envelope["result"]["errors"], 1, "{envelope}");

    let (code, envelope) = run(&["check-submission", &path("missing.HLT")]);
    assert_eq!(code, 2, "{envelope}");
    let (code, envelope) = run(&["check-submission"]);
    assert_eq!(code, 64);
    assert_eq!(envelope["error"]["phase"], "usage");
}

/// 앱 없이: 빈 서식 → 빈 문단 채우기 · 그림 넣기 → 점검 → 제출파일.
#[test]
fn a_blank_form_is_filled_checked_and_exported_without_the_app() {
    let temp = tempfile::tempdir().unwrap();
    let path = |name: &str| temp.path().join(name).to_str().unwrap().to_string();
    ok(&["new-spec", &path("blank.HLT"), "--drawings"]);
    let blank = paragraphs(&path("blank.HLT"));
    let after = |heading: &str| {
        let at = blank
            .iter()
            .position(|(_, text)| text == heading)
            .unwrap_or_else(|| panic!("{heading}: {blank:?}"));
        blank[at + 1].0.clone()
    };
    let figure = blank
        .iter()
        .find(|(_, text)| text.starts_with("【도 1"))
        .unwrap();
    image::RgbImage::from_pixel(1200, 400, image::Rgb([0, 0, 0]))
        .save(path("fig1.png"))
        .unwrap();
    std::fs::write(
        path("ops.json"),
        json!({"operations": [
            {"paragraph_id": after("【기술분야】"), "text": "본 발명은 시험 장치에 관한 것이다.\n특히 덮개에 관한 것이다."},
            {"paragraph_id": after("【청구항 1】"), "text": "몸체를 포함하는 장치."},
            {"insert_picture_after": figure.0, "image": path("fig1.png")},
        ]})
        .to_string(),
    )
    .unwrap();
    ok(&[
        "edit-as-new",
        &path("blank.HLT"),
        &path("spec.HLT"),
        "--operations",
        &path("ops.json"),
    ]);
    ok(&["verify", &path("spec.HLT")]);
    let texts: Vec<String> = paragraphs(&path("spec.HLT"))
        .into_iter()
        .map(|(_, text)| text)
        .collect();
    let at = |text: &str| texts.iter().position(|line| line == text).unwrap();
    assert_eq!(
        texts[at("【기술분야】") + 1..][..2],
        [
            "본 발명은 시험 장치에 관한 것이다.",
            "특히 덮개에 관한 것이다."
        ]
    );
    let made = hlt_core::EditorSession::open(Path::new(&path("spec.HLT"))).unwrap();
    assert_eq!(made.document.images.len(), 1);
    assert_eq!(
        made.document.images[0].paragraph_id,
        format!("paragraph:{}", at(&figure.1) + 1)
    );
    // 아직 안 채운 표제들은 점검에 걸린다.
    let envelope = ok(&["check-submission", &path("spec.HLT")]);
    assert!(!issues(&envelope, "empty_heading").is_empty(), "{envelope}");

    // 도면 아래 글은 제출 XML 에 실리지 않는다 — 점검을 따로 돌리지 않아도 만들 때 알린다.
    let picture = format!("paragraph:{}", at(&figure.1) + 1);
    std::fs::write(
        path("ops.json"),
        json!({"operations": [{"paragraph_id": picture, "text": "_\n빠질 글"}]}).to_string(),
    )
    .unwrap();
    ok(&[
        "edit-as-new",
        &path("spec.HLT"),
        &path("caption.HLT"),
        "--operations",
        &path("ops.json"),
    ]);
    let envelope = ok(&[
        "export-kipo-xml",
        &path("caption.HLT"),
        &path("caption.xml"),
    ]);
    let xml = std::fs::read_to_string(path("caption.xml")).unwrap();
    assert!(!xml.contains("빠질 글"));
    let warnings = envelope["warnings"].as_array().unwrap();
    assert!(
        warnings
            .iter()
            .any(|warning| warning.as_str().unwrap().starts_with("E-240 【도 1】")),
        "{envelope}"
    );
}

/// 표 칸 글도 같은 요청에서 고친다.
#[test]
fn edit_as_new_replaces_the_text_of_a_table_cell() {
    let temp = tempfile::tempdir().unwrap();
    let path = |name: &str| temp.path().join(name).to_str().unwrap().to_string();
    ok(&["new-spec", &path("blank.HLT")]);
    let blank = paragraphs(&path("blank.HLT"));
    let at = blank
        .iter()
        .position(|(_, text)| text == "【기술분야】")
        .unwrap();
    std::fs::write(
        path("table.json"),
        json!({"operations": [
            {"kind": "new_table", "paragraph_id": blank[at + 1].0, "rows": 2, "columns": 2},
        ]})
        .to_string(),
    )
    .unwrap();
    ok(&[
        "save-table-as-new",
        &path("blank.HLT"),
        &path("table.HLT"),
        "--dialect",
        "patent-specification-ko",
        "--operations",
        &path("table.json"),
    ]);
    let cell = hlt_core::EditorSession::open(Path::new(&path("table.HLT")))
        .unwrap()
        .document
        .cells[3]
        .id
        .clone();
    std::fs::write(
        path("ops.json"),
        json!({"operations": [{"cell_id": cell, "text": "25 mm"}]}).to_string(),
    )
    .unwrap();
    ok(&[
        "edit-as-new",
        &path("table.HLT"),
        &path("cell.HLT"),
        "--operations",
        &path("ops.json"),
    ]);
    // 칸 글과 글자 서식은 파일을 연 직후에는 모른다 — 그래도 점검에 빠지지 않는다.
    let mut session = hlt_core::EditorSession::open(Path::new(&path("table.HLT"))).unwrap();
    session.replace_cell_text(&cell, "【표 1】").unwrap();
    session
        .toggle_format(&blank[at].0, 0, 6, hlt_core::CharacterFormat::Bold)
        .unwrap();
    session.save_as(Path::new(&path("marked.HLT"))).unwrap();
    let envelope = ok(&["check-submission", &path("marked.HLT")]);
    let codes: Vec<&Value> = envelope["result"]["issues"]
        .as_array()
        .unwrap()
        .iter()
        .map(|issue| &issue["code"])
        .collect();
    for code in ["E-203", "E-260"] {
        assert!(codes.contains(&&json!(code)), "{code}: {envelope}");
    }
    let edited = hlt_core::EditorSession::open(Path::new(&path("cell.HLT"))).unwrap();
    let texts: Vec<Option<String>> = edited
        .document
        .cells
        .iter()
        .map(|cell| edited.cell_text(&cell.id))
        .collect();
    assert_eq!(texts.last().unwrap().as_deref(), Some("25 mm"));
    assert_eq!(
        texts
            .iter()
            .flatten()
            .filter(|text| !text.is_empty())
            .count(),
        1
    );
}
