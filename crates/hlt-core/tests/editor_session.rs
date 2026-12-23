//! 편집기 세션(P5) — 합성 문서로 도는 것. 실물 문서로 재는 세션 테스트는 저장소 밖에 둔다.

use hlt_core::EditorSession;

/// 명세서의 내장 모양 표에는 오른쪽 정렬 모양이 없다 → 저장 때 양쪽 정렬로 떨어지면 안 된다.
#[test]
fn right_alignment_survives_save_without_a_right_shape() {
    let temp = tempfile::tempdir().unwrap();
    let source = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/generate_counterpart.hml");
    let document = hlt_core::inspect_hml_path(&source).unwrap();
    let path = temp.path().join("명세서.HLT");
    hlt_core::save_generated_hlt_as_new(
        &source,
        &document,
        hlt_core::GenerationDialect::PatentSpecificationKo,
        &[],
        &path,
        hlt_core::WriteOptions::default(),
    )
    .unwrap();
    let mut session = EditorSession::open(&path).unwrap();
    let target = session
        .document
        .paragraphs
        .iter()
        .find(|p| p.align == "justified" && p.indent_raw > 0 && !p.text.is_empty())
        .unwrap()
        .clone();
    // 화면(쪽 배치): 문단 마지막 줄의 첫 글자가 오른쪽으로 밀린다.
    let last_line_x = |session: &EditorSession| {
        session
            .plan
            .pages
            .iter()
            .flat_map(|page| &page.lines)
            .filter(|line| line.paragraph.as_deref() == Some(target.id.as_str()))
            .filter_map(|line| line.glyphs.first().map(|glyph| glyph.x))
            .last()
            .unwrap()
    };
    let before = last_line_x(&session);
    session.set_alignment(&[&target.id], "right").unwrap();
    assert!(
        last_line_x(&session) > before + 1.0,
        "{before} → {}",
        last_line_x(&session)
    );
    let out = temp.path().join("오른쪽.HLT");
    session.save_as(&out).unwrap();
    let reopened = EditorSession::open(&out).unwrap();
    let after = reopened
        .document
        .paragraphs
        .iter()
        .find(|p| p.id == target.id)
        .unwrap();
    assert_eq!(
        (after.align.as_str(), after.indent_raw),
        ("right", target.indent_raw)
    );
}

/// 새 의견서 정렬 단추: 의견서 틀은 양쪽 정렬 모양뿐이라 가운데 · 왼쪽이 양쪽으로 떨어졌다 → 정렬만 바꾼 모양을 덧붙인다.
#[test]
fn aligns_new_opinion_paragraphs_center_left_and_right() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("의견서.HLT");
    hlt_core::save_new_opinion_as_new(&path, hlt_core::WriteOptions::default()).unwrap();
    let mut session = EditorSession::open(&path).unwrap();
    let body = session.paragraphs()[1].id.clone();
    session
        .replace_text(&body, "가운데 문단\n왼쪽 문단\n오른쪽 문단")
        .unwrap();
    let paragraphs = session.paragraphs();
    session
        .set_alignment(&[&paragraphs[1].id], "center")
        .unwrap();
    session.set_alignment(&[&paragraphs[2].id], "left").unwrap();
    session
        .set_alignment(&[&paragraphs[3].id], "right")
        .unwrap();
    let out = temp.path().join("정렬.HLT");
    session.save_as(&out).unwrap();
    let reopened = EditorSession::open(&out).unwrap();
    let aligns: Vec<&str> = reopened.document.paragraphs[1..4]
        .iter()
        .map(|p| p.align.as_str())
        .collect();
    assert_eq!(aligns, ["center", "left", "right"]);
    let xml = hlt_core::export_kipo_xml_path(&out, &Default::default())
        .unwrap()
        .xml;
    assert!(xml.contains("align=\"CENTER\""), "{xml}");
    assert!(xml.contains("align=\"LEFT\""), "{xml}");
    assert!(xml.contains("align=\"RIGHT\""), "{xml}");
}

/// 의견서 .hlz 열기.
/// 새 의견서 → 글 · 서식 · 정렬 → hlz → 다시 열기 → 다시 hlz: 의견서 XML 이 같다(쪽 표시 · 쪽 수 포함).
#[test]
fn reopens_an_opinion_hlz_it_wrote() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("의견서.HLT");
    hlt_core::save_new_opinion_as_new(&path, hlt_core::WriteOptions::default()).unwrap();
    let mut session = EditorSession::open(&path).unwrap();
    let body = session.paragraphs()[1].id.clone();
    session
        .replace_text(
            &body,
            "Ⅰ. 통지내용\n본 출원인은 A & B 를 <받았>습니다.\n\n가운데 줄",
        )
        .unwrap();
    let ids: Vec<String> = session.paragraphs().iter().map(|p| p.id.clone()).collect();
    session
        .toggle_format(&ids[1], 0, 7, hlt_core::CharacterFormat::Bold)
        .unwrap();
    // 한 문단에 구간 둘 — 구간마다 따로 쓰면 마지막 것만 남았다.
    session
        .toggle_format_spans(
            &[(ids[2].clone(), 0, 2), (ids[2].clone(), 7, 12)],
            hlt_core::CharacterFormat::Underline,
        )
        .unwrap();
    session
        .set_paragraph_shapes(&[(ids[4].clone(), "center".into(), 0)])
        .unwrap();
    let written = temp.path().join("작성.HLT");
    session.save_as(&written).unwrap();
    let hlz_of = |path: &std::path::Path| {
        let export = hlt_core::export_fin_path(
            path,
            &Default::default(),
            &hlt_core::FinExportOptions {
                hlz_name: "의견서.hlz".into(),
                app_date: "2026-10-16".into(),
                app_time: "1".into(),
                image_time: String::new(),
                amendments: Vec::new(),
            },
        )
        .unwrap();
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(export.hlz.clone())).unwrap();
        let mut xml = String::new();
        std::io::Read::read_to_string(&mut archive.by_index(0).unwrap(), &mut xml).unwrap();
        (export.hlz, xml)
    };
    let (hlz, xml) = hlz_of(&written);
    assert!(xml.contains("<B>Ⅰ. 통지내용</B>"), "{xml}");
    assert_eq!(
        xml.matches("<U>").count(),
        2,
        "한 문단의 밑줄 구간 둘: {xml}"
    );
    let hlz_path = temp.path().join("의견서.hlz");
    std::fs::write(&hlz_path, hlz).unwrap();
    let reopened = EditorSession::open(&hlz_path).expect("의견서 hlz 를 연다");
    assert!(reopened.editable(), "의견서로 고칠 수 있다");
    let again = temp.path().join("다시.HLT");
    let mut reopened = reopened;
    reopened.save_as(&again).unwrap();
    let (_, xml_again) = hlz_of(&again);
    assert_eq!(xml_again, xml, "hlz → 열기 → hlz 왕복");
}

/// 새 의견서와 그 본문 첫 문단.
fn new_opinion(dir: &std::path::Path) -> (EditorSession, String) {
    let path = dir.join("의견서.HLT");
    let _ = std::fs::remove_file(&path);
    hlt_core::save_new_opinion_as_new(&path, hlt_core::WriteOptions::default()).unwrap();
    let session = EditorSession::open(&path).unwrap();
    let body = session.paragraphs()[1].id.clone();
    (session, body)
}

/// 의견서에 인용한 【청구항 1】 같은 줄은 제출파일에 그대로 실린다(첫 【의견내용】 만 틀의 표제다 — 전에는 【 】 줄이 모두 빠졌다).
#[test]
fn an_opinion_keeps_quoted_headings() {
    let temp = tempfile::tempdir().unwrap();
    let (mut session, body) = new_opinion(temp.path());
    session
        .replace_text(
            &body,
            "아래와 같이 보정하였습니다.\n【청구항 1】\n몸체를 포함하는 장치.\n【의견내용】",
        )
        .unwrap();
    let xml_of = |path: &std::path::Path| {
        hlt_core::export_kipo_xml_path(path, &Default::default())
            .unwrap()
            .xml
    };
    let written = session.materialize().unwrap();
    let xml = xml_of(&written);
    for line in ["【청구항 1】", "몸체를 포함하는 장치.", "【의견내용】"] {
        assert_eq!(xml.matches(line).count(), 1, "{line}: {xml}");
    }
    let export = hlt_core::export_fin_path(
        &written,
        &Default::default(),
        &hlt_core::FinExportOptions {
            hlz_name: "의견서.hlz".into(),
            app_date: "2026-10-16".into(),
            app_time: "1".into(),
            image_time: String::new(),
            amendments: Vec::new(),
        },
    )
    .unwrap();
    let hlz = temp.path().join("의견서.hlz");
    std::fs::write(&hlz, export.hlz).unwrap();
    let mut reopened = EditorSession::open(&hlz).unwrap();
    assert_eq!(
        xml_of(&reopened.materialize().unwrap()),
        xml,
        "열기 → 다시 내기 왕복"
    );
}

/// 의견서의 그림 · 표는 제출 XML 로 옮길 수 없다: 말없이 빠뜨리지 않고 거절하고, 제출 전 점검이 먼저 알린다.
/// 본문에 쓴 `_` 는 그림이 아니다.
#[test]
fn an_opinion_with_a_picture_or_a_table_is_refused() {
    let temp = tempfile::tempdir().unwrap();
    let mut png = Vec::new();
    image::RgbImage::from_pixel(8, 4, image::Rgb([255, 255, 255]))
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    for (reason, count) in [("", 0), ("opinion_image", 1), ("opinion_table", 1)] {
        let (mut session, body) = new_opinion(temp.path());
        session
            .replace_text(&body, "변수 a_b 는 다음과 같습니다.\n_")
            .unwrap();
        match reason {
            "opinion_image" => session.insert_picture(&body, &png).unwrap(),
            "opinion_table" => {
                session.insert_table(&body, 2, 2).unwrap();
            }
            _ => {}
        }
        let issues = session.submission_checks();
        let found: Vec<_> = issues
            .iter()
            .filter(|issue| issue.kind == hlt_core::SubmitKind::OpinionObject)
            .collect();
        assert_eq!(found.len(), count, "{reason}: {issues:?}");
        assert!(
            found
                .iter()
                .all(|issue| hlt_core::severity(issue) == hlt_core::Severity::Error)
        );
        let path = session.materialize().unwrap();
        match hlt_core::export_kipo_xml_path(&path, &Default::default()) {
            Ok(export) => {
                assert_eq!(reason, "");
                assert!(export.xml.contains("a_b"), "{}", export.xml);
            }
            Err(error) => {
                assert_eq!(error.details["reason"], reason);
                assert_eq!(
                    error.details["where"],
                    "「변수 a_b 는 다음과 같습니다.」 다음"
                );
            }
        }
    }
}

/// 수식·화학식 넣기: 【수학식 N】 표제와 그림 문단은 앞 본문 문단의 첫 줄 들여쓰기를 물려받지 않는다
/// (식별항목 넣기와 같이 표제 = 들여쓰기 0 · 왼쪽 정렬 · 그림 문단 = 들여쓰기 0).
#[test]
fn inserted_figure_heading_and_image_are_not_indented() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("의견서.HLT");
    hlt_core::save_new_opinion_as_new(&path, hlt_core::WriteOptions::default()).unwrap();
    let mut session = EditorSession::open(&path).unwrap();
    let body = session.paragraphs()[1].id.clone();
    let mut png = Vec::new();
    image::RgbImage::from_pixel(8, 4, image::Rgb([255, 255, 255]))
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    for kind in [hlt_core::FigureKind::Math, hlt_core::FigureKind::Chemistry] {
        session
            .insert_figure(&body, kind, png.clone(), 40.0, 20.0)
            .unwrap();
    }
    let out = temp.path().join("수식.HLT");
    session.save_as(&out).unwrap();
    let saved = EditorSession::open(&out).unwrap();
    let paragraphs = &saved.document.paragraphs;
    for label in ["【수학식 1】", "【화학식 1】"] {
        let at = paragraphs
            .iter()
            .position(|p| p.text.trim() == label)
            .expect(label);
        let (heading, image) = (&paragraphs[at], &paragraphs[at + 1]);
        assert_eq!(heading.indent_raw, 0, "{label} 표제 들여쓰기");
        assert_eq!(heading.align, "left", "{label} 표제 정렬");
        assert_eq!(image.indent_raw, 0, "{label} 그림 문단 들여쓰기");
    }
}

/// 그림 파일 넣기(JPG · TIFF): 표제 없이 그림 문단 하나 · 쪽보다 큰 그림은 비율대로 줄인다 · 그림이 아니면 거부.
#[test]
fn inserts_jpeg_and_tiff_pictures_without_heading() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("의견서.HLT");
    hlt_core::save_new_opinion_as_new(&path, hlt_core::WriteOptions::default()).unwrap();
    let mut session = EditorSession::open(&path).unwrap();
    let body = session.paragraphs()[1].id.clone();
    let before = session.paragraphs().len();
    let encode = |width, format| {
        let mut bytes = Vec::new();
        image::RgbImage::from_pixel(width, 300, image::Rgb([0, 0, 0]))
            .write_to(&mut std::io::Cursor::new(&mut bytes), format)
            .unwrap();
        bytes
    };
    // TIFF 가 먼저 들어가고 JPG 가 그 앞(같은 문단 뒤)으로 온다.
    session
        .insert_picture(&body, &encode(200, image::ImageFormat::Tiff))
        .unwrap();
    session
        .insert_picture(&body, &encode(1200, image::ImageFormat::Jpeg))
        .unwrap();
    assert!(session.insert_picture(&body, b"not a picture").is_err());
    let out = temp.path().join("그림.HLT");
    session.save_as(&out).unwrap();
    let saved = EditorSession::open(&out).unwrap().paragraphs();
    assert_eq!(saved.len(), before + 2, "표제 없이 그림 문단 둘");
    assert!(
        !saved
            .iter()
            .any(|p| p.text.contains('【') && p.text != "【의견내용】")
    );
    let (document, _) = hlt_core::hml_document_from_hlt(&out).unwrap();
    let sizes: Vec<_> = document
        .paragraphs
        .iter()
        .filter(|p| !p.image_ids.is_empty())
        .map(|p| {
            let id = p.image_ids.first().expect("그림 문단");
            let image = document.images.iter().find(|i| &i.id == id).unwrap();
            (image.secondary_width, image.secondary_height)
        })
        .collect();
    // 1200×300 화소 = 900×225pt → 가로 450pt 로 반. 200×300 = 150×225pt 그대로.
    assert_eq!(sizes, [(Some(450), Some(113)), (Some(150), Some(225))]);
}

/// 들여쓰기 · 들여쓰기 취소(통특기처럼 누를 때마다 더하지 않고 정해진 값으로 켜고 0 으로 끈다).
#[test]
fn sets_and_clears_first_line_indent() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("의견서.HLT");
    hlt_core::save_new_opinion_as_new(&path, hlt_core::WriteOptions::default()).unwrap();
    let mut session = EditorSession::open(&path).unwrap();
    let body = session.paragraphs()[1].id.clone();
    let indent_of = |session: &mut EditorSession, name: &str| {
        let out = temp.path().join(name);
        session.save_as(&out).unwrap();
        let saved = EditorSession::open(&out).unwrap();
        saved.document.paragraphs[1].indent_raw
    };
    session.set_indent(&body, 800).unwrap();
    assert_eq!(indent_of(&mut session, "켬.HLT"), 800);
    session.set_indent(&body, 800).unwrap();
    assert_eq!(
        indent_of(&mut session, "또켬.HLT"),
        800,
        "두 번 눌러도 더하지 않는다"
    );
    session.set_indent(&body, 0).unwrap();
    assert_eq!(indent_of(&mut session, "끔.HLT"), 0);
    let error = session.set_indent(&body, -1).unwrap_err();
    assert_eq!(
        error.details.get("reason").map(String::as_str),
        Some("indent")
    );
}

/// 여러 문단을 고르고 누른 정렬 · 들여쓰기는 되돌리기 한 번 · 걸 수 없는 문단(표제 들여쓰기)은 건너뛴다.
#[test]
fn aligns_and_indents_every_chosen_paragraph_in_one_step() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("의견서.HLT");
    hlt_core::save_new_opinion_as_new(&path, hlt_core::WriteOptions::default()).unwrap();
    let mut session = EditorSession::open(&path).unwrap();
    let body = session.paragraphs()[1].id.clone();
    session.replace_text(&body, "첫 줄\n둘째 줄").unwrap();
    let ids: Vec<String> = session.paragraphs()[..3]
        .iter()
        .map(|paragraph| paragraph.id.clone())
        .collect();
    let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
    let margins = |session: &EditorSession| -> Vec<u32> {
        session.document.paragraphs[..3]
            .iter()
            .map(|paragraph| {
                let shapes = &session.document.shapes;
                let shape = shapes
                    .iter()
                    .find(|shape| Some(&shape.id) == paragraph.shape_id.as_ref());
                shape.unwrap().lmargin_raw
            })
            .collect()
    };
    let before = margins(&session);
    session.shift_indent(&ids, 800).unwrap();
    assert_eq!(margins(&session), [before[0], 800, 800], "표제는 건너뛴다");
    session.undo().unwrap();
    assert_eq!(margins(&session), before);

    session.set_alignment(&ids, "right").unwrap();
    let aligns: Vec<&str> = session.document.paragraphs[..3]
        .iter()
        .map(|paragraph| paragraph.align.as_str())
        .collect();
    assert_eq!(aligns, ["right"; 3]);
    session.undo().unwrap();

    // 걸 수 있는 문단이 하나도 없으면 까닭을 알린다 · 없는 문단은 거절한다.
    let error = session.shift_indent(&ids[..1], 800).unwrap_err();
    assert_eq!(error.details["reason"], "heading_indent");
    let error = session
        .set_alignment(&["paragraph:999"], "left")
        .unwrap_err();
    assert_eq!(error.details["reason"], "paragraph");
}

/// 식별항목 표제(절 닻)는 생성기가 들여쓰기 0 으로 굽는다 — 켜도 저장 때 조용히 사라지므로 켜기를 거절한다(끄기는 된다).
#[test]
fn refuses_to_indent_an_item_heading() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("의견서.HLT");
    hlt_core::save_new_opinion_as_new(&path, hlt_core::WriteOptions::default()).unwrap();
    let mut session = EditorSession::open(&path).unwrap();
    let heading = session
        .document
        .sections
        .iter()
        .find_map(|section| section.anchor_paragraph_id.clone())
        .expect("표제");
    let error = session.set_indent(&heading, 800).unwrap_err();
    assert_eq!(
        error.details.get("reason").map(String::as_str),
        Some("heading_indent")
    );
    session.set_indent(&heading, 0).unwrap();
}

/// 편집기에 붙여넣은 CP949 밖 글자: 고침 관문에서 바뀌어 저장되고 바꾼 목록이 세션에 남는다 · 대응 없는 글자는 고침 거부.
#[test]
fn pasted_characters_outside_cp949_are_substituted_before_saving() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("의견서.HLT");
    hlt_core::save_new_opinion_as_new(&path, hlt_core::WriteOptions::default()).unwrap();
    let mut session = EditorSession::open(&path).unwrap();
    let body = session.paragraphs()[1].id.clone();
    session
        .replace_text(&body, "a\u{2212}b\u{200B}c \u{2013} d")
        .unwrap();
    let replaced: Vec<(char, String, usize)> = session
        .cp949_substitutions
        .iter()
        .map(|item| (item.from, item.to.clone(), item.count))
        .collect();
    assert_eq!(
        replaced,
        [
            ('\u{200B}', String::new(), 1),
            ('\u{2013}', "-".to_string(), 1),
            ('\u{2212}', "-".to_string(), 1)
        ]
    );
    let out = temp.path().join("붙여넣기.HLT");
    session.save_as(&out).unwrap();
    let saved = EditorSession::open(&out).unwrap().paragraphs();
    assert!(saved.iter().any(|p| p.text == "a-bc - d"), "{saved:?}");

    let error = session.replace_text(&body, "\u{1F600}").unwrap_err();
    assert_eq!(error.code, hlt_core::ErrorCode::Cp949Invalid);
}

/// 그림 크기 바꾸기(비율 잠금): 고른 그림만 배율대로 · 비율 그대로 · 쪽보다 크게는 쪽에서 멈춘다 · 없는 그림은 오류.
#[test]
fn resizing_an_image_scales_only_that_image_keeping_its_ratio() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("의견서.HLT");
    hlt_core::save_new_opinion_as_new(&path, hlt_core::WriteOptions::default()).unwrap();
    let mut session = EditorSession::open(&path).unwrap();
    let body = session.paragraphs()[1].id.clone();
    let encode = |width: u32, height: u32| {
        let mut bytes = Vec::new();
        image::RgbImage::from_pixel(width, height, image::Rgb([0, 0, 0]))
            .write_to(
                &mut std::io::Cursor::new(&mut bytes),
                image::ImageFormat::Png,
            )
            .unwrap();
        bytes
    };
    session.insert_picture(&body, &encode(200, 100)).unwrap();
    session.insert_picture(&body, &encode(120, 160)).unwrap();
    let sizes = |session: &EditorSession| -> Vec<(String, u32, u32)> {
        session
            .document
            .images
            .iter()
            .map(|image| (image.id.clone(), image.display_width, image.display_height))
            .collect()
    };
    let before = sizes(&session);
    assert_eq!(before.len(), 2);
    session.resize_image(&before[1].0, 0.5).unwrap();
    let out = temp.path().join("줄임.HLT");
    session.save_as(&out).unwrap();
    let after = sizes(&EditorSession::open(&out).unwrap());
    assert_eq!(
        (after[0].1, after[0].2),
        (before[0].1, before[0].2),
        "다른 그림은 그대로"
    );
    let (w, h) = (f64::from(after[1].1), f64::from(after[1].2));
    assert!(
        (w - f64::from(before[1].1) / 2.0).abs() <= 1.0,
        "{before:?} → {after:?}"
    );
    let ratio = f64::from(before[1].1) / f64::from(before[1].2);
    assert!(
        (w / h - ratio).abs() < 0.05,
        "비율 그대로 {before:?} → {after:?}"
    );

    // 아주 크게 → 쪽 본문에서 멈춘다(표시 단위 ≈ 1pt 대 · 쪽 가로 174mm ≈ 493pt 를 넘지 않는다).
    let mut session = EditorSession::open(&out).unwrap();
    let id = sizes(&session)[0].0.clone();
    session.resize_image(&id, 100.0).unwrap();
    let grown = sizes(&session)[0].clone();
    assert!(
        grown.1 > before[0].1 && f64::from(grown.1) < 520.0,
        "{grown:?}"
    );
    assert!(session.resize_image("image:없음", 2.0).is_err());
}

/// 표 칸 안 그림 넣기: 커서 자리(칸 글의 그림 = `_`)에 들어가고, 칸 폭보다 크면 줄이며, 쪽 차례(앞 칸 그림이 앞)를 지킨다.
/// 저장 · 다시 열어도 그림 수가 같고(겹쳐 읽히지 않는다), 넣은 그림 크기를 바꾸면 그 그림만 바뀐다.
#[test]
fn a_picture_goes_into_a_table_cell_at_the_caret() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("의견서.HLT");
    hlt_core::save_new_opinion_as_new(&path, hlt_core::WriteOptions::default()).unwrap();
    let mut session = EditorSession::open(&path).unwrap();
    let body = session.paragraphs()[1].id.clone();
    let encode = |width: u32, height: u32| {
        let mut bytes = Vec::new();
        image::RgbImage::from_pixel(width, height, image::Rgb([0, 0, 0]))
            .write_to(
                &mut std::io::Cursor::new(&mut bytes),
                image::ImageFormat::Png,
            )
            .unwrap();
        bytes
    };
    session.insert_table(&body, 1, 3).unwrap();
    let table_cells = |session: &EditorSession| -> Vec<(String, f64)> {
        let table = session.document.tables[0].id.clone();
        session
            .document
            .cells
            .iter()
            .filter(|cell| cell.table_id == table)
            .map(|cell| (cell.id.clone(), f64::from(cell.width) / 20.0))
            .collect()
    };
    let cells = table_cells(&session);
    session.replace_cell_text(&cells[0].0, "가나").unwrap();
    // 둘째 칸에 작은 그림을 먼저, 그 뒤 첫째 칸 글 끝에 칸보다 넓은 그림.
    session
        .insert_picture_in_cell(&cells[1].0, 0, &encode(40, 20))
        .unwrap();
    let cells = table_cells(&session);
    session
        .insert_picture_in_cell(&cells[0].0, 2, &encode(2000, 500))
        .unwrap();
    let cells = table_cells(&session);
    assert_eq!(session.cell_text(&cells[0].0).as_deref(), Some("가나_"));
    assert_eq!(session.cell_text(&cells[1].0).as_deref(), Some("_"));
    let images = session.document.images.clone();
    assert_eq!(
        images
            .iter()
            .map(|image| image.cell_id.clone())
            .collect::<Vec<_>>(),
        [Some(cells[0].0.clone()), Some(cells[1].0.clone())],
        "쪽 차례 = 첫째 칸 그림이 앞"
    );
    assert!(
        f64::from(images[0].display_width) <= cells[0].1,
        "{:?} · 칸 {}pt",
        images[0],
        cells[0].1
    );
    assert_eq!(
        (images[1].display_width, images[1].display_height),
        (30, 15)
    );

    // 다시 열기 전(모델 차례 = 넣은 차례)에도 크기 바꾸기가 고른 그림을 맞힌다.
    session.resize_image(&images[0].id, 0.5).unwrap();
    let live = session.document.images.clone();
    assert!(
        live[0].display_width < images[0].display_width
            && live[1].display_width == images[1].display_width,
        "{images:?} → {live:?}"
    );

    let out = temp.path().join("칸 그림.HLT");
    session.save_as(&out).unwrap();
    let mut session = EditorSession::open(&out).unwrap();
    assert_eq!(
        session.document.images.len(),
        2,
        "다시 열어도 겹치지 않는다"
    );
    let small = session.document.images[1].clone();
    let big = session.document.images[0].clone();
    session.resize_image(&big.id, 0.5).unwrap();
    let after = session.document.images.clone();
    assert_eq!(after.len(), 2);
    assert_eq!(
        (after[1].display_width, after[1].display_height),
        (small.display_width, small.display_height),
        "다른 그림은 그대로"
    );
    assert!(
        (f64::from(after[0].display_width) - f64::from(big.display_width) / 2.0).abs() <= 1.0,
        "{big:?} → {:?}",
        after[0]
    );
}

/// 도면 보정: 최종본(.fin)을 열어 도 2 그림을 바꾸고 청구항 2 를 두 줄로 나누면 보정서에 실물(통특기 도면 보정)과 같은 꼴로 실린다 —
/// 청구항 뒤 `<AmendBody elementName="figure" … attributeValue="2">\n<figure num="2"><img … file="pat00003.jpg" …/></figure>\n</AmendBody>`
/// (그림 이름 = 최종본 그림 다음 번호 · 그림은 dta 안). 크기만 바꾼 도면도 `figure A`(이름 그대로) · 손대지 않으면 「변경 없음」.
#[test]
fn a_replaced_or_resized_drawing_rides_in_the_amendment() {
    use std::io::Read;
    let temp = tempfile::tempdir().unwrap();
    let fin = synthetic_fin(temp.path());
    let amend = |session: &mut EditorSession| {
        let after = session.materialize().unwrap();
        hlt_core::export_amendment_from_fin(
            &fin,
            &after,
            "spec_1.dta",
            "2026-10-22",
            &Default::default(),
            &Default::default(),
        )
        .map_err(|error| error.details["reason"].clone())
    };

    // 그림 바꾸기 + 청구항 줄 나누기.
    let mut session = EditorSession::open(&fin).unwrap();
    let figure_two = session.document.images[1].id.clone();
    let mut ring = image::RgbImage::from_pixel(400, 200, image::Rgb([255, 255, 255]));
    for x in 100..300 {
        ring.put_pixel(x, 100, image::Rgb([0, 0, 0]));
    }
    let mut bytes = Vec::new();
    ring.write_to(
        &mut std::io::Cursor::new(&mut bytes),
        image::ImageFormat::Png,
    )
    .unwrap();
    let width = session.document.images[1].display_width;
    session.replace_picture(&figure_two, &bytes).unwrap();
    let shown = &session.document.images[1];
    assert_eq!(shown.display_width, width, "폭은 그대로");
    assert!(
        (shown.box_height * 2).abs_diff(shown.box_width) <= 2,
        "상자도 새 그림 비율: {} × {}",
        shown.box_width,
        shown.box_height
    );
    assert!(
        (shown.display_height * 2).abs_diff(width) <= 2,
        "높이는 새 그림 비율(2:1): {} × {}",
        shown.display_width,
        shown.display_height
    );
    let claim = session
        .paragraphs()
        .into_iter()
        .find(|p| p.text.starts_with("제1항에 있어서"))
        .unwrap()
        .id;
    session
        .replace_text(&claim, "제1항에 있어서,\n덮개를 더 포함하는 장치.")
        .unwrap();
    let export = amend(&mut session).unwrap();
    let tail = export.xml.split_once("<Amendment>\n").unwrap().1;
    assert!(
        tail.starts_with(
            "<AmendBody elementName=\"claim\" status=\"A\" attributeName=\"num\" attributeValue=\"2\">\n\
             <claim num=\"2\"><claim-text>제1항에 있어서,<br/>덮개를 더 포함하는 장치.</claim-text></claim></AmendBody>\n\
             <AmendBody elementName=\"figure\" status=\"A\" attributeName=\"num\" attributeValue=\"2\">\n\
             <figure num=\"2\"><img id=\"i0002\" he=\"40\" wi=\"80\" file=\"pat00003.jpg\" img-format=\"jpg\"/></figure>\n\
             </AmendBody>\n</Amendment>"
        ),
        "{tail}"
    );
    let mut dta = zip::ZipArchive::new(std::io::Cursor::new(export.dta.clone())).unwrap();
    let mut picture = Vec::new();
    dta.by_name("pat00003.jpg")
        .unwrap()
        .read_to_end(&mut picture)
        .unwrap();
    let picture = image::load_from_memory(&picture).unwrap();
    assert_eq!(
        (picture.width(), picture.height()),
        (400, 200),
        "새 그림이 dta 에"
    );

    // 크기만 바꾸기 → 그 도면만 `figure A` · 이름 그대로.
    let mut session = EditorSession::open(&fin).unwrap();
    let figure_one = session.document.images[0].id.clone();
    session.resize_image(&figure_one, 1.5).unwrap();
    let export = amend(&mut session).unwrap();
    let kinds: Vec<&str> = export
        .xml
        .split("<AmendBody elementName=\"")
        .skip(1)
        .collect();
    assert_eq!(kinds.len(), 1, "{}", export.xml);
    assert!(kinds[0].starts_with("figure\""), "{}", export.xml);
    assert!(kinds[0].contains("file=\"pat00001.jpg\""), "{}", export.xml);

    // 손대지 않으면 「변경된 내용이 없습니다」.
    let mut session = EditorSession::open(&fin).unwrap();
    let body = session.paragraphs()[4].id.clone();
    session.set_alignment(&[&body], "left").unwrap();
    session.set_alignment(&[&body], "justified").unwrap();
    assert_eq!(amend(&mut session).unwrap_err(), "amendment_empty");
}

/// 표제(【도 3b】 · 【수학식 1】) 바로 앞 빈 줄 지우기: 빈 줄 끝에서 Delete(= 표제를 빈 줄에 붙이기)도,
/// 앞 문단 끝부터 표제 앞까지 고른 지우기도 빈 줄만 없앤다 — 「표제 문단이 걸려 있어」 거절이 아니다.
#[test]
fn deletes_an_empty_line_before_a_heading() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("의견서.HLT");
    hlt_core::save_new_opinion_as_new(&path, hlt_core::WriteOptions::default()).unwrap();
    let mut png = Vec::new();
    image::RgbImage::from_pixel(8, 4, image::Rgb([255, 255, 255]))
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    let prepared = |session: &mut EditorSession| -> Vec<String> {
        let body = session.paragraphs()[1].id.clone();
        session.replace_text(&body, "본문\n").unwrap();
        let empty = session.paragraphs()[2].id.clone();
        session
            .insert_figure(&empty, hlt_core::FigureKind::Math, png.clone(), 40.0, 20.0)
            .unwrap();
        let texts: Vec<String> = session
            .paragraphs()
            .iter()
            .map(|p| p.text.clone())
            .collect();
        assert_eq!(texts[1..4], ["본문", "", "【수학식 1】"], "{texts:?}");
        session.paragraphs()[1..4]
            .iter()
            .map(|p| p.id.clone())
            .collect()
    };
    let after = |session: &EditorSession| -> Vec<String> {
        session.paragraphs()[1..3]
            .iter()
            .map(|p| p.text.clone())
            .collect()
    };

    let mut session = EditorSession::open(&path).unwrap();
    let ids = prepared(&mut session);
    session.merge_with_previous(&ids[2]).unwrap();
    assert_eq!(after(&session), ["본문", "【수학식 1】"], "Delete");

    let mut session = EditorSession::open(&path).unwrap();
    let ids = prepared(&mut session);
    session.delete_range(&ids[0], 2, &ids[2], 0).unwrap();
    assert_eq!(after(&session), ["본문", "【수학식 1】"], "고른 지우기");

    let mut session = EditorSession::open(&path).unwrap();
    let ids = prepared(&mut session);
    session.delete_range(&ids[1], 0, &ids[2], 0).unwrap();
    assert_eq!(
        after(&session),
        ["본문", "【수학식 1】"],
        "빈 줄 맨 앞부터 고른 지우기"
    );

    // 표제 바로 뒤 빈 줄에서 Backspace: 빈 줄만 지운다.
    let mut session = EditorSession::open(&path).unwrap();
    prepared(&mut session);
    let image = session.paragraphs()[4].id.clone();
    session.replace_text(&image, "\n_").unwrap();
    let texts: Vec<String> = session.paragraphs()[3..6]
        .iter()
        .map(|p| p.text.clone())
        .collect();
    assert_eq!(texts, ["【수학식 1】", "", "_"], "표제 뒤 빈 줄");
    let empty = session.paragraphs()[4].id.clone();
    session.merge_with_previous(&empty).unwrap();
    let texts: Vec<String> = session.paragraphs()[3..5]
        .iter()
        .map(|p| p.text.clone())
        .collect();
    assert_eq!(texts, ["【수학식 1】", "_"], "Backspace");

    // 글이 있는 문단에 표제를 붙이는 것은 여전히 거절한다.
    let mut session = EditorSession::open(&path).unwrap();
    let ids = prepared(&mut session);
    session.merge_with_previous(&ids[1]).unwrap();
    let heading = session.paragraphs()[2].id.clone();
    let error = session.merge_with_previous(&heading).unwrap_err();
    assert_eq!(error.details["reason"], "heading_paragraph");
}

/// 합성 최종본: 도면 2장 · 청구항 2 · 문단 2 짜리 명세서를 굽고 제출파일(.fin)로.
fn synthetic_fin(dir: &std::path::Path) -> std::path::PathBuf {
    synthetic_fin_with(dir, SYNTHETIC_SPEC)
}

const SYNTHETIC_SPEC: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<KIPO><PatentCAFDOC>
<description><invention-title>시험 장치{TEST APPARATUS}</invention-title>
<technical-field><p num="0001">본 발명은 시험 장치에 관한 것이다.</p></technical-field>
</description>
<claims>
<claim num="1"><claim-text>몸체를 포함하는 장치.</claim-text></claim>
<claim num="2"><claim-text>제1항에 있어서, 덮개를 더 포함하는 장치.</claim-text></claim>
</claims>
<abstract><summary><p num="0001a">시험 장치.</p></summary><abstract-figure><figref num="1"/></abstract-figure></abstract>
<drawings>
<figure num="1"><img id="i0001" he="60" wi="80" file="pat00001.jpg" img-format="jpg"/></figure>
<figure num="2"><img id="i0002" he="60" wi="80" file="pat00002.jpg" img-format="jpg"/></figure>
</drawings>
</PatentCAFDOC></KIPO>"#;

/// `xml` 명세서(그림 pat00001 · pat00002)를 굽고 제출파일(.fin)로.
fn synthetic_fin_with(dir: &std::path::Path, spec: &str) -> std::path::PathBuf {
    use std::io::Write;
    // 통특기 최종본처럼 hlz 에 명세서 XML 을 글자 그대로 싣는다 — 서안으로 구워 낸 fin 이면 서안이 못 읽는 모양이
    // 이미 깎여 있어 왕복 손실이 안 보인다.
    let jpeg = |shift: u32| {
        let mut image = image::RgbImage::from_pixel(400, 300, image::Rgb([255, 255, 255]));
        for x in 50 + shift..200 + shift {
            for y in 50..200 {
                image.put_pixel(x, y, image::Rgb([0, 0, 0]));
            }
        }
        let mut bytes = Vec::new();
        image
            .write_to(
                &mut std::io::Cursor::new(&mut bytes),
                image::ImageFormat::Jpeg,
            )
            .unwrap();
        bytes
    };
    let mut hlz = Vec::new();
    {
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(&mut hlz));
        let options = zip::write::SimpleFileOptions::default();
        for (name, bytes) in [
            ("spec.xml", spec.as_bytes().to_vec()),
            ("pat00001.jpg", jpeg(0)),
            ("pat00002.jpg", jpeg(80)),
        ] {
            zip.start_file(name, options).unwrap();
            zip.write_all(&bytes).unwrap();
        }
        zip.finish().unwrap();
    }
    let fin = dir.join("spec.fin");
    let bytes = hlt_core::build_fin(
        &hlz,
        &hlt_core::FinExportOptions {
            hlz_name: "spec.hlz".into(),
            app_date: "2026-10-22".into(),
            app_time: "1761100000".into(),
            image_time: String::new(),
            amendments: Vec::new(),
        },
    )
    .unwrap();
    std::fs::write(&fin, bytes).unwrap();
    fin
}

/// 차례 보정: 1차 보정서가 든 최종본(.fin)을 열면 1차가 적용된 글이고, 거기서 만든 보정서는 2차다 —
/// 새로 고친 것만 싣고(1차 항목은 다시 싣지 않는다) `dtaVersion="003"` · `xresult` 에 `AMDCNT=2` · `AMD002`.
/// 문단 번호는 편집 세션이 든 식별번호로 매긴다(서안이 구운 HLT 에는 식별번호가 없다) — 문단을 나눠도 거절하지 않는다.
#[test]
fn a_second_amendment_builds_on_the_first() {
    use std::io::Read;
    let temp = tempfile::tempdir().unwrap();
    let fin = synthetic_fin(temp.path());
    let amend = |fin: &std::path::Path, session: &mut EditorSession, dta: &str| {
        let after = session.materialize().unwrap();
        let kipo = hlt_core::KipoExportOptions {
            paragraph_numbers: session.paragraph_numbers(),
            ..Default::default()
        };
        hlt_core::export_amendment_from_fin(
            fin,
            &after,
            dta,
            "2026-10-22",
            &kipo,
            &hlt_core::AmendmentOptions {
                dta_version: String::new(), // 차수로 매긴다(GUI · CLI 와 같다)
                ..Default::default()
            },
        )
        .map_err(|error| error.details["reason"].clone())
    };
    let find = |session: &EditorSession, head: &str| {
        session
            .paragraphs()
            .into_iter()
            .find(|p| p.text.starts_with(head))
            .unwrap_or_else(|| panic!("{head}"))
            .id
    };
    let xresult = |fin: &[u8]| {
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(fin.to_vec())).unwrap();
        let mut raw = Vec::new();
        archive
            .by_name("xresult.inf")
            .unwrap()
            .read_to_end(&mut raw)
            .unwrap();
        encoding_rs::EUC_KR.decode(&raw).0.into_owned()
    };

    // 1차: 청구항 1.
    let mut session = EditorSession::open(&fin).unwrap();
    let claim = find(&session, "몸체를");
    session
        .replace_text(&claim, "몸체와 바닥을 포함하는 장치.")
        .unwrap();
    let first = amend(&fin, &mut session, "spec_1차.dta").unwrap();
    assert!(first.xml.contains("dtaVersion=\"002\""), "{}", first.xml);
    let first_fin = temp.path().join("spec_1차.fin");
    std::fs::write(&first_fin, &first.fin).unwrap();

    // 2차: 1차가 든 최종본을 연다 → 1차 글이 보인다 · 청구항 2 와 문단 0001 을 고치고, 문단 0001 은 둘로 나눈다.
    let mut session = EditorSession::open(&first_fin).unwrap();
    find(&session, "몸체와 바닥을");
    let claim = find(&session, "제1항에 있어서");
    session
        .replace_text(&claim, "제1항에 있어서, 뚜껑을 더 포함하는 장치.")
        .unwrap();
    let body = find(&session, "본 발명은");
    session
        .replace_text(
            &body,
            "본 발명은 시험 장치에 관한 것이다.\n특히 덮개에 관한 것이다.",
        )
        .unwrap();
    let second = amend(&first_fin, &mut session, "spec_2차.dta").unwrap();
    assert!(second.xml.contains("dtaVersion=\"003\""), "{}", second.xml);
    let items: Vec<&str> = second.xml.split("<AmendBody ").skip(1).collect();
    assert_eq!(
        items.len(),
        2,
        "1차 항목은 다시 싣지 않는다: {}",
        second.xml
    );
    assert!(
        items[0].starts_with("elementName=\"p\" status=\"A\" attributeName=\"num\" attributeValue=\"0001\">\n<p num=\"0001\">본 발명은 시험 장치에 관한 것이다.<br/>특히 덮개에 관한 것이다.</p>"),
        "나눈 줄은 앞 번호 문단에 <br/>: {}",
        items[0]
    );
    assert!(
        items[1].contains("attributeValue=\"2\"") && items[1].contains("뚜껑을"),
        "{}",
        items[1]
    );
    let index = xresult(&second.fin);
    assert!(index.contains("AMDCNT=2"), "{index}");
    assert!(
        index.contains("AMD001=spec_1차.dta,") && index.contains("AMD002=spec_2차.dta,"),
        "{index}"
    );

    // 2차까지 든 최종본: 둘 다 적용된 글 · 손대지 않으면 「변경 없음」.
    let second_fin = temp.path().join("spec_2차.fin");
    std::fs::write(&second_fin, &second.fin).unwrap();
    let mut session = EditorSession::open(&second_fin).unwrap();
    find(&session, "몸체와 바닥을");
    find(&session, "제1항에 있어서, 뚜껑을");
    let body = find(&session, "본 발명은");
    session.set_alignment(&[&body], "left").unwrap();
    session.set_alignment(&[&body], "justified").unwrap();
    assert_eq!(
        amend(&second_fin, &mut session, "spec_3차.dta").unwrap_err(),
        "amendment_empty"
    );
}

/// 손대지 않은 최종본은 보정이 아니다 — 통특기 최종본 XML 의 모양(실물 232건에서 왕복이 깨지던 것)을 열고 다시 내도 같다:
/// 빈 번호 문단 · 탭만 든 문단 · 끝에 빈 줄이 있는 청구항 · 명칭 끝 공백 · 요약 끝 빈 줄 · 쪼개진 밑줄 구간.
#[test]
fn an_untouched_final_version_is_not_an_amendment() {
    let temp = tempfile::tempdir().unwrap();
    let spec = SYNTHETIC_SPEC
        .replace("시험 장치{TEST APPARATUS}", "시험 장치{TEST APPARATUS} ")
        .replace(
            "<p num=\"0001\">본 발명은 시험 장치에 관한 것이다.</p>",
            "<p num=\"0001\">본 발명은 <u>시험 </u><u>장치에</u> 관한 것이다.</p>\n<p num=\"0002\">\t</p>\n<p num=\"0003\"></p>",
        )
        .replace("<p num=\"0001a\">시험 장치.</p>", "<p num=\"0001a\">시험 장치.<br/> </p>")
        .replace(
            "</technical-field>",
            "</technical-field>\n<citation-list>\n<patent-literature>\n<p num=\"0004\"><patcit num=\"0001\"><text>KR 10-2099-0000001 A</text></patcit>\n<patcit num=\"0002\" dnum=\"KR10-0000002\" dnum-type=\"publication number\"><document-id><country>KR</country><doc-number>10-0000002</doc-number><kind>B</kind><name></name><date></date></document-id></patcit>\n</p>\n</patent-literature>\n<non-patent-literature>\n<p num=\"0005\"><nplcit num=\"0001\"><text> 홍길동, 시험 서적, 2001</text></nplcit>\n<nplcit num=\"0002\"><text> 김철수, 시험 학회지, 2002</text></nplcit>\n</p>\n</non-patent-literature></citation-list>",
        )
        .replace(
            "몸체를 포함하는 장치.</claim-text>",
            "몸체를 포함하는 장치.<br/></claim-text>",
        )
        .replace(
            "덮개를 더 포함하는 장치.</claim-text>",
            "덮개를 더 포함하는 장치. <br/><br/><br/></claim-text>",
        );
    let fin = synthetic_fin_with(temp.path(), &spec);
    // 선행기술문헌 줄 = 통특기 「최종본 불러오기」 줄(실측): 서지 꼴은 괄호 뒤 공백 둘 · 글 앞 공백은 지운다.
    let lines: Vec<String> = EditorSession::open(&fin)
        .unwrap()
        .paragraphs()
        .into_iter()
        .map(|p| p.text)
        .skip_while(|text| text != "【선행기술문헌】")
        .take(7)
        .collect();
    assert_eq!(
        lines,
        [
            "【선행기술문헌】",
            "【특허문헌】",
            "(특허문헌 1) KR 10-2099-0000001 A",
            "(특허문헌 2)  KR10-0000002 B",
            "【비특허문헌】",
            "(비특허문헌 1) 홍길동, 시험 서적, 2001",
            "(비특허문헌 2) 김철수, 시험 학회지, 2002",
        ]
    );
    let mut session = EditorSession::open(&fin).unwrap();
    let body = session
        .paragraphs()
        .into_iter()
        .find(|p| p.text.starts_with("본 발명은"))
        .unwrap()
        .id;
    session.set_alignment(&[&body], "left").unwrap();
    session.set_alignment(&[&body], "justified").unwrap();
    let after = session.materialize().unwrap();
    let kipo = hlt_core::KipoExportOptions {
        paragraph_numbers: session.paragraph_numbers(),
        ..Default::default()
    };
    let result = hlt_core::export_amendment_from_fin(
        &fin,
        &after,
        "spec_1.dta",
        "2026-10-22",
        &kipo,
        &Default::default(),
    );
    match result {
        Err(error) => assert_eq!(error.details["reason"], "amendment_empty"),
        Ok(export) => panic!("손대지 않았는데 보정 항목: {}", export.xml),
    }
}

/// 앞선 보정서 dta 안에서 XML 이 첫 항목이 아니어도(옛 통특기 도면 보정 = 그림들 뒤에 XML) 최종본을 읽는다.
#[test]
fn reads_a_previous_amendment_whose_xml_is_not_first() {
    use std::io::{Read, Write};
    let temp = tempfile::tempdir().unwrap();
    let fin = synthetic_fin(temp.path());
    let mut session = EditorSession::open(&fin).unwrap();
    let figure = session.document.images[1].id.clone();
    let mut png = Vec::new();
    image::RgbImage::from_pixel(400, 200, image::Rgb([0, 0, 0]))
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    session.replace_picture(&figure, &png).unwrap();
    let after = session.materialize().unwrap();
    let options = hlt_core::AmendmentOptions {
        dta_version: String::new(),
        ..Default::default()
    };
    let export = hlt_core::export_amendment_from_fin(
        &fin,
        &after,
        "spec_1.dta",
        "2026-10-22",
        &Default::default(),
        &options,
    )
    .unwrap();
    // dta 를 그림 먼저 · XML 나중으로 다시 묶고 최종본에 넣는다.
    let mut entries = Vec::new();
    let mut dta = zip::ZipArchive::new(std::io::Cursor::new(export.dta.clone())).unwrap();
    for index in 0..dta.len() {
        let mut entry = dta.by_index(index).unwrap();
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).unwrap();
        entries.push((entry.name().to_string(), bytes));
    }
    assert!(
        entries[0].0.ends_with(".xml") && entries.len() == 2,
        "{:?}",
        entries.iter().map(|e| &e.0).collect::<Vec<_>>()
    );
    entries.rotate_left(1);
    let mut reordered = Vec::new();
    {
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(&mut reordered));
        for (name, bytes) in &entries {
            zip.start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap();
    }
    let mut hlz = Vec::new();
    let mut original = zip::ZipArchive::new(std::fs::File::open(&fin).unwrap()).unwrap();
    original
        .by_name("spec.hlz")
        .unwrap()
        .read_to_end(&mut hlz)
        .unwrap();
    let amended = temp.path().join("spec_1차.fin");
    let bytes = hlt_core::build_fin(
        &hlz,
        &hlt_core::FinExportOptions {
            hlz_name: "spec.hlz".into(),
            app_date: "2026-10-22".into(),
            app_time: "1761100000".into(),
            image_time: String::new(),
            amendments: vec![hlt_core::FinAmendment {
                file_name: "spec_1.dta".into(),
                date: "2026-10-22".into(),
                bytes: reordered,
            }],
        },
    )
    .unwrap();
    std::fs::write(&amended, bytes).unwrap();

    // 열면 바꾼 도 2 · 손대지 않고 보정서를 만들면 「변경 없음」(앞 보정서의 그림이 최종본 그림이다).
    let mut session = EditorSession::open(&amended).unwrap();
    let shown = &session.document.images[1];
    assert!(
        (shown.display_height * 2).abs_diff(shown.display_width) <= 2,
        "바꾼 도 2(2:1): {} × {}",
        shown.display_width,
        shown.display_height
    );
    let after = session.materialize().unwrap();
    let error = hlt_core::export_amendment_from_fin(
        &amended,
        &after,
        "spec_2.dta",
        "2026-10-22",
        &Default::default(),
        &options,
    )
    .unwrap_err();
    assert_eq!(error.details["reason"], "amendment_empty");
}

/// 식별번호는 HLT 에 실린다: 최종본(.fin)을 열어 HLT 로 저장하면 보정 명세서(종류 111)이고 문단마다 식별번호가 있다 —
/// 그 HLT 를 새로 열어(세션에 번호 기억 없음) 문단을 나눠도 보정서가 번호대로 나온다(나눈 줄은 앞 번호 문단에 `<br/>`).
/// 예전에는 HLT 에 번호를 안 써서 다시 열면 번호가 사라지고 「식별번호가 없다」로 거절됐다.
#[test]
fn identification_numbers_survive_saving_the_opened_final_version() {
    let temp = tempfile::tempdir().unwrap();
    let fin = synthetic_fin(temp.path());
    let saved = temp.path().join("보정용.HLT");
    EditorSession::open(&fin).unwrap().save_as(&saved).unwrap();
    let read = hlt_core::inspect_path(&saved, Default::default()).unwrap();
    assert_eq!(read.summary.document_type_raw, 0x8000 + 111, "보정 명세서");
    let numbered: Vec<(String, Option<u32>)> = read
        .paragraphs
        .iter()
        .filter(|p| p.wipo_id.is_some())
        .map(|p| (p.text.chars().take(6).collect(), p.wipo_id))
        .collect();
    assert_eq!(
        numbered,
        [("본 발명은 ".to_string(), Some(1))],
        "식별번호 0001"
    );

    let mut session = EditorSession::open(&saved).unwrap();
    assert!(session.editable(), "보정 명세서도 고친다");
    let body = session
        .paragraphs()
        .into_iter()
        .find(|p| p.text.starts_with("본 발명은"))
        .unwrap();
    assert_eq!(
        body.number.as_deref(),
        Some("0001"),
        "다시 연 HLT 에서 번호를 읽는다"
    );
    session
        .replace_text(
            &body.id,
            "본 발명은 시험 장치에 관한 것이다.\n특히 덮개에 관한 것이다.",
        )
        .unwrap();
    let after = session.materialize().unwrap();
    let export = hlt_core::export_amendment_from_fin(
        &fin,
        &after,
        "spec_1.dta",
        "2026-10-22",
        &Default::default(), // 세션 번호를 넘기지 않는다 — HLT 의 식별번호만으로
        &hlt_core::AmendmentOptions {
            dta_version: String::new(),
            ..Default::default()
        },
    )
    .unwrap();
    let items: Vec<&str> = export.xml.split("<AmendBody ").skip(1).collect();
    assert_eq!(items.len(), 1, "{}", export.xml);
    assert!(
        items[0].contains(
            "<p num=\"0001\">본 발명은 시험 장치에 관한 것이다.<br/>특히 덮개에 관한 것이다.</p>"
        ),
        "{}",
        export.xml
    );
}

/// 보정 명세서의 식 번호: 통특기처럼 【수학식 N】 표제가 식별번호를 들고 식 그림 줄은 0 이다(통특기 「최종본 불러오기」 실물과 줄마다 같은 규칙).
#[test]
fn a_formula_heading_carries_the_identification_number() {
    let temp = tempfile::tempdir().unwrap();
    let spec = SYNTHETIC_SPEC.replace(
        "<p num=\"0001\">본 발명은 시험 장치에 관한 것이다.</p>",
        "<p num=\"0001\">본 발명은 시험 장치에 관한 것이다.</p>\n<p num=\"0002\"><maths num=\"1\"><img id=\"i0003\" he=\"10\" wi=\"40\" file=\"pat00001.jpg\" img-format=\"jpg\"/></maths></p>\n<p num=\"0003\">여기서 식은 예시다.</p>",
    );
    let fin = synthetic_fin_with(temp.path(), &spec);
    let saved = temp.path().join("보정용.HLT");
    EditorSession::open(&fin).unwrap().save_as(&saved).unwrap();
    let read = hlt_core::inspect_path(&saved, Default::default()).unwrap();
    let ids: Vec<(String, Option<u32>)> = read
        .paragraphs
        .iter()
        .skip_while(|p| !p.text.starts_with("본 발명은"))
        .take(4)
        .map(|p| {
            (
                p.text.chars().take(7).collect(),
                p.wipo_id.filter(|id| *id != 0),
            )
        })
        .collect();
    assert_eq!(
        ids,
        [
            ("본 발명은 시".to_string(), Some(1)),
            ("【수학식 1】".to_string(), Some(2)),
            ("_".to_string(), None),
            ("여기서 식은 ".to_string(), Some(3)),
        ]
    );
}

/// 검토보고서 보정안 걸기: 보고서(docx)의 「보정안 1」 표(추적 변경) → 청구항 바꾸기 · 지우기 · 새 항, 고른 오기 정정 →
/// 보정서에 `claim A` · `claim D` · `claim I` · `p A`. 보정 전 문언이 최종본과 다른 항은 건너뛰고 알린다 · 되돌리기 한 번.
#[test]
fn applies_a_review_report_proposal() {
    use std::io::Write;
    let temp = tempfile::tempdir().unwrap();
    let fin = synthetic_fin(temp.path());
    let p = |runs: String| format!("<w:p>{runs}</w:p>");
    let r = |text: &str| format!("<w:r><w:t xml:space=\"preserve\">{text}</w:t></w:r>");
    let ins = |text: &str| format!("<w:ins><w:r><w:t>{text}</w:t></w:r></w:ins>");
    let del = |text: &str| format!("<w:del><w:r><w:delText>{text}</w:delText></w:r></w:del>");
    let table = |label: &str, body: String| {
        format!(
            "<w:tbl><w:tr><w:tc>{}</w:tc><w:tc>{body}</w:tc></w:tr></w:tbl>",
            p(r(label))
        )
    };
    let first = [
        p(r("【청구항 1】")),
        p([
            r("몸체"),
            del("를"),
            ins("와 바닥을"),
            r(" 포함하는 장치"),
            del("."),
            ins(","),
        ]
        .concat()),
        p(ins("덮개를 더 포함하는 장치.")),
        p(del("【청구항 2】")),
        p(del("제1항에 있어서, 덮개를 더 포함하는 장치.")),
        p(ins("【청구항 3】")),
        p(ins("제1항에 있어서, 손잡이를 더 포함하는 장치.")),
    ]
    .concat();
    // 보정 전 문언이 최종본과 다르다(보고서를 다른 판에서 썼다).
    let second = [
        p(r("【청구항 1】")),
        p(format!("{}{}", del("다른 글."), ins("새 글."))),
    ]
    .concat();
    let xml = format!(
        "<w:document xmlns:w=\"w\"><w:body>{}{}{}{}</w:body></w:document>",
        p(r("4. 보정안")),
        table("보정안 1", first),
        table("보정안 2", second),
        p(r(
            "5. 기타: 단락 [0001]의 “시험 장치”는 “검사 장치”의 오기입니다."
        )),
    );
    let docx = temp.path().join("검토보고서.docx");
    {
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&docx).unwrap());
        zip.start_file(
            "word/document.xml",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        zip.write_all(xml.as_bytes()).unwrap();
        zip.finish().unwrap();
    }
    let report = hlt_core::read_review_report(&docx).unwrap();
    assert_eq!(report.proposals.len(), 2);
    assert_eq!(report.notes.len(), 1, "{:?}", report.notes);

    let mut session = EditorSession::open(&fin).unwrap();
    let texts_before: Vec<String> = session.paragraphs().into_iter().map(|p| p.text).collect();
    let failed = session
        .apply_review(
            &report.proposals[1].claims,
            report.proposals[1].tracked,
            &[],
        )
        .unwrap();
    assert_eq!(
        failed.claims_failed,
        [(
            "1".to_string(),
            "보정 전 문언이 최종본과 다릅니다".to_string()
        )]
    );
    let outcome = session
        .apply_review(
            &report.proposals[0].claims,
            report.proposals[0].tracked,
            &report.notes,
        )
        .unwrap();
    assert_eq!(outcome.claims_changed, ["1"]);
    assert_eq!(outcome.claims_deleted, ["2"]);
    assert_eq!(outcome.claims_added, ["3"]);
    assert!(
        outcome.claims_failed.is_empty(),
        "{:?}",
        outcome.claims_failed
    );
    assert_eq!(outcome.notes_applied, [(0, 1)]);
    let texts: Vec<String> = session.paragraphs().into_iter().map(|p| p.text).collect();
    let at = texts.iter().position(|t| t == "【청구항 1】").unwrap();
    assert_eq!(
        texts[at..at + 5],
        [
            "【청구항 1】",
            "몸체와 바닥을 포함하는 장치,",
            "덮개를 더 포함하는 장치.",
            "【청구항 3】",
            "제1항에 있어서, 손잡이를 더 포함하는 장치."
        ]
    );
    assert!(texts.contains(&"본 발명은 검사 장치에 관한 것이다.".to_string()));
    assert!(
        texts.contains(&"시험 장치{TEST APPARATUS}".to_string()),
        "번호 문단 밖은 그대로"
    );

    let after = session.materialize().unwrap();
    let export = hlt_core::export_amendment_from_fin(
        &fin,
        &after,
        "spec_1.dta",
        "2026-10-22",
        &hlt_core::KipoExportOptions {
            paragraph_numbers: session.paragraph_numbers(),
            ..Default::default()
        },
        &hlt_core::AmendmentOptions {
            dta_version: String::new(),
            ..Default::default()
        },
    )
    .unwrap();
    let items: Vec<String> = export
        .xml
        .split("<AmendBody elementName=\"")
        .skip(1)
        .map(|item| {
            let kind = item.split('"').next().unwrap();
            let status = item
                .split("status=\"")
                .nth(1)
                .unwrap()
                .split('"')
                .next()
                .unwrap();
            let number = item
                .split("attributeValue=\"")
                .nth(1)
                .unwrap()
                .split('"')
                .next()
                .unwrap();
            format!("{kind} {status} {number}")
        })
        .collect();
    assert_eq!(
        items,
        ["p A 0001", "claim A 1", "claim D 2", "claim I 3"],
        "{}",
        export.xml
    );
    // 이음매: 보정 표시가 「바뀐 것」으로 보이는 요소 = 보정서가 내는 항목.
    let marks = session.amendment_marks().expect("최종본으로 연 문서");
    let element = |label: &str, status: &str| match label.strip_prefix("청구항 ") {
        Some(number) => format!("claim {status} {number}"),
        None => format!("p {status} {}", label.trim_matches(['【', '】'])),
    };
    let mut shown: Vec<String> = marks
        .changed
        .iter()
        .map(|label| element(label, "A"))
        .chain(marks.removed.iter().map(|label| element(label, "D")))
        .chain(marks.added.iter().map(|label| element(label, "I")))
        .collect();
    let mut expected = items.clone();
    shown.sort();
    expected.sort();
    assert_eq!(shown, expected, "{marks:?}");
    assert!(session.claim_citation_issues().is_empty());
    // 보정 근거: 바뀐 항(1)과 새 항(3)이 다 덮인다(지운 항 2 는 새 말이 없다).
    let basis = session.amendment_basis().unwrap();
    let claims: Vec<(u32, bool)> = basis.iter().map(|b| (b.claim, b.added)).collect();
    assert_eq!(claims, [(1, false), (3, true)], "{basis:?}");

    // 되돌리기 한 번에 전부.
    session.undo().unwrap();
    let texts: Vec<String> = session.paragraphs().into_iter().map(|p| p.text).collect();
    assert_eq!(texts, texts_before);
    assert_eq!(
        session.amendment_marks().unwrap(),
        hlt_core::AmendmentMarks::default()
    );
}

/// 보정 표시에 도면 교체: 그림만 바꾼 도면도 「바뀐 것」(화면 글 `_` 은 같다) · 바꾸지 않은 도면은 그대로.
#[test]
fn amendment_marks_show_a_replaced_figure() {
    let temp = tempfile::tempdir().unwrap();
    let fin = synthetic_fin(temp.path());
    let mut session = EditorSession::open(&fin).unwrap();
    let figures_changed = |marks: &hlt_core::AmendmentMarks| -> Vec<String> {
        marks
            .changed
            .iter()
            .filter(|label| label.starts_with("도 "))
            .cloned()
            .collect()
    };
    assert!(figures_changed(&session.amendment_marks_from(false).unwrap()).is_empty());
    // 크기는 그대로 · 글만 다른 그림(표시 크기가 같아도 그림이 바뀐 것은 잡혀야 한다).
    let figure = session.document.images[1].id.clone();
    let code = session.document.images[1].object_code;
    let old = image::load_from_memory(&session.image_png(code).unwrap()).unwrap();
    let mut png = Vec::new();
    image::RgbImage::from_pixel(old.width(), old.height(), image::Rgb([200, 30, 30]))
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    session.replace_picture(&figure, &png).unwrap();
    let marks = session.amendment_marks_from(false).unwrap();
    let changed = figures_changed(&marks);
    assert_eq!(changed.len(), 1, "{marks:?}");
    // 바뀐 줄 표시는 그 도면의 그림 문단에.
    let paragraphs = session.paragraphs();
    let heading = paragraphs
        .iter()
        .position(|p| p.text.trim() == format!("【{}】", changed[0]))
        .unwrap();
    assert!(
        marks
            .paragraphs
            .iter()
            .any(|mark| mark.id == paragraphs[heading + 1].id),
        "{marks:?}"
    );
    // 글만 견주는 옛 길은 그림을 모른다.
    let plain = hlt_core::amendment_marks(&session.paragraphs(), &session.paragraphs());
    assert!(plain.changed.is_empty());
}

#[test]
#[ignore = "실물 work/pct_a 필요(공개 저장소에 없음 · 있으면 --ignored 로)"]
fn comparing_with_another_hlt_marks_only_the_edited_paragraphs() {
    // 식별번호 없는 그냥 HLT 끼리: 상세설명 문단을 글 차례로 짝짓는다 — 긴 문서에서 한 곳 고침이 한 곳으로만 나와야 한다
    // (앞 · 뒤 같은 곳을 먼저 짝짓기 전에는 되풀이 문단에 짝이 엇나가 수백 문단이 지운 것 · 넣은 것으로 나왔다).
    let real =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../work/pct_a/pct_a_full_v5.HLT");
    let mut session = EditorSession::open(&real).unwrap();
    session.compare_with(&real).unwrap();
    let unchanged = session.amendment_marks_against_file().unwrap();
    assert!(
        unchanged.changed.is_empty() && unchanged.added.is_empty() && unchanged.removed.is_empty()
    );
    let long: Vec<_> = session
        .paragraphs()
        .into_iter()
        .filter(|p| p.text.chars().count() > 40 && !p.text.starts_with('【'))
        .collect();
    session
        .replace_text(&long[30].id, &format!("{}추가", long[30].text))
        .unwrap();
    session
        .replace_text(&long[200].id, &format!("{}\n새 문단", long[200].text))
        .unwrap();
    let marks = session.amendment_marks_against_file().unwrap();
    assert_eq!(marks.changed.len(), 1, "{:?}", marks.changed);
    assert_eq!(marks.added.len(), 1, "{:?}", marks.added);
    assert!(marks.removed.is_empty(), "{:?}", marks.removed);
}

#[test]
fn find_options_case_whole_word_regex_and_group_replace() {
    use hlt_core::{FindQuery, ReplaceFormat};
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("의견서.HLT");
    hlt_core::save_new_opinion_as_new(&path, hlt_core::WriteOptions::default()).unwrap();
    let mut session = EditorSession::open(&path).unwrap();
    let body = session.paragraphs()[1].id.clone();
    session
        .replace_text(&body, "Abc abc 기판은 기판 기판부 기판도체 제1항 제12항")
        .unwrap();
    let count =
        |session: &mut EditorSession, query: FindQuery| session.find_checked(&query).unwrap().len();
    let text = |value: &str| FindQuery {
        text: value.into(),
        ..Default::default()
    };
    assert_eq!(count(&mut session, text("abc")), 1, "기본은 대소문자 구분");
    assert_eq!(
        count(
            &mut session,
            FindQuery {
                case_insensitive: true,
                ..text("abc")
            }
        ),
        2
    );
    assert_eq!(count(&mut session, text("기판")), 4);
    assert_eq!(
        count(
            &mut session,
            FindQuery {
                whole_word: true,
                ..text("기판")
            }
        ),
        2,
        "「기판은」(조사) · 「기판」은 걸리고 「기판부」 · 「기판도체」는 안 걸린다"
    );
    assert_eq!(
        count(&mut session, text("제(\\d+)항")),
        0,
        "정규식이 아니면 글 그대로"
    );
    let pattern = FindQuery {
        regex: true,
        ..text("제(\\d+)항")
    };
    let found = session.find_checked(&pattern).unwrap();
    assert_eq!(found.len(), 2);
    assert_eq!(
        (found[1].start, found[1].end),
        (28, 32),
        "글자 자리(바이트 아님)"
    );
    let error = session
        .find_checked(&FindQuery {
            regex: true,
            ..text("(")
        })
        .unwrap_err();
    assert_eq!(error.details["reason"], "find_pattern");

    session
        .replace_pattern(&found, &pattern, "청구항 $1", ReplaceFormat::Keep)
        .unwrap();
    let after = session.paragraphs()[1].text.clone();
    assert_eq!(
        after,
        "Abc abc 기판은 기판 기판부 기판도체 청구항 1 청구항 12"
    );
    session.undo().unwrap();
    assert_eq!(
        session.paragraphs()[1].text,
        "Abc abc 기판은 기판 기판부 기판도체 제1항 제12항",
        "되돌리기 한 번"
    );
}

#[test]
fn replace_texts_changes_several_paragraphs_in_one_undo_step() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("의견서.HLT");
    hlt_core::save_new_opinion_as_new(&path, hlt_core::WriteOptions::default()).unwrap();
    let mut session = EditorSession::open(&path).unwrap();
    let body = session.paragraphs()[1].id.clone();
    session
        .replace_text(&body, "제3항에 있어서\n제5항에 있어서")
        .unwrap();
    let ids: Vec<String> = session.paragraphs()[1..3]
        .iter()
        .map(|p| p.id.clone())
        .collect();
    let before: Vec<String> = session
        .paragraphs()
        .iter()
        .map(|p| p.text.clone())
        .collect();
    session
        .replace_texts(&[
            (ids[0].clone(), "제2항에 있어서".into()),
            (ids[1].clone(), "제4항에 있어서".into()),
        ])
        .unwrap();
    let texts: Vec<String> = session.paragraphs()[1..3]
        .iter()
        .map(|p| p.text.clone())
        .collect();
    assert_eq!(texts, ["제2항에 있어서", "제4항에 있어서"]);
    assert_eq!(session.paragraphs().len(), before.len(), "문단 수 그대로");
    session.undo().unwrap();
    let undone: Vec<String> = session
        .paragraphs()
        .iter()
        .map(|p| p.text.clone())
        .collect();
    assert_eq!(undone, before, "되돌리기 한 번에 둘 다");
    assert!(
        session
            .replace_texts(&[(ids[0].clone(), "나눔\n안 됨".into())])
            .is_err()
    );
}

/// 서식째 붙여넣기: 넣은 글자는 앞 글자 서식(굵게)을 잇지 않고 런의 서식 그대로 · `\n` 은 문단 나누기 ·
/// 뒤 글자는 제 서식을 지킨다. 복사 HTML 이 그 서식을 그대로 낸다.
#[test]
fn pastes_runs_with_their_own_formats() {
    use hlt_core::CharacterFormat::{Bold, Subscript, Superscript};
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("붙여넣기.HLT");
    hlt_core::save_new_opinion_as_new(&path, hlt_core::WriteOptions::default()).unwrap();
    let mut session = EditorSession::open(&path).unwrap();
    let body = session.paragraphs()[1].id.clone();
    session.replace_text(&body, "앞뒤").unwrap();
    session.toggle_format(&body, 0, 1, Bold).unwrap();
    let runs = vec![
        ("H".to_string(), vec![]),
        ("2".to_string(), vec![Subscript]),
        ("O\nx".to_string(), vec![]),
        ("2".to_string(), vec![Superscript]),
    ];
    session.paste_formatted(&body, 1, &runs).unwrap();
    let ids: Vec<(String, String)> = session
        .paragraphs()
        .iter()
        .map(|p| (p.id.clone(), p.text.clone()))
        .collect();
    assert_eq!(ids[1].1, "앞H2O");
    assert_eq!(ids[2].1, "x2뒤");
    let html = session
        .formatted_html(&[(ids[1].0.clone(), 0, 4), (ids[2].0.clone(), 0, 3)])
        .unwrap();
    assert_eq!(html, "<p><b>앞</b>H<sub>2</sub>O</p><p>x<sup>2</sup>뒤</p>");
}

/// 보정에서 종속항을 손으로 지우기: 【청구항 2】 표제 글 · 본문 글을 지우면 빈 줄 둘이 남는다 — 둘 다 Backspace 로 지워진다
/// (글을 다 지운 표제는 표제 표시만 남아 「표제는 붙일 수 없다」로 거부되던 것).
#[test]
fn an_emptied_claim_heading_can_be_removed() {
    let temp = tempfile::tempdir().unwrap();
    let spec = SYNTHETIC_SPEC.replace(
        "</claims>",
        "<claim num=\"3\"><claim-text>제1항에 있어서, 손잡이를 더 포함하는 장치.</claim-text></claim>\n</claims>",
    );
    let fin = synthetic_fin_with(temp.path(), &spec);
    let mut session = EditorSession::open(&fin).unwrap();
    let id = |s: &EditorSession, i: usize| s.paragraphs()[i].id.clone();
    let texts = |s: &EditorSession| -> Vec<String> {
        s.paragraphs()[6..10]
            .iter()
            .map(|p| p.text.clone())
            .collect()
    };
    assert_eq!(session.paragraphs()[8].text, "【청구항 2】");
    session.replace_text(&id(&session, 9), "").unwrap();
    session.replace_text(&id(&session, 8), "").unwrap();
    session.merge_with_previous(&id(&session, 9)).unwrap();
    session.merge_with_previous(&id(&session, 8)).unwrap();
    assert_eq!(
        texts(&session),
        [
            "【청구항 1】",
            "몸체를 포함하는 장치.",
            "【청구항 3】",
            "제1항에 있어서, 손잡이를 더 포함하는 장치."
        ]
    );

    // 고르기로 지우기: 청구항 1 본문 끝 ~ 빈 표제 뒤 빈 줄 — 빈 표제는 막지 않는다.
    let mut session = EditorSession::open(&fin).unwrap();
    session.replace_text(&id(&session, 9), "").unwrap();
    session.replace_text(&id(&session, 8), "").unwrap();
    let end = session.paragraphs()[7].text.chars().count();
    session
        .delete_range(&id(&session, 7), end, &id(&session, 9), 0)
        .unwrap();
    assert_eq!(
        texts(&session)[..3],
        ["【청구항 1】", "몸체를 포함하는 장치.", "【청구항 3】"]
    );
}

/// 들여쓰기 단추 = 워드 「들여쓰기 늘리기」: 문단 **전체**의 왼쪽 여백이 한 단(800)씩 늘고 줄며(0 에서 멈춤),
/// 첫 줄 들여쓰기는 그대로다. 저장하고 다시 열어도 남고, 쪽 위의 모든 줄이 여백만큼 오른쪽으로 간다.
/// 의견서(원본 틀) · 명세서(내장 틀) 둘 다.
#[test]
fn indent_moves_the_whole_paragraph() {
    let temp = tempfile::tempdir().unwrap();
    let opinion = temp.path().join("의견서.HLT");
    hlt_core::save_new_opinion_as_new(&opinion, hlt_core::WriteOptions::default()).unwrap();
    let fin = synthetic_fin_with(temp.path(), SYNTHETIC_SPEC);
    let long = "가나다라마바사아자차카타파하 ".repeat(12);
    // 문단 줄마다 첫 글자 앞 x(pt).
    let starts = |session: &EditorSession, index: usize| -> Vec<f64> {
        let id = session.paragraphs()[index].id.clone();
        session
            .plan
            .pages
            .iter()
            .flat_map(|page| &page.lines)
            .filter(|line| line.paragraph.as_deref() == Some(id.as_str()))
            .filter_map(|line| line.stops.first().copied())
            .collect()
    };
    for (source, index) in [(opinion, 1), (fin, 7)] {
        let mut session = EditorSession::open(&source).unwrap();
        let body = session.paragraphs()[index].id.clone();
        session.replace_text(&body, &long).unwrap();
        let indent = session.document.paragraphs[index].indent_raw;
        let before = starts(&session, index);
        assert!(before.len() >= 3, "여러 줄 문단: {before:?}");
        for _ in 0..2 {
            session.shift_indent(&[&body], 800).unwrap();
        }
        let after = starts(&session, index);
        // 1600 = 80pt. 첫 줄도 둘째 줄부터도 같은 만큼 민다(첫 줄 들여쓰기는 그대로).
        assert!(
            (after[0] - before[0] - 80.0).abs() < 0.5,
            "{before:?} → {after:?}"
        );
        assert!(
            (after[1] - before[1] - 80.0).abs() < 0.5,
            "{before:?} → {after:?}"
        );
        assert!(after.len() >= before.len(), "좁아진 폭으로 다시 흘린다");
        let out = temp.path().join(format!("두단{index}.HLT"));
        session.save_as(&out).unwrap();
        let saved = EditorSession::open(&out).unwrap();
        let shape = |s: &EditorSession| {
            let id = s.document.paragraphs[index].shape_id.clone().unwrap();
            s.document
                .shapes
                .iter()
                .find(|x| x.id == id)
                .unwrap()
                .clone()
        };
        assert_eq!(shape(&saved).lmargin_raw, 1600, "{}", source.display());
        assert_eq!(saved.document.paragraphs[index].indent_raw, indent);
        assert_eq!(starts(&saved, index)[1], after[1], "다시 열어도 같은 자리");
        for _ in 0..3 {
            session.shift_indent(&[&body], -800).unwrap();
        }
        let back = temp.path().join(format!("영단{index}.HLT"));
        session.save_as(&back).unwrap();
        let saved = EditorSession::open(&back).unwrap();
        assert_eq!(shape(&saved).lmargin_raw, 0, "0 에서 멈춘다");
    }
}

/// 명세서 제출 XML 에는 들여쓰기 칸이 없다. 한 단 넘게 들여쓴 청구항 줄은 넘는 단 수만큼 `<br/>` 뒤에 탭을 둔다
/// (첫 줄 두 단 · 문단 전체 한 단 더 → 탭 하나). 한 단짜리 줄은 그대로.
/// 통특기 2026.11.05 판부터 `tech-problem` 표제는 【해결하려는 과제】다. 굽기는 새 이름, 내보내기는 그 절을 `tech-problem` 으로.
#[test]
fn tech_problem_uses_the_new_heading_and_survives_the_submission_xml() {
    let temp = tempfile::tempdir().unwrap();
    let spec = SYNTHETIC_SPEC.replace(
        "</technical-field>",
        "</technical-field>\n<summary-of-invention><tech-problem><p num=\"0002\">과제 문단이다.</p></tech-problem></summary-of-invention>",
    );
    assert_ne!(spec, SYNTHETIC_SPEC);
    let fin = synthetic_fin_with(temp.path(), &spec);
    let mut session = EditorSession::open(&fin).unwrap();
    let texts: Vec<String> = session
        .paragraphs()
        .iter()
        .map(|p| p.text.clone())
        .collect();
    assert!(
        texts.iter().any(|t| t == "【해결하려는 과제】"),
        "{texts:?}"
    );
    assert!(
        !texts.iter().any(|t| t == "【해결하고자 하는 과제】"),
        "{texts:?}"
    );
    let out = temp.path().join("과제.HLT");
    session.save_as(&out).unwrap();
    let xml = hlt_core::export_kipo_xml_path(&out, &Default::default())
        .unwrap()
        .xml;
    let start = xml.find("<tech-problem>").expect("tech-problem");
    assert!(xml[start..].contains("과제 문단이다."), "{xml}");
    assert!(xml.find("<summary-of-invention>").unwrap() < start, "{xml}");
}

#[test]
fn deep_claim_lines_carry_tabs_into_the_submission_xml() {
    let temp = tempfile::tempdir().unwrap();
    let spec = SYNTHETIC_SPEC.replace(
        "<claim-text>몸체를 포함하는 장치.</claim-text>",
        "<claim-text>장치로서,<br/>몸체; 및<br/>덮개; 및<br/>손잡이를 포함하는 장치.</claim-text>",
    );
    assert_ne!(spec, SYNTHETIC_SPEC);
    let fin = synthetic_fin_with(temp.path(), &spec);
    let mut session = EditorSession::open(&fin).unwrap();
    let id = |session: &EditorSession, head: &str| {
        session
            .paragraphs()
            .iter()
            .find(|p| p.text.starts_with(head))
            .unwrap()
            .id
            .clone()
    };
    let body = id(&session, "몸체");
    session.set_indent(&body, 2000).unwrap();
    let lid = id(&session, "덮개");
    session.shift_indent(&[&lid], 800).unwrap();
    let out = temp.path().join("탭.HLT");
    session.save_as(&out).unwrap();
    let xml = hlt_core::export_kipo_xml_path(&out, &Default::default())
        .unwrap()
        .xml;
    assert!(
        xml.contains("장치로서,<br/>\t몸체; 및<br/>\t덮개; 및<br/>손잡이를"),
        "{xml}"
    );
}

/// 보정서 보기: 최종본(.fin)에서 문단을 고쳐 만든 보정서 XML → 항목 → 보기 HLT 를 다시 열면 그 문단이 보정대상 · 정정 · 새 글로 보인다.
#[test]
fn the_amendment_view_shows_what_the_dta_carries() {
    let temp = tempfile::tempdir().unwrap();
    let fin = synthetic_fin(temp.path());
    let mut session = EditorSession::open(&fin).unwrap();
    let body = session
        .paragraphs()
        .into_iter()
        .find(|p| p.text.starts_with("본 발명은"))
        .unwrap()
        .id;
    session
        .replace_text(&body, "본 발명은 보정한 글이다.")
        .unwrap();
    let after = session.materialize().unwrap();
    let kipo = hlt_core::KipoExportOptions {
        paragraph_numbers: session.paragraph_numbers(),
        ..Default::default()
    };
    let export = hlt_core::export_amendment_from_fin(
        &fin,
        &after,
        "spec_1.dta",
        "2026-11-06",
        &kipo,
        &Default::default(),
    )
    .unwrap();
    let items = hlt_core::amendment_items(&export.xml);
    assert_eq!(items.len(), 1, "{}", export.xml);
    let view = temp.path().join("spec_1_보정서.HLT");
    hlt_core::amendment_hlt_from_items(&items, &view).unwrap();
    let texts: Vec<String> = EditorSession::open(&view)
        .unwrap()
        .paragraphs()
        .into_iter()
        .map(|p| p.text)
        .filter(|text| !text.is_empty())
        .collect();
    assert!(
        texts[0].starts_with("【보정대상항목】 식별번호 ["),
        "{texts:?}"
    );
    assert_eq!(
        texts[1..],
        [
            "【보정방법】 정정",
            "【보정내용】",
            "본 발명은 보정한 글이다."
        ]
    );
}

/// 보정서 상태(통특기 최종본 불러오기 「상태 변경」): 제외하면 기준에서 빠지고(다시 만들면 첫 보정서와 같은 내용 · 쌓이지 않는다) ·
/// 삭제하면 dta 와 xresult 줄이 사라지고 · 다시 제출하면 반영된다.
#[test]
fn excluded_and_deleted_amendments_leave_the_baseline() {
    use hlt_core::AmendmentState::{Deleted, Excluded, Submitted};
    let temp = tempfile::tempdir().unwrap();
    let fin = synthetic_fin(temp.path());
    let amended_text = "본 발명은 보정한 글이다.";
    let body_text = |fin: &std::path::Path| {
        EditorSession::open(fin)
            .unwrap()
            .paragraphs()
            .into_iter()
            .map(|p| p.text)
            .find(|text| text.starts_with("본 발명은"))
            .unwrap()
    };
    let original_text = body_text(&fin);
    let amend = |dta: &str| {
        let mut session = EditorSession::open(&fin).unwrap();
        let body = session
            .paragraphs()
            .into_iter()
            .find(|p| p.text.starts_with("본 발명은"))
            .unwrap()
            .id;
        session.replace_text(&body, amended_text).unwrap();
        let after = session.materialize().unwrap();
        let kipo = hlt_core::KipoExportOptions {
            paragraph_numbers: session.paragraph_numbers(),
            ..Default::default()
        };
        let export = hlt_core::export_amendment_from_fin(
            &fin,
            &after,
            dta,
            "2026-11-06",
            &kipo,
            // 앱처럼 차수를 비워 넘긴다(기본값 003 은 고정 차수).
            &hlt_core::AmendmentOptions {
                dta_version: String::new(),
                ..Default::default()
            },
        )
        .unwrap();
        std::fs::write(&fin, &export.fin).unwrap();
        let version = export.xml.split("dtaVersion=\"").nth(1).unwrap()[..3].to_string();
        (hlt_core::amendment_items(&export.xml), version)
    };
    let set = |states: &[(&str, hlt_core::AmendmentState)]| {
        let states: Vec<(String, hlt_core::AmendmentState)> = states
            .iter()
            .map(|(name, state)| (name.to_string(), *state))
            .collect();
        let bytes = hlt_core::set_fin_amendment_states(&fin, &states).unwrap();
        std::fs::write(&fin, bytes).unwrap();
    };
    let listed = || {
        hlt_core::fin_amendments(&fin)
            .unwrap()
            .into_iter()
            .map(|each| (each.name, each.submitted))
            .collect::<Vec<_>>()
    };

    let first = amend("spec_1.dta");
    assert_eq!(listed(), [("spec_1.dta".to_string(), true)]);
    assert_eq!(body_text(&fin), amended_text);

    set(&[("spec_1.dta", Excluded)]);
    assert_eq!(listed(), [("spec_1.dta".to_string(), false)]);
    assert_eq!(
        body_text(&fin),
        original_text,
        "제외한 보정서는 기준에 안 든다"
    );
    // 제외한 뒤 다시 만들면 첫 보정서와 같은 내용(쌓이면 「변경 없음」이 된다). 차수도 같다 — 통특기는 제외한
    // 보정서를 dtaVersion 에 안 센다(xresult 는 AMD002 · 완료 문구는 「2차」인데 dtaVersion 은 002 · 통특기 실측).
    assert_eq!(first.1, "002");
    assert_eq!(amend("spec_2.dta"), first);

    set(&[("spec_1.dta", Deleted)]);
    assert_eq!(listed(), [("spec_2.dta".to_string(), true)]);
    let names: Vec<String> = zip::ZipArchive::new(std::fs::File::open(&fin).unwrap())
        .unwrap()
        .file_names()
        .map(str::to_string)
        .collect();
    assert!(!names.iter().any(|name| name == "spec_1.dta"), "{names:?}");
    assert_eq!(body_text(&fin), amended_text);

    set(&[("spec_2.dta", Excluded)]);
    assert_eq!(body_text(&fin), original_text);
    set(&[("spec_2.dta", Submitted)]);
    assert_eq!(body_text(&fin), amended_text, "다시 제출하면 반영된다");

    // 다 지우면 [AMENDMENT] 절이 없다 — 보정한 적 없는 최종본과 같은 xresult(통특기 실측).
    set(&[("spec_2.dta", Deleted)]);
    let xresult = |fin: &std::path::Path| {
        use std::io::Read;
        let mut text = String::new();
        zip::ZipArchive::new(std::fs::File::open(fin).unwrap())
            .unwrap()
            .by_name("xresult.inf")
            .unwrap()
            .read_to_string(&mut text)
            .unwrap();
        text
    };
    let fresh = temp.path().join("fresh");
    std::fs::create_dir(&fresh).unwrap();
    assert_eq!(xresult(&fin), xresult(&synthetic_fin(&fresh)));
    assert_eq!(body_text(&fin), original_text);
}

/// 식별항목 입력(통특기 매뉴얼 4.5.3): 도(범위지정)는 표제 + 빈 본문 쌍을 차례로 한 번에(되돌리기 한 번) ·
/// 표준식별항목은 작성지침 차례 자리에(커서와 무관) · 이미 있으면 · 번호 표제면 거부 · 「실시예」 도 번호 표제다.
#[test]
fn inserts_a_figure_range_and_a_standard_heading_where_the_guide_puts_it() {
    let temp = tempfile::tempdir().unwrap();
    let fin = synthetic_fin(temp.path());
    let mut session = EditorSession::open(&fin).unwrap();
    let headings = |session: &EditorSession| -> Vec<String> {
        session
            .paragraphs()
            .iter()
            .map(|p| p.text.trim().to_string())
            .filter(|t| t.starts_with('【'))
            .collect()
    };
    let start = headings(&session);
    let last = session.paragraphs().last().unwrap().id.clone();
    let body = session
        .insert_items(&last, false, "도", &["3".into(), "4".into()])
        .unwrap();
    let after = headings(&session);
    assert_eq!(&after[after.len() - 2..], ["【도 3】", "【도 4】"]);
    let paragraphs = session.paragraphs();
    let at = paragraphs.iter().position(|p| p.id == body).unwrap();
    assert_eq!(paragraphs[at - 1].text, "【도 3】", "커서는 첫 빈 본문");
    session.undo().unwrap();
    assert_eq!(headings(&session), start, "되돌리기 한 번에 둘 다");

    // 커서가 어디든 【산업상 이용가능성】은 【청구범위】 앞(그보다 뒤 차례인 첫 표제).
    session
        .insert_standard_heading("산업상 이용가능성")
        .unwrap();
    let after = headings(&session);
    let at = after
        .iter()
        .position(|h| h == "【산업상 이용가능성】")
        .unwrap();
    assert_eq!(after[at + 1], "【청구범위】");
    assert!(
        session
            .insert_standard_heading("산업상 이용가능성")
            .is_err(),
        "이미 있다"
    );
    assert!(session.insert_standard_heading("도").is_err(), "번호 표제");
    assert!(
        session.insert_standard_heading("그림").is_err(),
        "모르는 표제"
    );
    let codes: Vec<_> = session
        .submission_checks()
        .into_iter()
        .filter_map(|issue| issue.code)
        .filter(|code| matches!(*code, "E-244" | "E-201" | "E-249"))
        .collect();
    assert!(codes.is_empty(), "넣은 자리가 작성지침 차례다: {codes:?}");
    let first = session.paragraphs()[3].id.clone();
    session.insert_item(&first, false, "실시예", "1").unwrap();
}

/// 대비표(최종본 길)가 만드는 `word/document.xml` 을 고정한다 — 기준 고르기를 일반화해도 이 길의 산출은 그대로여야 한다.
fn comparison_table_document_xml(rows: &[hlt_core::AmendRow]) -> String {
    use std::io::Read;
    let bytes = hlt_core::comparison_table_docx("보정 전후 대비표 — 시험", rows).unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut xml = String::new();
    zip.by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut xml)
        .unwrap();
    xml
}

#[test]
fn the_final_version_comparison_table_stays_byte_identical() {
    let temp = tempfile::tempdir().unwrap();
    let fin = synthetic_fin(temp.path());
    let mut session = EditorSession::open(&fin).unwrap();
    let first = session
        .paragraphs()
        .into_iter()
        .find(|p| p.text.contains("시험 장치에 관한"))
        .unwrap();
    session
        .replace_text(&first.id, "본 발명은 검사 장치에 관한 것이다.")
        .unwrap();
    let rows = session.amendment_table().unwrap();
    let xml = comparison_table_document_xml(&rows);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(
        xml,
        include_str!("fixtures/comparison_table_final.xml").trim_end()
    );
}

#[test]
fn a_table_against_a_chosen_file_marks_the_deleted_and_inserted_text() {
    let temp = tempfile::tempdir().unwrap();
    let fin = synthetic_fin(temp.path());
    let mut session = EditorSession::open(&fin).unwrap();
    // 고른 파일이 없으면 표도 없다 · 기준 「연 뒤 고친 것」은 최종본 길과 같다.
    assert_eq!(session.amendment_table_against("file"), None);
    session.compare_with(&fin).unwrap();
    assert_eq!(session.amendment_table_against("file").unwrap(), vec![]);
    let first = session
        .paragraphs()
        .into_iter()
        .find(|p| p.text.contains("시험 장치에 관한"))
        .unwrap();
    session
        .replace_text(&first.id, "본 발명은 검사 장치에 관한 것이다.")
        .unwrap();
    let rows = session.amendment_table_against("file").unwrap();
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows, session.amendment_table().unwrap());
    let xml = comparison_table_document_xml(&rows);
    assert!(xml.contains("<w:strike/></w:rPr><w:t xml:space=\"preserve\">시험</w:t>"));
    assert!(xml.contains("<w:u w:val=\"single\"/></w:rPr><w:t xml:space=\"preserve\">검사</w:t>"));
    // 「연 뒤 고친 것」 · 「원출원」 도 같은 길로 표가 난다.
    assert_eq!(session.amendment_table_against("opened").unwrap(), rows);
    assert!(session.amendment_table_against("original").is_some());
}

#[test]
fn a_table_against_the_opened_state_needs_a_final_version() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("명세서.HLT");
    hlt_core::save_new_specification(&path, hlt_core::SpecKind::Patent, Default::default())
        .unwrap();
    let mut session = EditorSession::open(&path).unwrap();
    assert_eq!(session.amendment_table_against("opened"), None);
    assert_eq!(session.amendment_table_against("original"), None);
}

/// 최종본에서 연 세션을 고친 대로 보정서로.
fn amend_final(
    fin: &std::path::Path,
    session: &mut EditorSession,
) -> Result<hlt_core::FinAmendmentExport, hlt_core::CoreError> {
    let after = session.materialize().unwrap();
    let kipo = hlt_core::KipoExportOptions {
        paragraph_numbers: session.paragraph_numbers(),
        ..Default::default()
    };
    hlt_core::export_amendment_from_fin(
        fin,
        &after,
        "spec_1.dta",
        "2026-12-23",
        &kipo,
        &Default::default(),
    )
}

/// 보정서에 실린 것: 「청구항 1 정정」.
fn amended_items(export: &hlt_core::FinAmendmentExport) -> Vec<String> {
    hlt_core::amendment_items(&export.xml)
        .into_iter()
        .map(|item| format!("{} {}", item.target, item.method))
        .collect()
}

fn replace_starting(session: &mut EditorSession, head: &str, text: &str) {
    let id = session
        .paragraphs()
        .into_iter()
        .find(|p| p.text.starts_with(head))
        .unwrap_or_else(|| panic!("{head}"))
        .id;
    session.replace_text(&id, text).unwrap();
}

/// 합성 명세서의 【기술분야】 뒤에 `more` 를 넣은 최종본.
fn final_with(dir: &std::path::Path, more: &str) -> std::path::PathBuf {
    let spec = SYNTHETIC_SPEC.replace("</technical-field>", &format!("</technical-field>\n{more}"));
    assert_ne!(spec, SYNTHETIC_SPEC);
    synthetic_fin_with(dir, &spec)
}

/// 【발명의 내용】 바로 아래(소제목 앞) 문단도 열린다 — 소제목이 하나라도 있으면 빠져서, 청구항만 고친 보정서가
/// 그 문단을 지웠다(`p D 0002`).
#[test]
fn a_paragraph_right_under_the_summary_heading_is_opened() {
    let temp = tempfile::tempdir().unwrap();
    let fin = final_with(
        temp.path(),
        "<summary-of-invention><p num=\"0002\">바로 아래 글이다.</p>\n<tech-problem><p num=\"0003\">과제 글이다.</p></tech-problem></summary-of-invention>",
    );
    let mut session = EditorSession::open(&fin).unwrap();
    let paragraphs = session.paragraphs();
    let at = paragraphs
        .iter()
        .position(|p| p.text.trim() == "【발명의 내용】")
        .unwrap();
    assert_eq!(paragraphs[at + 1].text, "바로 아래 글이다.");
    assert_eq!(paragraphs[at + 1].number.as_deref(), Some("0002"));
    assert_eq!(paragraphs[at + 2].text.trim(), "【해결하려는 과제】");
    replace_starting(&mut session, "몸체를", "몸체와 바닥을 포함하는 장치.");
    let export = amend_final(&fin, &mut session).unwrap();
    assert_eq!(amended_items(&export), ["청구항 1 정정"]);
}

/// 그림으로 넣은 표(`<tables><img/></tables>`)는 【표 N】 아래 그림으로 열리고 다음 문단을 표의 꼬리로 삼키지 않는다.
#[test]
fn a_picture_table_opens_as_a_picture() {
    let temp = tempfile::tempdir().unwrap();
    let fin = final_with(
        temp.path(),
        "<background-art><p num=\"0002\"><tables num=\"1\"><img id=\"i0009\" he=\"60\" wi=\"80\" file=\"pat00001.jpg\" img-format=\"jpg\"/></tables></p>\n<p num=\"0003\">표 다음 글이다.</p></background-art>",
    );
    let session = EditorSession::open(&fin).unwrap();
    let paragraphs = session.paragraphs();
    let at = paragraphs
        .iter()
        .position(|p| p.text.trim() == "【표 1】")
        .unwrap();
    assert!(paragraphs[at + 1].has_objects, "그림 문단");
    assert_eq!(paragraphs[at + 1].number.as_deref(), Some("0002"));
    assert_eq!(paragraphs[at + 2].text, "표 다음 글이다.");
    assert_eq!(paragraphs[at + 2].number.as_deref(), Some("0003"));
    assert_eq!(session.document.images.len(), 3);
}

/// 보정서 안전망: 서안이 그대로 읽지 못한 곳(모르는 절 · 그림으로 넣은 표 · 그림이 여럿인 도면)이 든 최종본에서 다른 곳만
/// 고치면 고친 것만 담는다 — 못 읽은 곳을 지우는 항목(`p D 0002`)은 나가지 않는다.
#[test]
fn an_amendment_never_deletes_what_the_app_failed_to_read() {
    let picture =
        "<img id=\"i0009\" he=\"60\" wi=\"80\" file=\"pat00001.jpg\" img-format=\"jpg\"/>";
    let after_field = |more: &str| {
        SYNTHETIC_SPEC.replace("</technical-field>", &format!("</technical-field>\n{more}"))
    };
    let specs = [
        after_field(
            "<some-new-section><p num=\"0002\">서안이 모르는 절이다.</p></some-new-section>",
        ),
        after_field(&format!(
            "<background-art><p num=\"0002\"><tables num=\"1\">{picture}</tables></p></background-art>"
        )),
        SYNTHETIC_SPEC.replace(
            "</figure>\n<figure num=\"2\">",
            &format!("{picture}</figure>\n<figure num=\"2\">"),
        ),
        SYNTHETIC_SPEC.replace("시험 장치{TEST", "시험<sub>2</sub> 장치{TEST"),
    ];
    for (index, spec) in specs.iter().enumerate() {
        assert_ne!(spec, SYNTHETIC_SPEC, "{index}");
        let temp = tempfile::tempdir().unwrap();
        let fin = synthetic_fin_with(temp.path(), spec);
        let mut session = EditorSession::open(&fin).unwrap();
        let error = amend_final(&fin, &mut session).unwrap_err();
        assert_eq!(
            error.details["reason"], "amendment_empty",
            "{index} {error:?}"
        );
        replace_starting(&mut session, "몸체를", "몸체와 바닥을 포함하는 장치.");
        let export =
            amend_final(&fin, &mut session).unwrap_or_else(|error| panic!("{index} {error:?}"));
        assert_eq!(amended_items(&export), ["청구항 1 정정"], "{index}");
    }

    // 못 읽은 곳을 고치면 거절한다: 그림으로 넣은 표의 그림을 바꾸거나 표를 지운 것이 말없이 빠지지 않는다.
    let temp = tempfile::tempdir().unwrap();
    let fin = synthetic_fin_with(temp.path(), &specs[1]);
    let refused = |place: &str, edit: &dyn Fn(&mut EditorSession, &str)| {
        let mut session = EditorSession::open(&fin).unwrap();
        let paragraphs = session.paragraphs();
        let at = paragraphs
            .iter()
            .position(|p| p.text.trim() == "【표 1】")
            .unwrap();
        edit(&mut session, &paragraphs[at + 1].id);
        let error = amend_final(&fin, &mut session).unwrap_err();
        assert_eq!(error.details["where"], place, "{error:?}");
        assert_eq!(error.details["reason"], "amendment_unread", "{error:?}");
    };
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(400, 300, image::Rgb([9, 9, 9]))
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    refused("【표 1】", &|session, _| {
        let image = session.document.images[0].id.clone();
        session.replace_picture(&image, png.get_ref()).unwrap();
    });
    refused("【표 1】", &|session, picture| {
        session.replace_text(picture, "").unwrap();
    });
    refused("【0002】", &|session, _| {
        session.remove_items("표", &["1".into()]).unwrap();
    });

    // 그림이 여럿인 도면의 첫 그림만 바꾼 것도 마찬가지다(마지막 그림만 견주면 안 보인다).
    let temp = tempfile::tempdir().unwrap();
    let fin = synthetic_fin_with(temp.path(), &specs[2]);
    let mut session = EditorSession::open(&fin).unwrap();
    let image = session.document.images[0].id.clone();
    session.replace_picture(&image, png.get_ref()).unwrap();
    replace_starting(&mut session, "몸체를", "몸체와 바닥을 포함하는 장치.");
    let error = amend_final(&fin, &mut session).unwrap_err();
    assert_eq!(error.details["where"], "도 1", "{error:?}");
}

/// 손대지 않은 것은 보정서에 실리지 않는다: 바로 뒤에 표제가 오는 표(빈 꼬리 줄이 새 문단으로) · 빈 청구항(`<br/>` 하나) ·
/// 서열목록 첨부 줄(열 때 읽지 않는다). 사용자가 지운 문단은 그대로 `D`.
#[test]
fn untouched_elements_do_not_ride_in_the_amendment() {
    let temp = tempfile::tempdir().unwrap();
    // 표로 끝나는 절: 서안이 낸 최종본을 다시 연다.
    let fin = synthetic_fin(temp.path());
    let mut session = EditorSession::open(&fin).unwrap();
    let body = session
        .paragraphs()
        .into_iter()
        .find(|p| p.text.starts_with("본 발명은"))
        .unwrap()
        .id;
    session.insert_table(&body, 2, 2).unwrap();
    let hlt = temp.path().join("표.HLT");
    session.save_as(&hlt).unwrap();
    let export = hlt_core::export_fin_path(
        &hlt,
        &Default::default(),
        &hlt_core::FinExportOptions {
            hlz_name: "spec.hlz".into(),
            app_date: "2026-10-22".into(),
            app_time: "1761100000".into(),
            image_time: String::new(),
            amendments: Vec::new(),
        },
    )
    .unwrap();
    let with_table = temp.path().join("표.fin");
    std::fs::write(&with_table, export.fin).unwrap();
    // 통특기 최종본의 표: 뒤에 글이 없으면 빈 꼬리 문단도 없다.
    let bare_table = {
        let dir = temp.path().join("꼬리 없는 표");
        std::fs::create_dir(&dir).unwrap();
        final_with(
            &dir,
            concat!(
                "<description-of-embodiments><p num=\"0002\"><tables num=\"1\"><table><tgroup cols=\"1\">",
                "<colspec colnum=\"1\" align=\"justify\" colname=\"col1\" colwidth=\"5000\"/>",
                "<tbody><row><entry align=\"justify\" colname=\"col1\">값</entry></row></tbody>",
                "</tgroup></table></tables></p></description-of-embodiments>"
            ),
        )
    };
    let blank_claim = {
        let spec = SYNTHETIC_SPEC.replace("제1항에 있어서, 덮개를 더 포함하는 장치.", "<br/>");
        let dir = temp.path().join("빈 청구항");
        std::fs::create_dir(&dir).unwrap();
        synthetic_fin_with(&dir, &spec)
    };
    let listing = {
        let dir = temp.path().join("서열목록");
        std::fs::create_dir(&dir).unwrap();
        final_with(
            &dir,
            "<sequence-list-doc><sequence-list file=\"seq.xml\" seq-file-type=\"ST.26\">\n<p num=\"0002\">서열목록 첨부</p>\n</sequence-list></sequence-list-doc>",
        )
    };
    for fin in [&with_table, &bare_table, &blank_claim, &listing] {
        let mut session = EditorSession::open(fin).unwrap();
        let error = amend_final(fin, &mut session).unwrap_err();
        assert_eq!(error.details["reason"], "amendment_empty", "{fin:?}");
        replace_starting(&mut session, "몸체를", "몸체와 바닥을 포함하는 장치.");
        let export = amend_final(fin, &mut session).unwrap();
        assert_eq!(amended_items(&export), ["청구항 1 정정"], "{fin:?}");
    }

    // 【부호의 설명】 이 번호 문단 여럿인 최종본(서안이 전에 낸 것 — 제자리가 없는 표제의 글이 붙었다): 고친 번호만 실린다.
    let fin = final_with(
        temp.path(),
        "<reference-signs-list><p num=\"0002\">10: 몸체<br/>20: 덮개</p>\n<p num=\"0003\">앞 항목에 붙은 글이다.</p></reference-signs-list>",
    );
    let mut session = EditorSession::open(&fin).unwrap();
    let error = amend_final(&fin, &mut session).unwrap_err();
    assert_eq!(error.details["reason"], "amendment_empty");
    replace_starting(&mut session, "20: 덮개", "20: 뚜껑");
    let export = amend_final(&fin, &mut session).unwrap();
    assert_eq!(amended_items(&export), ["식별번호 [0002] 정정"]);
    assert!(
        export.xml.contains("10: 몸체<br/>\n20: 뚜껑</p>"),
        "{}",
        export.xml
    );

    let fin = final_with(
        temp.path(),
        "<background-art><p num=\"0002\">남는 글이다.</p>\n<p num=\"0003\">지울 글이다.</p></background-art>",
    );
    let mut session = EditorSession::open(&fin).unwrap();
    let paragraphs = session.paragraphs();
    let at = paragraphs
        .iter()
        .position(|p| p.text == "남는 글이다.")
        .unwrap();
    let end = "남는 글이다.".chars().count();
    session
        .delete_range(&paragraphs[at].id, end, &paragraphs[at + 1].id, end)
        .unwrap();
    let export = amend_final(&fin, &mut session).unwrap();
    assert_eq!(amended_items(&export), ["식별번호 [0003] 삭제"]);
}

/// 적는 꼴만 다른 최종본(글자 참조 · 칸 앞뒤 공백 · 빈 표 제목 · 청구항의 `<chemistry>` 감싸기)은 서안이 제대로 읽은 것이다 —
/// 못 읽었다며 그 출원의 보정서를 모두 막지 않고, 고친 것만 싣는다.
#[test]
fn a_final_written_in_another_notation_can_be_amended() {
    let table = |title: &str, cell: &str| {
        format!(
            concat!(
                "<description-of-embodiments><p num=\"0002\"><tables num=\"1\"><table>{}<tgroup cols=\"1\">",
                "<colspec colnum=\"1\" align=\"justify\" colname=\"col1\" colwidth=\"5000\"/>",
                "<tbody><row><entry align=\"justify\" colname=\"col1\">{}</entry></row></tbody>",
                "</tgroup></table></tables></p>\n<p num=\"0003\">표 다음 글이다.</p></description-of-embodiments>"
            ),
            title, cell
        )
    };
    let picture =
        "<img id=\"i0009\" he=\"60\" wi=\"80\" file=\"pat00001.jpg\" img-format=\"jpg\"/>";
    let after_field = |more: &str| {
        SYNTHETIC_SPEC.replace("</technical-field>", &format!("</technical-field>\n{more}"))
    };
    let specs = [
        after_field(
            "<background-art><p num=\"0002\">&apos;작은&apos; &#34;큰&#34; 25&#8451; a &lt; b &amp; c</p></background-art>",
        ),
        after_field(&table("", " 값 ")),
        after_field(&table("", "<b> 값</b> ")),
        after_field(&table("<title></title>", "값")),
        SYNTHETIC_SPEC.replace(
            "제1항에 있어서, 덮개를 더 포함하는 장치.",
            &format!("화학식 1의 화합물:<br/>\n<chemistry num=\"1\">{picture}</chemistry>"),
        ),
    ];
    for (index, spec) in specs.iter().enumerate() {
        assert_ne!(spec, SYNTHETIC_SPEC);
        let temp = tempfile::tempdir().unwrap();
        let fin = synthetic_fin_with(temp.path(), spec);
        let mut session = EditorSession::open(&fin).unwrap();
        let error = amend_final(&fin, &mut session).unwrap_err();
        assert_eq!(error.details["reason"], "amendment_empty", "{index}");
        replace_starting(&mut session, "몸체를", "몸체와 바닥을 포함하는 장치.");
        let export = amend_final(&fin, &mut session).unwrap();
        assert_eq!(amended_items(&export), ["청구항 1 정정"], "{index}");
    }

    // 글자가 정말 다르면 그대로 못 읽은 것이다: 칸 안의 줄 바꿈은 서안이 싣지 못한다. 다른 곳을 고친 보정서는 나가고,
    // 그 표의 문단을 고치면 줄 바꿈까지 없애게 되니 번호를 대며 거절한다.
    let temp = tempfile::tempdir().unwrap();
    let fin = synthetic_fin_with(temp.path(), &after_field(&table("", "값<br/>둘째")));
    let mut session = EditorSession::open(&fin).unwrap();
    replace_starting(&mut session, "몸체를", "몸체와 바닥을 포함하는 장치.");
    let export = amend_final(&fin, &mut session).unwrap();
    assert_eq!(amended_items(&export), ["청구항 1 정정"]);
    let cell = session.document.cells[0].id.clone();
    session.replace_cell_text(&cell, "고친 값").unwrap();
    let error = amend_final(&fin, &mut session).unwrap_err();
    assert_eq!(error.details["reason"], "amendment_unread");
    assert_eq!(error.details["where"], "【0002】");
}

/// 최종본의 빈 줄은 자리가 있다: 두 표 사이의 빈 번호 문단은 앞 표의 꼬리로 남고(뒤 표의 표제가 그 자리에 앉으면 번호가
/// 하나씩 밀린다), 번호 문단의 첫 빈 줄(`<br/>글`)도 남는다.
#[test]
fn blank_lines_of_a_final_keep_their_place() {
    let temp = tempfile::tempdir().unwrap();
    let table = |number: u32| {
        format!(
            concat!(
                "<tables num=\"{}\"><table><tgroup cols=\"1\">",
                "<colspec colnum=\"1\" align=\"justify\" colname=\"col1\" colwidth=\"5000\"/>",
                "<tbody><row><entry align=\"justify\" colname=\"col1\">값</entry></row></tbody>",
                "</tgroup></table></tables>"
            ),
            number
        )
    };
    let fin = final_with(
        temp.path(),
        &format!(
            "<description-of-embodiments><p num=\"0002\">{}</p>\n<p num=\"0003\"></p>\n<p num=\"0004\">{}</p>\n<p num=\"0005\">표 다음 글이다.</p>\n<p num=\"0006\"><br/>둘째 줄이다.</p></description-of-embodiments>",
            table(1),
            table(2)
        ),
    );
    let mut session = EditorSession::open(&fin).unwrap();
    let headings: Vec<_> = session
        .paragraphs()
        .into_iter()
        .filter(|p| p.text.trim().starts_with("【표 "))
        .map(|p| p.text.trim().to_string())
        .collect();
    assert_eq!(headings, ["【표 1】", "【표 2】"]);
    replace_starting(&mut session, "둘째 줄이다.", "둘째 줄을 고친다.");
    let export = amend_final(&fin, &mut session).unwrap();
    assert_eq!(amended_items(&export), ["식별번호 [0006] 정정"]);
    assert!(
        export
            .xml
            .contains("<p num=\"0006\"><br/>둘째 줄을 고친다.</p>"),
        "{}",
        export.xml
    );
}

/// 제목 없는 표 둘이 바로 이어진 최종본: 앞 표 문단은 뒤 표의 표제(【표 2】)를 꼬리로 들지만 표제가 아니라 제 번호의 표다 —
/// 건너뛰면 【표 1】 이 뒤 표의 번호를 가져가 보정서를 만들 수 없다.
#[test]
fn adjacent_tables_keep_their_own_numbers() {
    let temp = tempfile::tempdir().unwrap();
    let table = |number: u32| {
        format!(
            concat!(
                "<p num=\"{:04}\"><tables num=\"{}\"><table><tgroup cols=\"1\">",
                "<colspec colnum=\"1\" align=\"justify\" colname=\"col1\" colwidth=\"5000\"/>",
                "<tbody><row><entry align=\"justify\" colname=\"col1\">값</entry></row></tbody>",
                "</tgroup></table></tables></p>\n"
            ),
            number + 1,
            number
        )
    };
    let fin = final_with(
        temp.path(),
        &format!(
            "<description-of-embodiments>{}{}</description-of-embodiments><reference-signs-list><p num=\"0004\">10: 몸체</p></reference-signs-list>",
            table(1),
            table(2)
        ),
    );
    let mut session = EditorSession::open(&fin).unwrap();
    replace_starting(&mut session, "몸체를", "몸체와 바닥을 포함하는 장치.");
    let export = amend_final(&fin, &mut session).unwrap();
    assert_eq!(amended_items(&export), ["청구항 1 정정"]);

    // 저장한 HLT 를 다시 열어 고쳐도 표제가 뒤 절의 번호를 가져가지 않는다.
    for name in ["하나.HLT", "둘.HLT"] {
        let path = temp.path().join(name);
        session.save_as(&path).unwrap();
        session = EditorSession::open(&path).unwrap();
        let number = |text: &str| {
            let paragraphs = session.paragraphs();
            let found = paragraphs.iter().find(|p| p.text.trim() == text);
            found.unwrap().number.clone()
        };
        assert_eq!(number("【표 1】").as_deref(), Some("0002"), "{name}");
        assert_eq!(number("10: 몸체").as_deref(), Some("0004"), "{name}");
        replace_starting(&mut session, "본 발명은", "본 발명은 장치에 관한 것이다.");
    }
}

/// 최종본이 번호를 매긴 【실시예 1】 은 표제가 아니라 그 번호의 글이다 — 표제로 읽으면 고치지 않아도 보정서가 지운다.
#[test]
fn a_numbered_bracket_paragraph_is_text() {
    let temp = tempfile::tempdir().unwrap();
    let fin = final_with(
        temp.path(),
        "<description-of-embodiments><p num=\"0002\">실시 글이다.</p>\n<p num=\"0003\">【실시예 1】</p>\n<p num=\"0004\">실시예 글이다.</p></description-of-embodiments>",
    );
    let mut session = EditorSession::open(&fin).unwrap();
    replace_starting(&mut session, "실시예 글이다.", "실시예 글을 고친다.");
    let export = amend_final(&fin, &mut session).unwrap();
    assert_eq!(amended_items(&export), ["식별번호 [0004] 정정"]);
    replace_starting(&mut session, "【실시예 1】", "【실시예 1A】");
    let export = amend_final(&fin, &mut session).unwrap();
    assert_eq!(
        amended_items(&export),
        ["식별번호 [0003] 정정", "식별번호 [0004] 정정"]
    );
    assert!(
        export.xml.contains("<p num=\"0003\">【실시예 1A】</p>"),
        "{}",
        export.xml
    );
}

/// 【부호의 설명】 · 【도면의 간단한 설명】 표제 바로 아래에 새로 쓴 줄(번호가 없다)은 그 번호 문단 맨 앞 줄로 실린다 —
/// 따로 내면 뒤 문단과 번호가 겹쳐 새 줄이 말없이 사라진다.
#[test]
fn a_new_line_right_under_the_reference_signs_heading_rides_in_the_amendment() {
    for (element, heading) in [
        ("reference-signs-list", "【부호의 설명】"),
        ("description-of-drawings", "【도면의 간단한 설명】"),
    ] {
        let temp = tempfile::tempdir().unwrap();
        let fin = final_with(
            temp.path(),
            &format!(
                "<{element}><p num=\"0002\">첫 줄<br/>둘째 줄</p>\n<p num=\"0003\">셋째 줄</p></{element}>"
            ),
        );
        let mut session = EditorSession::open(&fin).unwrap();
        replace_starting(&mut session, heading, &format!("{heading}\n새 줄"));
        let export = amend_final(&fin, &mut session).unwrap();
        assert_eq!(amended_items(&export), ["식별번호 [0002] 정정"]);
        assert!(
            export
                .xml
                .contains("<p num=\"0002\">새 줄<br/>\n첫 줄<br/>\n둘째 줄</p>"),
            "{}",
            export.xml
        );
    }
}

/// 보정하면서 넣은 것은 번호가 없어 뒤 문단의 번호와 겹친다: 글 · 그림 · 문헌은 앞(없으면 뒤) 번호 문단에 이어 싣고,
/// 이을 수 없는 표 · 식과 같은 도면의 둘째 그림은 거절한다 — 어느 것도 말없이 빠지지 않는다.
#[test]
fn what_an_amendment_adds_is_carried_or_refused() {
    let temp = tempfile::tempdir().unwrap();
    let fin = final_with(
        temp.path(),
        concat!(
            "<background-art><p num=\"0002\">배경 글이다.</p></background-art>",
            "<citation-list><patent-literature><p num=\"0003\"><patcit num=\"0001\"><text>KR 10-2099-0000001 A</text></patcit></p></patent-literature></citation-list>",
            "<description-of-embodiments><p num=\"0004\">실시 글이다.</p></description-of-embodiments>",
            "<reference-signs-list><p num=\"0005\">10: 몸체</p></reference-signs-list>"
        ),
    );
    let mut png = Vec::new();
    image::RgbImage::from_pixel(40, 20, image::Rgb([90, 90, 90]))
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    let id = |session: &EditorSession, text: &str| {
        let paragraphs = session.paragraphs();
        let found = paragraphs.iter().find(|p| p.text.trim() == text);
        found.unwrap_or_else(|| panic!("{text}")).id.clone()
    };
    let amend = |edit: &dyn Fn(&mut EditorSession)| {
        let mut session = EditorSession::open(&fin).unwrap();
        edit(&mut session);
        amend_final(&fin, &mut session)
    };

    let heading = "【발명을 실시하기 위한 구체적인 내용】";
    let export = amend(&|session| {
        replace_starting(session, heading, &format!("{heading}\n새 글이다."));
    })
    .unwrap();
    assert_eq!(amended_items(&export), ["식별번호 [0004] 정정"]);
    assert!(
        export
            .xml
            .contains("<p num=\"0004\">새 글이다.<br/>실시 글이다.</p>")
    );

    let export = amend(&|session| {
        let after = id(session, "배경 글이다.");
        session.insert_picture(&after, &png).unwrap();
    })
    .unwrap();
    assert_eq!(amended_items(&export), ["식별번호 [0002] 정정"]);
    assert!(
        export
            .xml
            .contains("<p num=\"0002\">배경 글이다.<br/><img "),
        "{}",
        export.xml
    );

    let cited = "(특허문헌 1) KR 10-2099-0000001 A";
    let export = amend(&|session| {
        let text = format!("{cited}\n(특허문헌 2) KR 10-2099-0000002 A");
        replace_starting(session, cited, &text);
    })
    .unwrap();
    assert_eq!(amended_items(&export), ["식별번호 [0003] 정정"]);
    assert_eq!(
        export.xml.matches("<patcit num=").count(),
        2,
        "{}",
        export.xml
    );

    let refused: [(&str, &dyn Fn(&mut EditorSession)); 3] = [
        ("【0003】", &|session| {
            let after = id(session, "배경 글이다.");
            session.insert_table(&after, 2, 2).unwrap();
        }),
        ("【0005】", &|session| {
            let at = id(session, "실시 글이다.");
            session.insert_item(&at, false, "표", "1").unwrap();
            let after = id(session, "【표 1】");
            session.insert_table(&after, 2, 2).unwrap();
        }),
        ("도 1", &|session| {
            let after = id(session, "【도 1】");
            session.insert_picture(&after, &png).unwrap();
        }),
    ];
    for (place, edit) in refused {
        let error = amend(edit).unwrap_err();
        assert_eq!(error.details["reason"], "amendment_repeated_number");
        assert_eq!(error.details["where"], place);
    }
}

/// 보정하면서 넣은 【표 N】 표제가 저장본에서 뒤 절 문단의 식별번호를 가져가지 않는다.
#[test]
fn an_inserted_table_heading_leaves_the_following_numbers_alone() {
    let temp = tempfile::tempdir().unwrap();
    let fin = final_with(
        temp.path(),
        "<background-art><p num=\"0002\">배경 글이다.</p></background-art><reference-signs-list><p num=\"0003\">10: 몸체</p></reference-signs-list>",
    );
    let mut session = EditorSession::open(&fin).unwrap();
    let paragraphs = session.paragraphs();
    let at = paragraphs
        .iter()
        .find(|p| p.text == "배경 글이다.")
        .unwrap();
    session.insert_item(&at.id, false, "표", "1").unwrap();
    let saved = temp.path().join("저장본.HLT");
    session.save_as(&saved).unwrap();
    let number = |text: &str| {
        let paragraphs = EditorSession::open(&saved).unwrap().paragraphs();
        let found = paragraphs.into_iter().find(|p| p.text.trim() == text);
        found.unwrap().number
    };
    assert_eq!(number("10: 몸체").as_deref(), Some("0003"));
    assert_eq!(number("【표 1】"), None);
}

/// 도면 · 청구항의 내용을 다 지워 표제만 남아도 보정 표시가 멈추지 않는다.
#[test]
fn an_emptied_figure_is_marked_as_changed() {
    let temp = tempfile::tempdir().unwrap();
    let fin = synthetic_fin(temp.path());
    let mut session = EditorSession::open(&fin).unwrap();
    let paragraphs = session.paragraphs();
    let at = paragraphs
        .iter()
        .find(|p| p.text.trim() == "【도 1】")
        .unwrap();
    // 표제 바로 뒤에 넣은 【도 1a】 가 그림을 가져가 【도 1】 은 비었다.
    session.insert_item(&at.id, false, "도", "1a").unwrap();
    let marks = session.amendment_marks().unwrap();
    assert_eq!(marks.changed, ["도 1"]);
}

/// 대표도는 보정서에 담기지 않는다 — 다른 고침과 함께면 `not_included` 로 알리고, 대표도만 바꿨으면 「변경 없음」이 아니라
/// 담기지 않는다고 거절한다.
#[test]
fn a_changed_representative_figure_is_reported() {
    let temp = tempfile::tempdir().unwrap();
    let fin = synthetic_fin(temp.path());
    let mut session = EditorSession::open(&fin).unwrap();
    replace_starting(&mut session, "몸체를", "몸체와 바닥을 포함하는 장치.");
    let export = amend_final(&fin, &mut session).unwrap();
    assert!(export.not_included.is_empty(), "{:?}", export.not_included);

    let mut session = EditorSession::open(&fin).unwrap();
    replace_starting(&mut session, "도 1", "도 2");
    let error = amend_final(&fin, &mut session).unwrap_err();
    assert_eq!(error.details["reason"], "amendment_not_included");
    assert_eq!(error.details["where"], "대표도");
    replace_starting(&mut session, "몸체를", "몸체와 바닥을 포함하는 장치.");
    let export = amend_final(&fin, &mut session).unwrap();
    assert_eq!(export.not_included, ["대표도"]);
    assert_eq!(amended_items(&export), ["청구항 1 정정"]);
}

/// 새로 붙인 서열목록도 보정서에 담기지 않는다 — 말없이 빠뜨리지 않고 `not_included` 로 알린다.
#[test]
fn a_newly_attached_sequence_listing_is_reported() {
    let temp = tempfile::tempdir().unwrap();
    let fin = final_with(
        temp.path(),
        "<description-of-embodiments><p num=\"0002\">실시 글이다.</p></description-of-embodiments>",
    );
    let listing = temp.path().join("seq.xml");
    std::fs::write(
        &listing,
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<ST26SequenceListing dtdVersion=\"V1_3\" fileName=\"seq.xml\"><SequenceTotalQuantity>1</SequenceTotalQuantity></ST26SequenceListing>\n",
    )
    .unwrap();
    let mut session = EditorSession::open(&fin).unwrap();
    session.insert_sequence_listing(&listing).unwrap();
    let error = amend_final(&fin, &mut session).unwrap_err();
    assert_eq!(error.details["reason"], "amendment_not_included");
    assert_eq!(error.details["where"], "서열목록");
    replace_starting(&mut session, "몸체를", "몸체와 바닥을 포함하는 장치.");
    let export = amend_final(&fin, &mut session).unwrap();
    assert_eq!(export.not_included, ["서열목록"]);
    assert_eq!(amended_items(&export), ["청구항 1 정정"]);
}

/// 새로 쓴 【실시예 N】 줄은 제출파일에 제자리가 없어 글자가 빠진다 — 보정서에 안 담긴 것으로 알린다.
#[test]
fn a_new_example_heading_is_reported() {
    let temp = tempfile::tempdir().unwrap();
    let fin = final_with(
        temp.path(),
        "<description-of-embodiments><p num=\"0002\">실시 글이다.</p></description-of-embodiments>",
    );
    let mut session = EditorSession::open(&fin).unwrap();
    replace_starting(
        &mut session,
        "실시 글",
        "실시 글이다.\n【실시예 1】\n새 글이다.",
    );
    let export = amend_final(&fin, &mut session).unwrap();
    assert_eq!(export.not_included, ["【실시예 1】"]);
    assert_eq!(amended_items(&export), ["식별번호 [0002] 정정"]);
}

/// 표 · 식으로 시작하는 항목의 표제 바로 아래에 새로 쓴 줄: 이을 번호 문단이 없다 — 말없이 빠뜨리지 않고 거절한다.
#[test]
fn a_new_line_above_a_leading_formula_is_refused() {
    let temp = tempfile::tempdir().unwrap();
    let fin = final_with(
        temp.path(),
        "<description-of-embodiments><p num=\"0002\"><maths num=\"1\"><img id=\"i0009\" he=\"20\" wi=\"40\" file=\"pat00001.jpg\" img-format=\"jpg\"/></maths></p>\n<p num=\"0003\">여기서 a는 b이다.</p></description-of-embodiments>",
    );
    let mut session = EditorSession::open(&fin).unwrap();
    let heading = "【발명을 실시하기 위한 구체적인 내용】";
    replace_starting(&mut session, heading, &format!("{heading}\n새 글이다."));
    replace_starting(&mut session, "몸체를", "몸체와 바닥을 포함하는 장치.");
    let error = amend_final(&fin, &mut session).unwrap_err();
    assert_eq!(error.details["reason"], "new_paragraph_alone");
}

/// 명칭 보정은 보정서에 실리니 보정 표시와 대비표에도 나온다(대비표 맨 앞 줄).
#[test]
fn a_changed_title_shows_in_the_marks_and_the_table() {
    let temp = tempfile::tempdir().unwrap();
    let fin = synthetic_fin(temp.path());
    let mut session = EditorSession::open(&fin).unwrap();
    replace_starting(&mut session, "시험 장치{", "검사 장치{TEST APPARATUS}");
    replace_starting(
        &mut session,
        "본 발명은",
        "본 발명은 검사 장치에 관한 것이다.",
    );
    let export = amend_final(&fin, &mut session).unwrap();
    assert_eq!(
        amended_items(&export),
        ["발명의 명칭 정정", "식별번호 [0001] 정정"]
    );
    let marks = session.amendment_marks().unwrap();
    assert_eq!(marks.changed, ["발명의 명칭", "【0001】"]);
    assert_eq!(marks.paragraphs.len(), 2);
    let rows = session.amendment_table().unwrap();
    let labels: Vec<&str> = rows.iter().map(|row| row.label.as_str()).collect();
    assert_eq!(labels, ["발명의 명칭", "【0001】"]);
    assert_eq!(rows[0].before, "시험 장치{TEST APPARATUS}");
}

/// 그림 앞에서 문단을 나눈 뒤 그림을 더 넣어도 화면과 저장 파일의 그림 차례가 같다 — 옛 닻이 남아 새 그림이 앞에 끼면
/// 「그림 바꾸기」가 다른 그림을 덮었다.
#[test]
fn a_picture_moved_by_a_split_keeps_its_place_before_a_new_one() {
    let temp = tempfile::tempdir().unwrap();
    let fin = synthetic_fin(temp.path());
    let mut session = EditorSession::open(&fin).unwrap();
    let picture = |width: u32| {
        let mut bytes = std::io::Cursor::new(Vec::new());
        image::RgbImage::from_pixel(width, 30, image::Rgb([0, 0, 0]))
            .write_to(&mut bytes, image::ImageFormat::Png)
            .unwrap();
        bytes.into_inner()
    };
    let place = |session: &EditorSession| {
        let field = session
            .paragraphs()
            .into_iter()
            .position(|p| p.text.trim() == "【기술분야】")
            .unwrap();
        session.paragraphs()[field + 1..]
            .iter()
            .map(|p| p.id.clone())
            .collect::<Vec<_>>()
    };
    let first = place(&session)[0].clone();
    session.insert_picture(&first, &picture(60)).unwrap();
    // 그림 문단 앞에 글을 쓰고 그림 앞에서 나눈다.
    let anchor = place(&session)[1].clone();
    session.replace_text(&anchor, "그림 \n_ 끝").unwrap();
    session
        .insert_picture(&place(&session)[1], &picture(120))
        .unwrap();
    // 문서 차례대로 【기술분야】 그림의 너비(점) — 자리가 아니라 그림 알맹이로 견준다.
    let widths = |session: &EditorSession| -> Vec<u32> {
        let mut images: Vec<_> = session.document.images.iter().collect();
        images.sort_by_key(|image| {
            let index: usize = image.paragraph_id["paragraph:".len()..].parse().unwrap();
            (index, image.occurrence)
        });
        images[..2]
            .iter()
            .map(|image| {
                let png = session.image_png(image.object_code).unwrap();
                image::load_from_memory(&png).unwrap().width()
            })
            .collect()
    };
    let saved = |session: &mut EditorSession| {
        let output = temp.path().join("저장.HLT");
        std::fs::copy(session.materialize().unwrap(), &output).unwrap();
        widths(&EditorSession::open(&output).unwrap())
    };
    // 새 그림이 옛 그림 앞에 들어갔다.
    assert_eq!(widths(&session), [120, 60]);
    assert_eq!(saved(&mut session), [120, 60]);
    // 첫 그림(새 것)을 바꾸면 그것만 바뀐다.
    let first = session
        .document
        .images
        .iter()
        .find(|image| image.paragraph_id == place(&session)[2])
        .unwrap()
        .id
        .clone();
    session.replace_picture(&first, &picture(200)).unwrap();
    assert_eq!(widths(&session), [200, 60]);
    assert_eq!(saved(&mut session), [200, 60]);
}

/// 표제 앞에 끼운 문단은 그 절의 이름이 되지 않는다 — 【청구범위】 앞에 【표 1】 을 넣으면 통특기 구조 창에서 【청구범위】 가 사라졌다.
#[test]
fn an_item_put_before_a_heading_does_not_take_its_name_in_the_outline() {
    let temp = tempfile::tempdir().unwrap();
    let fin = synthetic_fin(temp.path());
    let titles = |session: &EditorSession| -> Vec<String> {
        session
            .document
            .sections
            .iter()
            .map(|section| section.title.clone())
            .collect()
    };
    let id = |session: &EditorSession, text: &str| {
        session
            .paragraphs()
            .into_iter()
            .find(|p| p.text.trim() == text)
            .unwrap()
            .id
    };
    let opened = titles(&EditorSession::open(&fin).unwrap());
    assert!(opened.contains(&"【청구범위】".to_string()), "{opened:?}");
    let mut session = EditorSession::open(&fin).unwrap();
    let claims = id(&session, "【청구범위】");
    session.insert_item(&claims, true, "표", "1").unwrap();
    assert_eq!(titles(&session), opened);
    // 표제 앞에 글을 끼워 나눠도 같다.
    let mut session = EditorSession::open(&fin).unwrap();
    let claim = id(&session, "【청구항 2】");
    session
        .replace_text(&claim, "【청구항 5】\n새 장치.\n【청구항 2】")
        .unwrap();
    assert_eq!(titles(&session), opened);
    // 표제 글을 고치면 이름도 따라간다.
    let mut session = EditorSession::open(&fin).unwrap();
    let claim = id(&session, "【청구항 2】");
    session.replace_text(&claim, "【청구항 3】").unwrap();
    assert!(titles(&session).contains(&"【청구항 3】".to_string()));
}

/// 표 칸 글에서 그림 자리(`_`)를 빼면 그 그림이 지워진다 — 연 파일의 칸 그림은 닻 수가 다르다며 고침이 통째로 거절됐다.
#[test]
fn a_picture_in_a_cell_of_an_opened_file_can_be_removed() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("의견서.HLT");
    hlt_core::save_new_opinion_as_new(&path, hlt_core::WriteOptions::default()).unwrap();
    let mut session = EditorSession::open(&path).unwrap();
    let body = session.paragraphs()[1].id.clone();
    session.insert_table(&body, 1, 2).unwrap();
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(20, 20, image::Rgb([0, 0, 0]))
        .write_to(&mut bytes, image::ImageFormat::Png)
        .unwrap();
    for at in 0..2 {
        let cell = session.document.cells[at].id.clone();
        session
            .insert_picture_in_cell(&cell, 0, bytes.get_ref())
            .unwrap();
    }
    let saved = temp.path().join("저장.HLT");
    std::fs::copy(session.materialize().unwrap(), &saved).unwrap();
    let mut session = EditorSession::open(&saved).unwrap();
    assert_eq!(session.document.images.len(), 2);
    let cell = session.document.cells[0].id.clone();
    session.replace_cell_text(&cell, "글만").unwrap();
    assert_eq!(session.document.images.len(), 1);
    assert_eq!(session.cell_text(&cell).as_deref(), Some("글만"));
    let other = session.document.cells[1].id.clone();
    assert_eq!(session.cell_text(&other).as_deref(), Some("_"));
}

/// 「(특허문헌 1)」 없이 쓴 문헌(`<patcit>` 없는 `<p>`)도 열린다 — 서안이 낸 최종본인데 다시 열면 그 문단이 사라졌다.
/// 그래도 못 읽는 것(모르는 절 · 서열목록)은 열 때 번호를 대고 알린다.
#[test]
fn plain_citations_open_and_what_was_not_read_is_reported() {
    let temp = tempfile::tempdir().unwrap();
    let fin = final_with(
        temp.path(),
        "<citation-list><patent-literature><p num=\"0002\">공개특허공보 제10-2020-0000001호</p>\n<p num=\"0003\"><patcit num=\"0002\"><text>KR 10-2021-0000001 A</text></patcit></p></patent-literature><non-patent-literature><p num=\"0004\">장치 공학, 2020</p></non-patent-literature></citation-list>",
    );
    let mut session = EditorSession::open(&fin).unwrap();
    let read: Vec<(Option<String>, String)> = session
        .paragraphs()
        .into_iter()
        .filter(|p| matches!(p.number.as_deref(), Some("0002" | "0003" | "0004")))
        .map(|p| (p.number, p.text))
        .collect();
    assert_eq!(
        read,
        [
            ("0002", "공개특허공보 제10-2020-0000001호"),
            ("0003", "(특허문헌 2) KR 10-2021-0000001 A"),
            ("0004", "장치 공학, 2020"),
        ]
        .map(|(number, text)| (Some(number.to_string()), text.to_string()))
    );
    assert_eq!(session.take_opened_notes(), []);
    replace_starting(&mut session, "장치 공학", "장치 공학, 2021");
    let export = amend_final(&fin, &mut session).unwrap();
    assert_eq!(amended_items(&export), ["식별번호 [0004] 정정"]);

    let temp = tempfile::tempdir().unwrap();
    let fin = final_with(
        temp.path(),
        "<some-new-section><p num=\"0002\">서안이 모르는 절이다.</p>\n<p num=\"0003\"></p></some-new-section>\n<sequence-list-doc><sequence-list file=\"a.xml\" seq-file-type=\"ST.26\">\n<p num=\"0004\">서열목록 전자파일 첨부</p>\n</sequence-list></sequence-list-doc>",
    );
    let mut session = EditorSession::open(&fin).unwrap();
    let lines: Vec<String> = session
        .take_opened_notes()
        .iter()
        .map(hlt_core::ImportNote::line)
        .collect();
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert_eq!(lines[0], "번호 문단 1곳을 읽지 못했습니다: 【0002】");
    assert!(
        lines[1].starts_with("【서열목록】은 옮기지 않았습니다"),
        "{lines:?}"
    );
    assert!(session.take_opened_notes().is_empty());
}
