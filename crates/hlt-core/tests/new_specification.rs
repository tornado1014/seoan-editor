//! 새 명세서: 통특기 2026.11.05 판 「국내출원 새문서」로 만든 빈 명세서(fixtures/new_spec)가 정답지다.
//! 같은 선택사항으로 서안이 만든 문서의 문단 글 차례와 문단 모양(정렬 · 들여쓰기)이 같아야 한다.

use hlt_core::{EditorSession, SpecKind, SpecOptions, save_new_specification};

fn fixture(name: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/new_spec")
        .join(name)
}

/// (글, 정렬, 들여쓰기) 문단 차례.
fn shape(path: &std::path::Path) -> Vec<(String, String, i64)> {
    let session = EditorSession::open(path).unwrap();
    session
        .document
        .paragraphs
        .iter()
        // 통특기 바탕 문단은 정렬이 「기본 모양」(default)이고, 서안이 고쳐 구우면 같은 정렬을 「양쪽」(justified)으로 적는다
        // — 서안이 고친 모든 문서가 그렇다(이 기능의 차이가 아니다).
        .map(|p| {
            let align = if p.align == "default" {
                "justified".to_string()
            } else {
                p.align.clone()
            };
            (p.text.trim().to_string(), align, i64::from(p.indent_raw))
        })
        .collect()
}

fn made(kind: SpecKind, options: SpecOptions) -> Vec<(String, String, i64)> {
    let temp = tempfile::tempdir().unwrap();
    let out = temp.path().join("새 명세서.HLT");
    save_new_specification(&out, kind, options).unwrap();
    shape(&out)
}

#[test]
fn new_specifications_match_what_the_editor_makes() {
    let full = SpecOptions {
        drawings: true,
        ..Default::default()
    };
    for (name, kind, options) in [
        ("patent_plain.HLT", SpecKind::Patent, SpecOptions::default()),
        (
            "patent_deferred.HLT",
            SpecKind::Patent,
            SpecOptions {
                deferred: true,
                ..full
            },
        ),
        (
            "patent_industrial.HLT",
            SpecKind::Patent,
            SpecOptions {
                industrial: true,
                ..full
            },
        ),
        ("pct_plain.HLT", SpecKind::Pct, SpecOptions::default()),
    ] {
        assert_eq!(made(kind, options), shape(&fixture(name)), "{name}");
    }
}

#[test]
fn utility_keeps_drawings_and_pct_has_no_deferral() {
    let utility = made(SpecKind::Utility, SpecOptions::default());
    assert!(
        utility.iter().any(|(t, ..)| t == "【도면】"),
        "실용신안은 도면이 늘 있다"
    );
    assert!(utility.iter().any(|(t, ..)| t == "【고안의 명칭】"));
    // 실용신안도 선택사항은 특허와 같은 규칙(제출유예 → 청구범위 빠짐 · 산업 → 【부호의 설명】 앞 · 같은 정렬).
    let options = SpecOptions {
        deferred: true,
        industrial: true,
        ..Default::default()
    };
    let utility = made(SpecKind::Utility, options);
    let texts: Vec<&str> = utility.iter().map(|(t, ..)| t.as_str()).collect();
    assert!(!texts.contains(&"【청구범위】"));
    let at = texts
        .iter()
        .position(|t| *t == "【산업상 이용가능성】")
        .unwrap();
    assert_eq!(texts[at + 2], "【부호의 설명】");
    assert_eq!(utility[at].1, utility[at + 2].1, "다른 표제와 같은 정렬");
    let pct = made(
        SpecKind::Pct,
        SpecOptions {
            deferred: true,
            drawings: true,
            ..Default::default()
        },
    );
    assert!(
        pct.iter().any(|(t, ..)| t == "【청구범위】"),
        "PCT 는 제출유예가 없다"
    );
}

#[test]
fn new_specifications_pass_the_structure_checks() {
    let temp = tempfile::tempdir().unwrap();
    for (n, (kind, industrial)) in [
        (SpecKind::Patent, true),
        (SpecKind::Utility, false),
        (SpecKind::Pct, true),
    ]
    .into_iter()
    .enumerate()
    {
        let out = temp.path().join(format!("{n}.HLT"));
        save_new_specification(
            &out,
            kind,
            SpecOptions {
                drawings: true,
                industrial,
                ..Default::default()
            },
        )
        .unwrap();
        let codes: Vec<_> = EditorSession::open(&out)
            .unwrap()
            .submission_checks()
            .into_iter()
            .filter_map(|issue| issue.code)
            .filter(|code| matches!(*code, "E-244" | "E-201" | "E-249"))
            .collect();
        assert!(codes.is_empty(), "{kind:?} {codes:?}");
    }
}

/// 실용신안(문서 종류 142)도 고쳐 굽는다: 글을 쓰고 저장해 다시 열면 그 글이 있고 종류는 그대로 142(실용신안)다.
#[test]
fn a_new_utility_model_specification_is_editable() {
    let temp = tempfile::tempdir().unwrap();
    let out = temp.path().join("실용.HLT");
    save_new_specification(&out, SpecKind::Utility, SpecOptions::default()).unwrap();
    let mut session = EditorSession::open(&out).unwrap();
    assert!(session.editable(), "실용신안을 고칠 수 있다");
    let paragraphs = session.paragraphs();
    let at = paragraphs
        .iter()
        .position(|p| p.text.trim() == "【고안의 명칭】")
        .unwrap();
    let title = paragraphs[at + 1].id.clone();
    session
        .replace_text(&title, "시험 기구{TEST TOOL}")
        .unwrap();
    let saved = temp.path().join("실용2.HLT");
    session.save_as(&saved).unwrap();
    let reopened = EditorSession::open(&saved).unwrap();
    assert_eq!(
        reopened.document.summary.document_type_raw & 0x7fff,
        142,
        "종류가 실용신안으로 남는다"
    );
    assert!(
        reopened
            .paragraphs()
            .iter()
            .any(|p| p.text == "시험 기구{TEST TOOL}")
    );
    assert_eq!(shape(&saved).len(), shape(&out).len(), "문단 수가 그대로");
}

/// 빈 틀의 표제 아래마다 글을 채우고 도면에 그림을 넣은 명세서.
fn filled(kind: SpecKind, body: &str) -> (tempfile::TempDir, EditorSession) {
    let temp = tempfile::tempdir().unwrap();
    let out = temp.path().join("명세서.HLT");
    let options = SpecOptions {
        drawings: true,
        ..Default::default()
    };
    save_new_specification(&out, kind, options).unwrap();
    let mut session = EditorSession::open(&out).unwrap();
    let paragraphs = session.paragraphs();
    let mut edits = Vec::new();
    for pair in paragraphs.windows(2) {
        let text = match pair[0].text.trim() {
            "【고안의 명칭】" | "【발명의 명칭】" => "시험 장치{TEST APPARATUS}",
            "【도면의 간단한 설명】" => "도 1은 장치를 나타낸다.",
            "【고안을 실시하기 위한 구체적인 내용】" | "【발명을 실시하기 위한 구체적인 내용】" => {
                body
            }
            "【부호의 설명】" => "10: 몸체",
            "【청구항 1】" => "몸체를 포함하는 장치.",
            "【대표도】" => "도 1",
            "【도 1】" => continue,
            _ => "시험 문단이다.",
        };
        if pair[0].text.trim().starts_with('【') && pair[1].text.is_empty() {
            edits.push((pair[1].id.clone(), text.to_string()));
        }
    }
    session.replace_texts(&edits).unwrap();
    let mut png = Vec::new();
    image::RgbImage::from_pixel(80, 40, image::Rgb([0, 0, 0]))
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    let figure = session
        .paragraphs()
        .into_iter()
        .find(|p| p.text.trim() == "【도 1】")
        .unwrap()
        .id;
    session.insert_picture(&figure, &png).unwrap();
    (temp, session)
}

/// 다 채운 실용신안(【고안의 …】)은 특허와 같이 걸리는 것이 없고, 상세설명 점검(도면 · 부호)은 특허와 같이 걸린다.
#[test]
fn a_filled_utility_model_is_checked_like_a_patent() {
    let body = "도 1을 참조하면 장치는 몸체(10)를 포함한다.";
    for kind in [SpecKind::Patent, SpecKind::Utility] {
        let (_temp, session) = filled(kind, body);
        assert_eq!(session.submission_checks(), [], "{kind:?}");
        let (_temp, session) = filled(kind, "도 1과 도 5를 참조하면 장치는 몸체로 이루어진다.");
        let details: Vec<String> = session
            .submission_checks()
            .into_iter()
            .map(|issue| issue.detail)
            .collect();
        assert_eq!(
            details,
            [
                "「도 5」을 말하는데 【도 5】 도면이 없습니다",
                "부호 10: 본문에 한 번도 나오지 않습니다"
            ],
            "{kind:?}"
        );
    }
}
