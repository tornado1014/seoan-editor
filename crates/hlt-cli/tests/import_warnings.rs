//! 워드에서 옮기지 못한 것(각주 · 자동 번호 …)은 `generate-hlt` · `inspect-docx` 의 `warnings` 에 나온다.

mod support;

use std::io::{Cursor, Write};
use std::process::Command;

use zip::{ZipWriter, write::SimpleFileOptions};

fn cli(arguments: &[&str]) -> serde_json::Value {
    let output = Command::new(env!("CARGO_BIN_EXE_hlt-cli"))
        .args(arguments)
        .output()
        .unwrap();
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(support::command_schema_accepts(&value), "{value}");
    value
}

fn word(path: &std::path::Path, body: &str) {
    let mut bytes = Cursor::new(Vec::new());
    let mut zip = ZipWriter::new(&mut bytes);
    for (name, content) in [
        ("[Content_Types].xml", "<Types/>".to_string()),
        (
            "word/document.xml",
            format!(
                r#"<w:document xmlns:w="w" xmlns:m="m"><w:body><w:p><w:r><w:t>【발명의 설명】</w:t></w:r></w:p>{body}</w:body></w:document>"#
            ),
        ),
        (
            "word/_rels/document.xml.rels",
            "<Relationships/>".to_string(),
        ),
    ] {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(content.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
    std::fs::write(path, bytes.into_inner()).unwrap();
}

#[test]
fn losses_of_a_word_import_are_listed_as_warnings() {
    let dir = tempfile::tempdir().unwrap();
    let path = |name: &str| dir.path().join(name).to_str().unwrap().to_string();
    let (input, output) = (path("원고.docx"), path("원고.HLT"));
    let generate = |input: &str, output: &str| {
        cli(&[
            "generate-hlt",
            input,
            output,
            "--dialect",
            "patent-specification-ko",
        ])
    };

    word(
        dir.path().join("원고.docx").as_path(),
        r#"<w:p><w:r><w:t>본문 문단</w:t><w:footnoteReference w:id="2"/></w:r></w:p>
<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>목록 하나</w:t></w:r></w:p>
<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>목록 둘</w:t></w:r></w:p>"#,
    );
    let expected = serde_json::json!([
        "각주 · 미주 1곳은 옮기지 않았습니다(처음 나온 곳: 「본문 문단」 문단)",
        "자동 번호 2곳은 글로 옮기지 않았습니다(처음 나온 곳: 「목록 하나」 문단)",
    ]);
    let value = generate(&input, &output);
    assert_eq!(value["ok"], true, "{value}");
    assert_eq!(value["warnings"], expected);
    let value = cli(&["inspect-docx", &input]);
    assert_eq!(value["warnings"], expected);
    assert!(support::docx_inspect_schema_accepts(&value["result"]));

    // 옮기지 못한 것이 없으면 경고도 없다.
    let (clean, clean_out) = (path("온전.docx"), path("온전.HLT"));
    word(
        dir.path().join("온전.docx").as_path(),
        "<w:p><w:r><w:t>본문 문단</w:t></w:r></w:p>",
    );
    assert_eq!(
        generate(&clean, &clean_out)["warnings"],
        serde_json::json!([])
    );

    // 거절은 까닭과 자리를 `details` 로.
    let (refused, refused_out) = (path("수식.docx"), path("수식.HLT"));
    word(
        dir.path().join("수식.docx").as_path(),
        "<w:p><w:r><w:t>식은 </w:t></w:r><m:oMath><m:f><m:num><m:r><m:t>a</m:t></m:r></m:num></m:f></m:oMath></w:p>",
    );
    let value = generate(&refused, &refused_out);
    assert_eq!(value["ok"], false);
    assert_eq!(value["error"]["details"]["reason"], "equation");
    assert_eq!(value["error"]["details"]["place"], "「식은 a」 문단");
    assert!(!std::path::Path::new(&refused_out).exists());
}
