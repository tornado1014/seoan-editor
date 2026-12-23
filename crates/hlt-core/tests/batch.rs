//! 폴더 일괄 처리: HLT 만들기(있으면 건너뜀 · 실패는 까닭) · 제출 전 점검 표 · 멈추기.

use hlt_core::{GenerationDialect, batch_generate_hlt, batch_submission_checks};

#[test]
fn makes_hlts_skips_existing_reports_failures_then_checks_them() {
    let temp = tempfile::tempdir().unwrap();
    let folder = temp.path();
    let fixture =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/generate_pct.hml");
    std::fs::copy(&fixture, folder.join("a.hml")).unwrap();
    std::fs::copy(&fixture, folder.join("c.HML")).unwrap();
    std::fs::write(folder.join("c.HLT"), b"not an hlt").unwrap();
    std::fs::write(folder.join("b.xml"), b"<broken").unwrap();
    std::fs::write(folder.join("notes.txt"), b"skip me").unwrap();

    let mut seen = Vec::new();
    let rows = batch_generate_hlt(folder, GenerationDialect::PctPatent, |at, total, file| {
        seen.push(format!("{}/{total} {file}", at + 1));
        true
    });
    assert_eq!(seen, ["1/3 a.hml", "2/3 b.xml", "3/3 c.HML"]);
    let summary: Vec<(&str, &str)> = rows
        .iter()
        .map(|row| (row.file.as_str(), row.status.as_str()))
        .collect();
    assert_eq!(
        summary,
        [("a.hml", "만듦"), ("b.xml", "실패"), ("c.HML", "있음")]
    );
    assert_eq!(rows[0].detail, "a.HLT");
    assert!(!rows[1].detail.is_empty(), "실패 까닭");
    assert_eq!(
        std::fs::read(folder.join("c.HLT")).unwrap(),
        b"not an hlt",
        "있는 파일은 덮지 않는다"
    );
    assert!(hlt_core::EditorSession::open(&folder.join("a.HLT")).is_ok());

    let checks = batch_submission_checks(folder, |_, _, _| true);
    let files: Vec<&str> = checks.iter().map(|row| row.file.as_str()).collect();
    assert_eq!(files, ["a.HLT", "c.HLT"]);
    assert_eq!(checks[0].error, None);
    assert!(checks[1].error.is_some(), "열 수 없는 파일은 까닭을 적는다");

    let none = batch_generate_hlt(folder, GenerationDialect::PctPatent, |_, _, _| false);
    assert!(none.iter().all(|row| row.status == "멈춤"), "{none:?}");

    // 멈추기: 둘째부터는 「멈춤」.
    let stopped = batch_submission_checks(folder, |at, _, _| at == 0);
    assert_eq!(stopped[0].error, None);
    assert_eq!(stopped[1].error.as_deref(), Some("멈춤"));
}

/// 옮기지 못한 것(각주 …)은 「만듦」 줄에, 거절한 워드는 까닭과 자리를 「실패」 줄에 적는다.
#[test]
fn word_import_losses_and_refusals_show_in_the_row() {
    let temp = tempfile::tempdir().unwrap();
    let word = |name: &str, inside: &str| {
        let mut zip = zip::ZipWriter::new(std::fs::File::create(temp.path().join(name)).unwrap());
        for (part, content) in [
            ("[Content_Types].xml", "<Types/>".to_string()),
            (
                "word/_rels/document.xml.rels",
                "<Relationships/>".to_string(),
            ),
            (
                "word/document.xml",
                format!(
                    r#"<w:document xmlns:w="w"><w:body><w:p><w:r><w:t>【발명의 설명】</w:t></w:r></w:p><w:p>{inside}</w:p></w:body></w:document>"#
                ),
            ),
        ] {
            zip.start_file(part, zip::write::SimpleFileOptions::default())
                .unwrap();
            std::io::Write::write_all(&mut zip, content.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
    };
    let text = "<w:r><w:t>본문 문단</w:t></w:r>";
    word("a.docx", text);
    word(
        "b.docx",
        &format!("{text}<w:r><w:footnoteReference/></w:r>"),
    );
    word("c.docx", &format!("<w:ins>{text}</w:ins>"));
    let rows = batch_generate_hlt(
        temp.path(),
        GenerationDialect::PatentSpecificationKo,
        |_, _, _| true,
    );
    assert_eq!(rows[0].detail, "a.HLT");
    assert_eq!(
        (rows[1].status.as_str(), rows[1].detail.as_str()),
        (
            "만듦",
            "b.HLT · 각주 · 미주 1곳은 옮기지 않았습니다(처음 나온 곳: 「본문 문단」 문단)"
        )
    );
    assert_eq!(rows[2].status, "실패");
    assert!(
        rows[2].detail.contains("변경 내용(추적)") && rows[2].detail.contains("「본문 문단」 문단"),
        "{}",
        rows[2].detail
    );
}
