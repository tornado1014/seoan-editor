//! 표 바로 뒤에 붙은 표제: HLT 에서 표 다음 문단은 표 문단의 꼬리 줄이라 【청구항 2】 같은 표제가 표 문단 글 끝에 온다.
//! 제출파일은 그 꼬리를 표제로 따로 세우므로 점검도 표제로 읽고, 글을 고치는 일은 못 본 채 하지 않고 거절한다.

use std::io::Write;

use hlt_core::{
    EditorSession, GenerationDialect, HmlInline, SubmitKind, WriteOptions, load_generation_input,
    missing_required_headings, save_generated_hlt_as_new,
};

const TABLE: &str = "<표>";

/// 표 꼬리 자리에 잠깐 두는 글.
const SEAT: &str = "표 꼬리";

/// 글 줄들(`TABLE` = 표 하나)로 만든 명세서 — 표 다음 줄이 표 꼬리가 된다. 워드 읽기가 표제를 꼬리로 두는지에 기대지 않게
/// 꼬리는 글로 넣어 읽은 뒤 표제로 바꾼다.
fn session(lines: &[&str]) -> (tempfile::TempDir, EditorSession) {
    let dir = tempfile::tempdir().unwrap();
    let paragraph =
        |text: &str| format!("<w:p><w:r><w:t xml:space=\"preserve\">{text}</w:t></w:r></w:p>");
    let after_table = |at: usize| at > 0 && lines[at - 1] == TABLE;
    let body: String = lines
        .iter()
        .enumerate()
        .map(|(at, line)| {
            if *line != TABLE {
                return paragraph(if after_table(at) { SEAT } else { line });
            }
            let row = |a: &str, b: &str| {
                format!(
                    "<w:tr><w:tc>{}</w:tc><w:tc>{}</w:tc></w:tr>",
                    paragraph(a),
                    paragraph(b)
                )
            };
            format!(
                "<w:tbl><w:tblGrid><w:gridCol w:w=\"3000\"/><w:gridCol w:w=\"3000\"/></w:tblGrid>{}{}</w:tbl>",
                row("성분", "함량"),
                row("물", "10")
            )
        })
        .collect();
    let document = format!(
        "<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:body>{body}</w:body></w:document>"
    );
    let input = dir.path().join("명세서.docx");
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&input).unwrap());
    for (name, bytes) in [
        ("[Content_Types].xml", "<Types/>"),
        ("word/document.xml", document.as_str()),
        (
            "word/_rels/document.xml.rels",
            "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"/>",
        ),
    ] {
        zip.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(bytes.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
    let (mut document, payloads, _) = load_generation_input(&input).unwrap();
    let mut tails = (0..lines.len())
        .filter(|at| after_table(*at))
        .map(|at| lines[at]);
    for table in document
        .paragraphs
        .iter_mut()
        .filter(|p| p.table_id.is_some())
    {
        assert_eq!(table.tail_text, SEAT);
        let tail = tails.next().unwrap();
        table.text = tail.into();
        table.tail_text = tail.into();
        for inline in &mut table.inlines {
            if let HmlInline::Text { text, .. } = inline {
                *text = tail.into();
            }
        }
    }
    let hlt = dir.path().join("명세서.HLT");
    save_generated_hlt_as_new(
        &input,
        &document,
        GenerationDialect::PatentSpecificationKo,
        &payloads,
        &hlt,
        WriteOptions::default(),
    )
    .unwrap();
    let session = EditorSession::open(&hlt).unwrap();
    (dir, session)
}

const HEAD: [&str; 12] = [
    "【발명의 설명】",
    "【발명의 명칭】",
    "조성물{COMPOSITION}",
    "【기술분야】",
    "조성물에 관한 것이다.",
    "【발명의 배경이 되는 기술】",
    "배경 문단이다.",
    "【발명의 내용】",
    "【해결하고자 하는 과제】",
    "과제 문단이다.",
    "【발명을 실시하기 위한 구체적인 내용】",
    "구체 문단이다.",
];
const TAIL: [&str; 4] = ["【요약서】", "【요약】", "조성물.", "【대표도】"];

fn lines<'a>(parts: &[&[&'a str]]) -> Vec<&'a str> {
    parts.concat()
}

/// 표가 있는 제1항 바로 뒤가 【청구항 2】.
fn claims() -> Vec<&'static str> {
    lines(&[
        &HEAD,
        &[
            "【청구범위】",
            "【청구항 1】",
            "다음 성분을 포함하는 조성물:",
            TABLE,
            "【청구항 2】",
            "제1항에 있어서, 물을 포함하는 조성물.",
            "【청구항 3】",
            "제2항에 있어서, 10 부를 포함하는 조성물.",
        ],
        &TAIL[..3],
    ])
}

/// `heading` 이 표 문단의 꼬리에 붙어 있는가(이 시험의 전제).
fn in_table_tail(session: &EditorSession, heading: &str) -> bool {
    session
        .paragraphs()
        .iter()
        .any(|p| p.text.contains('\u{12}') && p.text.ends_with(heading))
}

fn texts(session: &EditorSession) -> Vec<String> {
    session.paragraphs().into_iter().map(|p| p.text).collect()
}

fn detail(error: &hlt_core::CoreError, key: &str) -> String {
    error.details.get(key).cloned().unwrap_or_default()
}

#[test]
fn checks_read_the_heading_after_a_table() {
    // 필수 표제: 【발명의 배경이 되는 기술】의 표 바로 뒤가 【발명의 내용】.
    let mut required = lines(&[
        &HEAD,
        &["【청구범위】", "【청구항 1】", "물을 포함하는 조성물."],
        &TAIL[..3],
    ]);
    required.insert(7, TABLE);
    let (_dir, session) = session(&required);
    assert!(in_table_tail(&session, "【발명의 내용】"));
    assert_eq!(
        missing_required_headings(&session.paragraphs()),
        Vec::<&str>::new()
    );
    // 배경기술의 표에는 【표 N】 표제가 없을 뿐이다 — 표제가 빠졌다(E-245) · 대괄호(E-303)는 거짓이다.
    let codes: Vec<_> = session
        .submission_checks()
        .into_iter()
        .filter_map(|issue| issue.code)
        .collect();
    assert!(
        codes
            .iter()
            .all(|code| !["E-245", "E-303", "E-252"].contains(code)),
        "{codes:?}"
    );
}

#[test]
fn a_claim_heading_after_a_table_is_a_claim() {
    let (_dir, mut session) = session(&claims());
    assert!(in_table_tail(&session, "【청구항 2】"));
    // 제3항의 「제2항」은 있는 항이다.
    assert_eq!(session.claim_citation_issues(), []);
    let issues = session.submission_checks();
    assert!(
        issues.iter().all(|issue| issue.kind != SubmitKind::Citation
            && issue.code != Some("E-252")
            && issue.code != Some("E-303")),
        "{issues:?}"
    );

    // 글을 고치는 일은 그 표제를 대며 거절한다 — 문서는 그대로.
    let before = texts(&session);
    let refused = |error: hlt_core::CoreError| {
        assert_eq!(detail(&error, "reason"), "heading_in_table_tail");
        assert_eq!(detail(&error, "heading"), "【청구항 2】");
    };
    refused(hlt_core::claim_renumber(&session.paragraphs()).unwrap_err());
    let proposed = [hlt_core::ProposedClaim {
        number: "3".into(),
        before: vec!["제2항에 있어서, 10 부를 포함하는 조성물.".into()],
        after: vec!["제2항에 있어서, 20 부를 포함하는 조성물.".into()],
    }];
    refused(session.apply_review(&proposed, true, &[]).unwrap_err());
    // 제1항을 내용까지 지우면 표만 남아 앞 항에 붙는다.
    let error = session
        .remove_items("청구항", &["1".to_string()])
        .unwrap_err();
    assert_eq!(detail(&error, "reason"), "table_paragraph");
    assert_eq!(texts(&session), before);

    // 안내한 대로 표를 지우고 앞 문단 아래에 다시 넣으면 표제가 떨어진다(저장해 다시 열어도).
    let table = session.document.tables[0].id.clone();
    session.delete_table(&table).unwrap();
    let previous = session
        .paragraphs()
        .into_iter()
        .find(|p| p.text == "다음 성분을 포함하는 조성물:")
        .unwrap()
        .id;
    session.insert_table(&previous, 2, 2).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("다시.HLT");
    session.save_as(&out).unwrap();
    let again = EditorSession::open(&out).unwrap();
    assert!(again.paragraphs().iter().any(|p| p.text == "【청구항 2】"));
    assert!(hlt_core::claim_renumber(&again.paragraphs()).is_ok());
}

/// 앞 항이 표로 끝나고 【요약서】가 그 표 꼬리에 붙었으면 새 항을 끼울 자리가 항과 표 사이뿐이다.
#[test]
fn a_new_claim_is_not_put_between_a_claim_and_its_table() {
    let (_dir, mut session) = session(&lines(&[
        &HEAD,
        &[
            "【청구범위】",
            "【청구항 1】",
            "다음 성분을 포함하는 조성물:",
            TABLE,
        ],
        &TAIL[..3],
    ]));
    assert!(in_table_tail(&session, "【요약서】"));
    let before = texts(&session);
    let claim = |number: &str, before: &[&str], after: &str| hlt_core::ProposedClaim {
        number: number.into(),
        before: before.iter().map(|t| t.to_string()).collect(),
        after: vec![after.to_string()],
    };
    let outcome = session
        .apply_review(
            &[
                claim("1", &["다음 성분을 포함하는 조성물:"], "새 조성물."),
                claim("2", &[], "제1항에 있어서, 물을 포함하는 조성물."),
            ],
            true,
            &[],
        )
        .unwrap();
    assert_eq!(
        outcome.claims_failed,
        [
            ("1".to_string(), "표 · 그림이 든 청구항".to_string()),
            ("2".to_string(), "앞 항이 표로 끝납니다".to_string())
        ]
    );
    assert_eq!(texts(&session), before);
}
