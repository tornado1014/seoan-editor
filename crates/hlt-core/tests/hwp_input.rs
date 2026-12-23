//! 한글 원본(.hwp · .hwpx) 입력: rhwp 로 읽어 워드 길로 넘긴 결과를 본다(2026-11-23).

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use hlt_core::{GenerationDialect, HmlDocument, KIPO_BODY_INDENT_RAW, WriteOptions};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/hwp")
        .join(name)
}

fn paragraph<'a>(document: &'a HmlDocument, text: &str) -> &'a hlt_core::HmlParagraph {
    document
        .paragraphs
        .iter()
        .find(|p| p.text == text)
        .unwrap_or_else(|| panic!("문단 없음: {text}"))
}

fn assert_kipo_form(document: &HmlDocument) {
    let titles: Vec<&str> = document.sections.iter().map(|s| s.title.as_str()).collect();
    for heading in [
        "【발명의 설명】",
        "【발명의 명칭】",
        "【기술분야】",
        "【표 1】",
        "【청구범위】",
        "【청구항 1】",
    ] {
        assert!(titles.contains(&heading), "{heading} 없음: {titles:?}");
    }
    // 원고는 들여쓰기 0 · 양쪽 정렬 → 본문은 표준 들여쓰기가 입혀진다.
    let body = paragraph(
        document,
        "본 발명은 한글 파일 불러오기를 시험하는 장치에 관한 것이다.",
    );
    assert_eq!(
        (body.align.as_str(), body.indent_raw),
        ("justified", KIPO_BODY_INDENT_RAW)
    );
    assert_eq!(paragraph(document, "【기술분야】").indent_raw, 0);
    // 【표 1】 뒤의 표는 표로 온다(4칸 × 3줄, 1~12).
    assert_eq!(document.tables.len(), 1);
    let table = &document.tables[0];
    assert_eq!((table.max_columns, table.row_count), (4, 3));
    let cells: Vec<&str> = document.cells.iter().map(|c| c.text.as_str()).collect();
    assert_eq!(
        cells,
        [
            "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12"
        ]
    );
    // 첫 표제 앞의 표는 글 문단으로 풀린다(생성기는 절 밖 표를 받지 않는다).
    assert_eq!(document.paragraphs[0].text, "1\t2\t3\t4");
    assert!(document.paragraphs[0].section_id.is_none());
}

#[test]
fn kipo_form_hwpx_reads_headings_table_and_standard_layout() {
    let input = fixture("kipo-form.hwpx");
    let (document, _, _) = hlt_core::load_generation_input(&input).unwrap();
    assert_eq!(document.source, "kipo-form.hwpx");
    assert_kipo_form(&document);

    let dir = tempfile::tempdir().unwrap();
    let hlt = dir.path().join("한글.HLT");
    hlt_core::save_generated_hlt_as_new(
        &input,
        &document,
        GenerationDialect::PatentSpecificationKo,
        &[],
        &hlt,
        WriteOptions::default(),
    )
    .unwrap();
    let (reopened, _, _) = hlt_core::load_generation_input(&hlt).unwrap();
    let body = paragraph(
        &reopened,
        "본 발명은 한글 파일 불러오기를 시험하는 장치에 관한 것이다.",
    );
    assert_eq!((body.align.as_str(), body.indent_raw), ("justified", 800));
    assert_eq!(reopened.tables.len(), 1);
}

#[test]
fn binary_hwp_takes_the_same_path() {
    let bytes = std::fs::read(fixture("kipo-form.hwpx")).unwrap();
    let parsed = rhwp::parse_document(&bytes).unwrap();
    let hwp = rhwp::serialize_document(&parsed).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("명세서.hwp");
    std::fs::write(&input, hwp).unwrap();
    let (document, _, _) = hlt_core::load_generation_input(&input).unwrap();
    assert_eq!(document.source, "명세서.hwp");
    assert_kipo_form(&document);
}

#[test]
fn hwpx_figure_is_carried_with_its_picture_bytes() {
    let input = fixture("kipo-figure.hwpx");
    let (document, payloads, _) = hlt_core::load_generation_input(&input).unwrap();
    let figure = document
        .paragraphs
        .iter()
        .position(|p| p.text == "【도 1】")
        .unwrap();
    let picture = &document.paragraphs[figure + 1];
    assert_eq!(picture.image_ids.len(), 1);
    let image = document
        .images
        .iter()
        .find(|image| image.id == picture.image_ids[0])
        .unwrap();
    assert!(image.width.is_some() && image.height.is_some());
    let payload = payloads
        .iter()
        .find(|payload| payload.image_id == image.id)
        .unwrap();
    image::load_from_memory(&payload.bytes).unwrap();

    let dir = tempfile::tempdir().unwrap();
    let hlt = dir.path().join("그림.HLT");
    hlt_core::save_generated_hlt_as_new(
        &input,
        &document,
        GenerationDialect::PatentSpecificationKo,
        &payloads,
        &hlt,
        WriteOptions::default(),
    )
    .unwrap();
}

#[test]
fn unreadable_hwp_is_refused_with_a_reason() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("깨짐.hwp");
    std::fs::write(&input, b"not a hangul document").unwrap();
    let error = hlt_core::load_generation_input(&input).unwrap_err();
    assert_eq!(error.code, hlt_core::ErrorCode::UnsupportedFormat);
    assert_eq!(
        error.details.get("reason").map(String::as_str),
        Some("hwp_unreadable")
    );
}

/// `kipo-form.hwpx` 의 다섯째 글 뒤에 컨트롤 하나를 끼운 사본.
fn form_with_control(dir: &Path, control: &str) -> PathBuf {
    form_with(dir, |xml| {
        let (at, end) = xml.match_indices("</hp:t>").nth(4).unwrap();
        let at = at + end.len();
        [&xml[..at], control, &xml[at..]].concat()
    })
}

/// `kipo-form.hwpx` 의 본문 XML 을 고친 사본.
fn form_with(dir: &Path, edit: impl Fn(&str) -> String) -> PathBuf {
    let bytes = std::fs::read(fixture("kipo-form.hwpx")).unwrap();
    let mut source = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let path = dir.join("알림.hwpx");
    let mut target = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    for index in 0..source.len() {
        let mut entry = source.by_index(index).unwrap();
        let mut content = Vec::new();
        entry.read_to_end(&mut content).unwrap();
        if entry.name() == "Contents/section0.xml" {
            content = edit(std::str::from_utf8(&content).unwrap()).into_bytes();
        }
        target
            .start_file(entry.name(), zip::write::SimpleFileOptions::default())
            .unwrap();
        target.write_all(&content).unwrap();
    }
    target.finish().unwrap();
    path
}

/// 명칭 안의 줄바꿈은 문단을 나누지 않는다 — 나누면 제출 XML 의 명칭에 마지막 줄만 실린다.
#[test]
fn a_line_break_inside_the_title_keeps_one_paragraph() {
    let dir = tempfile::tempdir().unwrap();
    let title = |broken: &str| {
        let input = form_with(dir.path(), |xml| {
            let after = xml.find("【발명의 명칭】").unwrap() + "【발명의 명칭】".len();
            let at = after + xml[after..].find("<hp:t>").unwrap() + "<hp:t>".len();
            let end = at + xml[at..].find("</hp:t>").unwrap();
            [&xml[..at], broken, &xml[end..]].concat()
        });
        let (document, _, _) = hlt_core::load_generation_source_with_notes(&input).unwrap();
        let at = document
            .paragraphs
            .iter()
            .position(|p| p.text == "【발명의 명칭】")
            .unwrap();
        (document.paragraphs[at + 1].text.clone(), document)
    };
    let (text, broken) = title("시험 장치<hp:lineBreak/>{TEST DEVICE}");
    assert_eq!(text, "시험 장치{TEST DEVICE}");
    assert_eq!(
        broken.paragraphs,
        title("시험 장치{TEST DEVICE}").1.paragraphs
    );
}

/// 표 안의 표에서 남긴 글은 칸 글과 빈칸으로 떨어진다 — 붙으면 「1」「1」이 「11」이 된다.
#[test]
fn nested_table_text_does_not_run_into_the_cell_text() {
    let dir = tempfile::tempdir().unwrap();
    let nested = form_with(dir.path(), |xml| {
        let table = &xml[xml.find("<hp:tbl").unwrap()..];
        let table = &table[..table.find("</hp:tbl>").unwrap() + "</hp:tbl>".len()];
        let after = xml.find("【표 1】").unwrap();
        let cell = after + xml[after..].find("<hp:tbl").unwrap();
        let at = cell + xml[cell..].find("</hp:t>").unwrap() + "</hp:t>".len();
        [&xml[..at], table, &xml[at..]].concat()
    });
    let (document, _, _) = hlt_core::load_generation_source_with_notes(&nested).unwrap();
    assert_eq!(document.tables.len(), 1);
    assert_eq!(document.cells[0].text, "1 1 2 3 4 5 6 7 8 9 10 11 12");
    assert_eq!(document.cells[1].text, "2");
}

/// 옮기지 않는 것은 알림으로 낸다. 온전한 원고에는 알림이 없다.
#[test]
fn hwp_losses_are_noted() {
    use hlt_core::ImportNoteKind;
    let read = |path: &Path| hlt_core::load_generation_source_with_notes(path).unwrap();
    assert_eq!(read(&fixture("kipo-form.hwpx")).2, []);
    // 첫 표제 앞의 표는 글로 풀리므로 그 안의 그림은 빠진다(본문 【도 1】 의 그림은 온다).
    let lost: Vec<String> = read(&fixture("kipo-figure.hwpx"))
        .2
        .iter()
        .map(hlt_core::ImportNote::line)
        .collect();
    assert_eq!(lost, ["그림 1개는 옮기지 못했습니다"]);
    let dir = tempfile::tempdir().unwrap();
    let footnote = form_with_control(
        dir.path(),
        r#"<hp:ctrl><hp:footNote number="1" suffixChar="41" instId="1"><hp:subList><hp:p id="0" paraPrIDRef="0" styleIDRef="0"><hp:run charPrIDRef="0"><hp:t>각주 내용</hp:t></hp:run></hp:p></hp:subList></hp:footNote></hp:ctrl>"#,
    );
    let (document, _, notes) = read(&footnote);
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert_eq!(
        (notes[0].kind, notes[0].count),
        (ImportNoteKind::Footnote, 1)
    );
    assert_eq!(notes[0].message, "각주 · 미주 1곳은 옮기지 않았습니다");
    assert!(!notes[0].place.is_empty());
    assert_eq!(
        document.paragraphs,
        read(&fixture("kipo-form.hwpx")).0.paragraphs
    );
}
