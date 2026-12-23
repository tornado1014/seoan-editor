use hlt_core::{
    EditorSession, KipoExportOptions, Severity, SpecKind, SpecOptions, SubmitKind,
    display_units_to_mm, display_units_to_mm_import, export_kipo_xml_path, save_new_specification,
    severity,
};
use std::path::{Path, PathBuf};

fn repo(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path)
}

#[test]
#[ignore = "실물 work/pct_a 필요(공개 저장소에 없음 · 있으면 --ignored 로)"]
fn exports_the_native_pct_file_like_the_authoritative_fin_xml() {
    // 통특기 제출 XML 기준:
    // 번호 문단 181개(0001~0179 + 0001a + 0002a), 청구항 69개, 도면 69개.
    // 밑줄 표제는 <u>…</u>, 표는 CALS 이고 열 폭은 셀 폭 × 1.25 (3600 → 4500).
    let options = KipoExportOptions {
        document_id: "1700000001".into(),
        ..KipoExportOptions::default()
    };
    let export =
        export_kipo_xml_path(&repo("work/pct_a/diagnostics/pct_a_source.HLT"), &options).unwrap();

    assert_eq!(export.paragraph_count, 179); // 본문 번호 문단 (요약 0001a, 대표도 0002a 제외)
    assert_eq!(export.claim_count, 69);
    assert_eq!(export.figure_count, 69);
    assert_eq!(export.images.len(), 69);

    assert!(
        export
            .xml
            .starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<KIPO")
    );
    assert!(
        export
            .xml
            .contains("<PCTPatentCAFDOC documentID=\"1700000001\">")
    );
    assert!(export.xml.contains("<p num=\"0001\"><u>관련 출원</u></p>"));
    let second = export.xml.split("<p num=\"0002\">").nth(1).unwrap();
    assert!(opens_with(second, 23, "d9addecc41f4491e"));
    // 표는 OASIS CALS 이고 tgroup 이 그 네임스페이스를 직접 선언해야 한다.
    // KIPO 공식 스키마(Epasl/INCLUDE/Schema/PatentCAFDOC.xsd)가 요구하고, 정본 .fin 도 같다.
    assert!(
        export
            .xml
            .contains("<tgroup xmlns='http://www.oasis-open.org/tables/exchange/1.0' cols=\"2\">")
    );
    assert!(
        export.xml.contains(
            "<colspec colnum=\"1\" align=\"justify\" colname=\"col1\" colwidth=\"4500\"/>"
        )
    );
    assert!(export.xml.contains("<title>구성품 시험 결과</title>"));
    // 표 셀 안 문자 서식. 통특기 XML 은 셀 안에 <b> 를
    // 13개 쓴다. 우리는 셀 글자를 그냥 escape 만 하고 있었다.
    assert!(
        export
            .xml
            .contains("<entry align=\"justify\" colname=\"col1\"><b>구성품</b></entry>")
    );
    assert!(
        export
            .xml
            .contains("<entry align=\"justify\" colname=\"col2\"><b>t-값</b></entry>")
    );
    assert!(
        export
            .xml
            .contains("<p num=\"0002a\"><figref num=\"1\"/></p>")
    );
    assert!(
        export
            .xml
            .contains("<claim num=\"1\"><claim-text>컴퓨터 구현 방법으로서,<br/>")
    );

    let first = &export.images[0];
    assert_eq!(first.file, "pct00001.jpg");
    assert_eq!((first.width_mm, first.height_mm), (133, 190));
}

#[test]
fn converts_display_units_to_millimetres() {
    // 실측 회귀: 표시 필드 355 → 133mm, 505 → 190mm, 256 → 96mm, 396 → 149mm.
    assert_eq!(display_units_to_mm(355), 133);
    assert_eq!(display_units_to_mm(505), 190);
    assert_eq!(display_units_to_mm(256), 96);
    assert_eq!(display_units_to_mm(396), 149);
    // 통특기 제출 변환(writer 문서 12장). 옛 계수 939/2500 은
    // 이 네 값을 +1 로 틀렸고(79/195/180/178), 3/8 은 481→181 을 틀린다.
    assert_eq!(display_units_to_mm(209), 78);
    assert_eq!(display_units_to_mm(518), 194);
    assert_eq!(display_units_to_mm(478), 179);
    assert_eq!(display_units_to_mm(473), 177);
    assert_eq!(display_units_to_mm(481), 181);
    assert_eq!(display_units_to_mm(340), 128);
    // import 규약(pct_b.fin 대 pct_b.HLT, 2026-09-06): 179/477 이 −1 로 틀리던 다섯 값.
    assert_eq!(display_units_to_mm_import(401), 151);
    assert_eq!(display_units_to_mm_import(449), 169);
    assert_eq!(display_units_to_mm_import(473), 178);
    assert_eq!(display_units_to_mm_import(518), 195);
    assert_eq!(display_units_to_mm_import(590), 222);
    assert_eq!(display_units_to_mm(401), 150);
}

/// 통특기 제출 XML 은 본문에 서식 태그를
/// 밑줄 8, 위첨자 18, 기울임 43, 굵게 1 로 쓴다(굵게 하나 더는 표 셀 안이라 `<entry>` 몫이다).
/// 우리는 표 뒤 꼬리 문단을 escape 만 하고, 끝 공백까지 걸친 스팬을 통째로 버려서
/// 밑줄 7, 위첨자 17, 기울임 33 만 썼다.
#[test]
#[ignore = "실물 work/pct_a 필요(공개 저장소에 없음 · 있으면 --ignored 로)"]
fn carries_body_character_formats_at_the_authoritative_count() {
    let options = KipoExportOptions {
        document_id: "1700000001".into(),
        ..KipoExportOptions::default()
    };
    let export =
        export_kipo_xml_path(&repo("work/pct_a/diagnostics/pct_a_source.HLT"), &options).unwrap();

    // 표 셀 안 서식은 `<entry>` 가 따로 세므로 본문 집계에서 뺀다.
    let mut body = export.xml.clone();
    while let Some(start) = body.find("<entry") {
        let Some(end) = body[start..].find("</entry>") else {
            break;
        };
        body.replace_range(start..start + end + "</entry>".len(), "");
    }
    let count = |tag: &str| body.matches(&format!("<{tag}>")).count();
    assert_eq!(
        (count("u"), count("sup"), count("i"), count("b")),
        (8, 18, 43, 1)
    );

    // 표 뒤 꼬리 문단. 정본은 이 자리에 <i>p </i> 와 <sup>-16</sup> 을 쓴다.
    assert!(export.xml.contains("<i>p </i>= 0<i>:</i>0268"));
    assert!(export.xml.contains("2.2 x 10<sup>-16</sup>"));
    // 원문은 밑줄이 끝 공백까지 걸쳐 있다. 판독기가 문단 글자의 꼬리 공백을 잘라내므로
    // 스팬 끝을 글자 길이로 잘라 써야 한다. 정본은 공백을 태그 안에 넣는다.
    assert!(export.xml.split("<u>").skip(1).any(|part| {
        part.split("</u>")
            .next()
            .is_some_and(|inner| digest(inner) == "23e121803b8729dd")
    }));
}

mod support;

/// 국내 명세서 절 매핑. 통특기 제출 XML 기준:
/// `technical-field` 문단 1, `background-art` 문단 4, `tech-problem` 2, `tech-solution` 10,
/// `advantageous-effects` 3, `reference-signs-list` 1 이고
/// 셋은 `summary-of-invention` 안에 있다.
/// 우리는 【발명의 배경이 되는 기술】 표제를 몰라 그 문단들을 `technical-field` 에 흘려 넣었고,
/// 셋을 `description` 직계 자식으로 써서 스키마 게이트가 떨어졌고,
/// 부호의 설명을 줄마다 쪼개 여러 문단으로 썼다.
#[test]
fn maps_the_domestic_specification_sections_like_the_authoritative_fin() {
    if !support::has_local_files(&["fixtures/domestic/domestic_b_spec.HLT.hex"]) {
        return;
    }
    let fixture = support::domestic_specification_fixture();
    let export = export_kipo_xml_path(fixture.path(), &KipoExportOptions::default()).unwrap();

    let section = |name: &str| -> String {
        let open = format!("<{name}>");
        let close = format!("</{name}>");
        let start = export
            .xml
            .find(&open)
            .unwrap_or_else(|| panic!("{name} 없음"));
        let end = export.xml[start..].find(&close).expect("닫는 태그");
        export.xml[start + open.len()..start + end].to_string()
    };
    let paragraphs = |body: &str| body.matches("<p num=").count();

    assert_eq!(paragraphs(&section("technical-field")), 1);
    assert_eq!(paragraphs(&section("background-art")), 4);
    assert_eq!(paragraphs(&section("tech-problem")), 2);
    assert_eq!(paragraphs(&section("tech-solution")), 10);
    assert_eq!(paragraphs(&section("advantageous-effects")), 3);
    assert_eq!(paragraphs(&section("reference-signs-list")), 1);

    let summary = section("summary-of-invention");
    for child in ["tech-problem", "tech-solution", "advantageous-effects"] {
        assert!(
            summary.contains(&format!("<{child}>")),
            "{child} 가 summary-of-invention 밖에 있다"
        );
    }
}

/// 실물 문서의 글은 저장소에 싣지 않는다 — SHA-256 앞 16자로 대조한다.
#[allow(dead_code)]
fn digest(text: &str) -> String {
    use sha2::Digest;
    format!("{:x}", sha2::Sha256::digest(text.as_bytes()))[..16].to_string()
}

/// 글 앞 `chars` 글자가 그 SHA-256(앞 16자)인가.
#[allow(dead_code)]
fn opens_with(text: &str, chars: usize, expected: &str) -> bool {
    digest(&text.chars().take(chars).collect::<String>()) == expected
}

/// 실물 본문 첫 문단(기술분야)과 둘째 문단(배경)의 첫머리 — 글 대신 지문.
#[allow(dead_code)]
const TECH_FIELD: &str = "4230137345539271";
#[allow(dead_code)]
const BACKGROUND: &str = "1a352eee416dc74b";

/// 새 명세서(도면 하나)를 채운 편집 세션 — 표 · 그림은 시험마다 넣는다.
fn filled_spec(dir: &Path) -> EditorSession {
    let path = dir.join("명세서.HLT");
    let _ = std::fs::remove_file(&path);
    save_new_specification(
        &path,
        SpecKind::Patent,
        SpecOptions {
            drawings: true,
            ..Default::default()
        },
    )
    .unwrap();
    let mut session = EditorSession::open(&path).unwrap();
    for (heading, text) in [
        ("【발명의 명칭】", "시험 장치{TEST APPARATUS}"),
        ("【기술분야】", "본 발명은 시험 장치에 관한 것이다."),
        ("【발명의 배경이 되는 기술】", "종래 기술이다."),
        ("【해결하려는 과제】", "과제이다."),
        ("【과제의 해결 수단】", "수단이다."),
        ("【발명의 효과】", "효과이다."),
        ("【도면의 간단한 설명】", "도 1은 장치이다."),
        (
            "【발명을 실시하기 위한 구체적인 내용】",
            "도 1의 몸체(10)이다.",
        ),
        ("【부호의 설명】", "10: 몸체"),
        ("【청구항 1】", "몸체를 포함하는 장치."),
        ("【요약】", "시험 장치."),
        ("【대표도】", "도 1"),
    ] {
        let id = below(&session, heading);
        session.replace_text(&id, text).unwrap();
    }
    session
}

/// 표제 바로 아래 문단.
fn below(session: &EditorSession, heading: &str) -> String {
    let paragraphs = session.paragraphs();
    let at = paragraphs
        .iter()
        .position(|p| p.text.trim() == heading)
        .unwrap_or_else(|| panic!("{heading} 없음"));
    paragraphs[at + 1].id.clone()
}

fn png() -> Vec<u8> {
    let mut bytes = Vec::new();
    image::RgbImage::from_pixel(80, 40, image::Rgb([0, 0, 0]))
        .write_to(
            &mut std::io::Cursor::new(&mut bytes),
            image::ImageFormat::Png,
        )
        .unwrap();
    bytes
}

/// (거절 까닭, 자리) 또는 XML.
fn export(session: &mut EditorSession) -> Result<String, (String, String)> {
    let path = session.materialize().unwrap();
    export_kipo_xml_path(&path, &KipoExportOptions::default())
        .map(|export| export.xml)
        .map_err(|error| {
            (
                error.details["reason"].clone(),
                error.details.get("where").cloned().unwrap_or_default(),
            )
        })
}

fn errors_of(session: &EditorSession, kind: SubmitKind) -> usize {
    session
        .submission_checks()
        .iter()
        .filter(|issue| issue.kind == kind && severity(issue) == Severity::Error)
        .count()
}

/// 【표 N】 바로 아래가 글 · 그림이면 그 첫 문단은 표의 `<title>` 자리로 갔다가 사라졌다(뒤에 표가 오면 그 표의 제목이 됐다).
#[test]
fn a_table_heading_without_a_table_is_refused() {
    const BODY: &str = "【발명을 실시하기 위한 구체적인 내용】";
    let missing = |number: u32| {
        Err((
            "table_without_table".to_string(),
            format!("【표 {number}】"),
        ))
    };
    let temp = tempfile::tempdir().unwrap();

    // 글로 적은 표.
    let mut session = filled_spec(temp.path());
    let body = below(&session, BODY);
    session
        .replace_text(
            &body,
            "본문이다.\n【표 1】\n시료 A: 10, 시료 B: 20\n뒤 문단.",
        )
        .unwrap();
    assert_eq!(export(&mut session), missing(1));
    assert_eq!(errors_of(&session, SubmitKind::TableWithoutTable), 1);

    // 그림으로 넣은 표 1 — 뒤에 진짜 표 2 가 있어도 그 제목이 되지 않는다.
    let mut session = filled_spec(temp.path());
    let body = below(&session, BODY);
    session
        .replace_text(&body, "본문이다.\n【표 1】\n【표 2】\n둘째 표 제목")
        .unwrap();
    let title = below(&session, "【표 2】");
    session.insert_table(&title, 2, 2).unwrap();
    let healthy = export(&mut session).expect("아래가 빈 【표 1】 은 잃을 것이 없다");
    assert!(healthy.contains("<title>둘째 표 제목</title>"), "{healthy}");
    assert_eq!(errors_of(&session, SubmitKind::TableWithoutTable), 0);
    let heading = session
        .paragraphs()
        .iter()
        .find(|p| p.text.trim() == "【표 1】")
        .unwrap()
        .id
        .clone();
    session.insert_picture(&heading, &png()).unwrap();
    assert_eq!(export(&mut session), missing(1));
    assert_eq!(errors_of(&session, SubmitKind::TableWithoutTable), 1);

    // 문서 끝의 【표 N】.
    let mut session = filled_spec(temp.path());
    let signs = below(&session, "【부호의 설명】");
    session
        .replace_text(&signs, "10: 몸체\n【표 1】\n끝 글")
        .unwrap();
    assert_eq!(export(&mut session), missing(1));
}

/// 명칭 아래 빈 줄이나 둘째 줄이 명칭을 덮어 `<invention-title>` 이 사라지거나 한쪽만 나갔다.
#[test]
fn the_title_is_not_replaced_by_the_lines_under_it() {
    let temp = tempfile::tempdir().unwrap();
    let mut session = filled_spec(temp.path());
    let title = below(&session, "【발명의 명칭】");
    session
        .replace_text(&title, "시험 장치{TEST APPARATUS}\n\n")
        .unwrap();
    let xml = export(&mut session).unwrap();
    assert!(
        xml.contains("<invention-title>시험 장치{TEST APPARATUS}</invention-title>"),
        "{xml}"
    );

    session
        .replace_text(&title, "시험 장치\n{TEST APPARATUS}")
        .unwrap();
    assert_eq!(
        export(&mut session),
        Err((
            "title_paragraphs".to_string(),
            "【발명의 명칭】".to_string()
        ))
    );
    assert_eq!(errors_of(&session, SubmitKind::TitleFormat), 1);
}

/// 글만 싣는 항목 안의 표는 줄 · 칸이 한 줄로 뭉개져 나갔다 → 어느 항목인지 대고 거절한다.
#[test]
fn a_table_in_a_text_only_section_is_refused() {
    for heading in [
        "【발명의 명칭】",
        "【도면의 간단한 설명】",
        "【부호의 설명】",
        "【청구항 1】",
        "【요약】",
    ] {
        let temp = tempfile::tempdir().unwrap();
        let mut session = filled_spec(temp.path());
        export(&mut session).expect("표를 넣기 전에는 나간다");
        assert_eq!(errors_of(&session, SubmitKind::TableInSection), 0);
        let text = below(&session, heading);
        session.insert_table(&text, 2, 2).unwrap();
        assert_eq!(
            export(&mut session),
            Err(("table_in_section".to_string(), heading.to_string()))
        );
        assert_eq!(
            errors_of(&session, SubmitKind::TableInSection),
            1,
            "{heading}"
        );
    }
}

/// 【도 N】 에 그림만 늘어놓은 표는 그림이 모두 도면으로 실린다 — 빠지는 글이 없으니 막지 않는다. 칸에 글이 있으면 거절.
#[test]
fn a_picture_only_table_under_a_figure_heading_is_exported() {
    let temp = tempfile::tempdir().unwrap();
    let mut session = filled_spec(temp.path());
    let figure = below(&session, "【도 1】");
    session.insert_table(&figure, 1, 2).unwrap();
    let cells: Vec<String> = session
        .document
        .cells
        .iter()
        .map(|cell| cell.id.clone())
        .collect();
    assert_eq!(cells.len(), 2);
    for cell in &cells {
        session.insert_picture_in_cell(cell, 0, &png()).unwrap();
    }
    let xml = export(&mut session).unwrap();
    assert_eq!(xml.matches("<figure num=\"1\"><img ").count(), 2, "{xml}");
    assert_eq!(errors_of(&session, SubmitKind::TableInSection), 0);

    session.replace_cell_text(&cells[1], "(b)").unwrap();
    assert_eq!(
        export(&mut session),
        Err(("table_in_section".to_string(), "【도 1】".to_string()))
    );
    assert_eq!(errors_of(&session, SubmitKind::TableInSection), 1);
}

/// 【표 N】 다음이 빈 줄이고 표가 없으면 글은 남고 표제만 빠진다 — 거절하지 않고, 점검도 「만들 수 없다」고 하지 않는다.
#[test]
fn a_table_heading_over_a_blank_line_loses_only_its_label() {
    let temp = tempfile::tempdir().unwrap();
    let mut session = filled_spec(temp.path());
    let body = below(&session, "【발명을 실시하기 위한 구체적인 내용】");
    session
        .replace_text(&body, "본문이다.\n【표 1】\n\n시료 A: 10")
        .unwrap();
    let xml = export(&mut session).unwrap();
    assert!(xml.contains(">시료 A: 10</p>"), "{xml}");
    assert_eq!(errors_of(&session, SubmitKind::TableWithoutTable), 1);
    let checks = session.submission_checks();
    let issue = checks
        .iter()
        .find(|issue| issue.kind == SubmitKind::TableWithoutTable)
        .unwrap();
    assert!(
        issue.detail.contains("표제가 빠지고 내용만 실립니다"),
        "{}",
        issue.detail
    );
}

/// 청구항 · 요약 안의 【화학식 N】 · 【표 N】: 그 표제부터의 내용이 청구항 · 요약에서 빠져 발명의 설명 끝에 붙는다 —
/// 글은 남으니 거절하지 않고 오류로 알린다. 본문의 같은 표제는 알리지 않는다.
#[test]
fn a_formula_heading_inside_a_claim_or_the_abstract_is_reported() {
    let formula = "하기 화학식 1의 화합물:\n【화학식 1】\nR은 수소이다.";
    for (heading, item, count) in [
        ("【청구항 1】", "【청구항 1】", 1),
        ("【요약】", "【요약】", 1),
        ("【발명을 실시하기 위한 구체적인 내용】", "", 0),
    ] {
        let temp = tempfile::tempdir().unwrap();
        let mut session = filled_spec(temp.path());
        let text = below(&session, heading);
        session.replace_text(&text, formula).unwrap();
        let xml = export(&mut session).unwrap();
        let description = xml.split("</description>").next().unwrap();
        assert!(description.contains("R은 수소이다."), "{xml}");
        let found: Vec<_> = session
            .submission_checks()
            .into_iter()
            .filter(|issue| issue.kind == SubmitKind::HeadingFolded)
            .collect();
        assert_eq!(found.len(), count, "{heading} {found:?}");
        assert_eq!(errors_of(&session, SubmitKind::HeadingFolded), count);
        for issue in found {
            assert!(
                issue.detail.starts_with("【화학식 1】") && issue.detail.contains(item),
                "{}",
                issue.detail
            );
        }
    }
}
