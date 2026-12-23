mod support;

use std::io::{Cursor, Write};

use hlt_core::{CharacterFormat, ErrorCode, HmlInline, hml_semantic_sha256, inspect_docx_path};
use sha2::{Digest, Sha256};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

const DOCUMENT_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"
 xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"
 xmlns:v="urn:schemas-microsoft-com:vml"><w:body><w:p><w:r><w:t>시험</w:t></w:r></w:p></w:body></w:document>"#;

const RELS_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
<Relationship Id="rId4" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/image1.png"/>
</Relationships>"#;

const PARAGRAPH_DOCUMENT_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"
 xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"
 xmlns:v="urn:schemas-microsoft-com:vml"><w:body>
<w:p><w:pPr><w:jc w:val="center"/></w:pPr><w:r><w:t>【발명의 설명】</w:t></w:r></w:p>
<w:p><w:pPr><w:jc w:val="left"/></w:pPr><w:r><w:t>【발명의 명칭】</w:t></w:r></w:p>
<w:p><w:pPr><w:ind w:firstLine="800"/></w:pPr><w:r><w:t>시험 발명</w:t></w:r></w:p>
<w:p><w:r><w:t>【기술분야】</w:t></w:r></w:p>
<w:p><w:pPr><w:jc w:val="center"/><w:rPr><w:b/><w:i/><w:u w:val="single"/></w:rPr></w:pPr><w:r><w:rPr><w:u w:val="single"/></w:rPr><w:t>관련 출원</w:t></w:r></w:p>
<w:p><w:pPr><w:ind w:firstLine="800"/></w:pPr>
 <w:r><w:t xml:space="preserve">일반 </w:t></w:r>
 <w:r><w:rPr><w:b/></w:rPr><w:t>굵게</w:t></w:r>
 <w:r><w:rPr><w:b/><w:i/></w:rPr><w:t>둘</w:t></w:r>
 <w:r><w:pict><v:shape><v:imagedata r:id="rId4"/></v:shape></w:pict></w:r>
 <w:r><w:tab/></w:r><w:r><w:rPr><w:vertAlign w:val="superscript"/></w:rPr><w:t>2</w:t></w:r><w:r><w:t xml:space="preserve"> 끝</w:t></w:r>
</w:p>
<w:p><w:pPr><w:jc w:val="center"/></w:pPr><w:r><w:br w:type="page"/><w:t>【청구범위】</w:t></w:r></w:p>
<w:p><w:r><w:t>【청구항 5】</w:t></w:r></w:p>
<w:p><w:pPr><w:ind w:firstLine="800"/></w:pPr><w:r><w:t>청구 내용</w:t></w:r></w:p>
</w:body></w:document>"#;

const TABLE_DOCUMENT_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"
 xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"
 xmlns:v="urn:schemas-microsoft-com:vml"><w:body>
<w:p><w:r><w:t>【발명의 설명】</w:t></w:r></w:p>
<w:p><w:r><w:t>【발명을 실시하기 위한 구체적인 내용】</w:t></w:r></w:p>
<w:p><w:r><w:t>【표 1】</w:t></w:r></w:p>
<w:p><w:pPr><w:ind w:firstLine="640"/></w:pPr><w:r><w:t>구성품 시험 결과</w:t></w:r></w:p>
<w:tbl><w:tblPr><w:tblInd w:w="1188" w:type="dxa"/></w:tblPr><w:tblGrid>
 <w:gridCol w:w="2520"/><w:gridCol w:w="2940"/><w:gridCol w:w="3150"/></w:tblGrid>
<w:tr><w:tc><w:tcPr><w:tcW w:w="2520"/><w:vMerge w:val="restart"/></w:tcPr><w:p><w:pPr><w:jc w:val="left"/></w:pPr><w:r><w:rPr><w:b/></w:rPr><w:t>화합물</w:t></w:r></w:p></w:tc>
<w:tc><w:tcPr><w:tcW w:w="6090"/><w:gridSpan w:val="2"/></w:tcPr><w:p><w:pPr><w:jc w:val="left"/></w:pPr><w:r><w:rPr><w:b/></w:rPr><w:t>분석</w:t></w:r></w:p></w:tc></w:tr>
<w:tr><w:tc><w:tcPr><w:tcW w:w="2520"/><w:vMerge/></w:tcPr><w:p/></w:tc>
<w:tc><w:tcPr><w:tcW w:w="2940"/></w:tcPr><w:p><w:pPr><w:jc w:val="center"/></w:pPr><w:r><w:t>t-값</w:t></w:r></w:p></w:tc>
<w:tc><w:tcPr><w:tcW w:w="3150"/></w:tcPr><w:p><w:pPr><w:jc w:val="left"/></w:pPr><w:r><w:pict><v:shape><v:imagedata r:id="rId4"/></v:shape></w:pict></w:r><w:r><w:t>0.01</w:t></w:r></w:p></w:tc></w:tr>
<w:tr><w:tc><w:p><w:r><w:t>A</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>B</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>C</w:t></w:r></w:p></w:tc></w:tr>
<w:tr><w:tc><w:p><w:r><w:t>D</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>E</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>F</w:t></w:r></w:p></w:tc></w:tr>
<w:tr><w:tc><w:p><w:r><w:t>G</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>H</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>I</w:t></w:r></w:p></w:tc></w:tr>
<w:tr><w:tc><w:p><w:r><w:t>J</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>K</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>L</w:t></w:r></w:p></w:tc></w:tr>
<w:tr><w:tc><w:p><w:r><w:t>M</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>N</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>O</w:t></w:r></w:p></w:tc></w:tr>
<w:tr><w:tc><w:p><w:r><w:t>P</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>Q</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>R</w:t></w:r></w:p></w:tc></w:tr>
</w:tbl>
<w:p><w:pPr><w:ind w:firstLine="800"/></w:pPr><w:r><w:t>표 뒤 문단</w:t></w:r></w:p>
</w:body></w:document>"#;

const PNG_1X1: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4,
    0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0xDA, 0x63, 0xFC, 0xCF, 0xC0, 0x50,
    0x0F, 0x00, 0x05, 0x80, 0x01, 0xFF, 0x96, 0xBC, 0xA1, 0xD9, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45,
    0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

fn write_docx(parts: &[(&str, &[u8])]) -> tempfile::NamedTempFile {
    let mut bytes = Cursor::new(Vec::new());
    {
        let mut writer = ZipWriter::new(&mut bytes);
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        for (name, content) in parts {
            writer.start_file(*name, options).unwrap();
            writer.write_all(content).unwrap();
        }
        writer.finish().unwrap();
    }
    let mut file = tempfile::Builder::new().suffix(".docx").tempfile().unwrap();
    file.write_all(bytes.get_ref()).unwrap();
    file.flush().unwrap();
    file
}

fn valid_parts() -> Vec<(&'static str, &'static [u8])> {
    vec![
        ("[Content_Types].xml", b"<Types/>"),
        ("word/document.xml", DOCUMENT_XML.as_bytes()),
        ("word/styles.xml", b"<w:styles xmlns:w=\"x\"/>"),
        ("word/_rels/document.xml.rels", RELS_XML.as_bytes()),
        ("word/media/image1.png", PNG_1X1),
    ]
}

#[test]
fn package_inventory_resolves_and_hashes_media_without_extracting() {
    let file = write_docx(&valid_parts());
    let bytes = std::fs::read(file.path()).unwrap();
    let result = inspect_docx_path(file.path()).unwrap();

    assert_eq!(
        result.source,
        file.path().file_name().unwrap().to_str().unwrap()
    );
    assert_eq!(
        result.source_sha256,
        format!("{:X}", Sha256::digest(&bytes))
    );
    assert_eq!(result.package.entry_count, 5);
    assert_eq!(
        result.package.main_document_bytes,
        DOCUMENT_XML.len() as u64
    );
    assert_eq!(
        result.package.styles_bytes,
        Some(b"<w:styles xmlns:w=\"x\"/>".len() as u64)
    );
    assert_eq!(result.package.relationships_bytes, RELS_XML.len() as u64);
    assert_eq!(result.package.media_count, 1);
    assert_eq!(result.package.media_bytes, PNG_1X1.len() as u64);
    assert_eq!(result.media.len(), 1);

    let media = &result.media[0];
    assert_eq!(media.relationship_id, "rId4");
    assert_eq!(media.target, "word/media/image1.png");
    assert_eq!(media.media_name, "image1.png");
    assert_eq!(media.byte_size, PNG_1X1.len() as u64);
    assert_eq!(media.sha256, format!("{:X}", Sha256::digest(PNG_1X1)));
    assert_eq!(media.pixel_width, 1);
    assert_eq!(media.pixel_height, 1);
}

#[test]
fn package_rejects_missing_main_part_or_relationship_target() {
    let missing_main = write_docx(&[("[Content_Types].xml", b"<Types/>")]);
    let error = inspect_docx_path(missing_main.path()).unwrap_err();
    assert_eq!(error.code, ErrorCode::UnsupportedFormat);
    assert_eq!(error.phase, "docx_package");

    let missing_media = write_docx(&[
        ("word/document.xml", DOCUMENT_XML.as_bytes()),
        ("word/_rels/document.xml.rels", RELS_XML.as_bytes()),
    ]);
    let error = inspect_docx_path(missing_media.path()).unwrap_err();
    assert_eq!(error.code, ErrorCode::StructureInvalid);
    assert_eq!(error.phase, "docx_relationships");
}

#[test]
fn package_rejects_duplicate_or_unsafe_part_names() {
    let duplicate = write_docx(&[
        ("word/document.xml", DOCUMENT_XML.as_bytes()),
        ("WORD/DOCUMENT.XML", DOCUMENT_XML.as_bytes()),
        ("word/_rels/document.xml.rels", b"<Relationships/>"),
    ]);
    let error = inspect_docx_path(duplicate.path()).unwrap_err();
    assert_eq!(error.code, ErrorCode::StructureInvalid);
    assert_eq!(error.phase, "docx_package");

    for unsafe_name in ["../evil.xml", "/evil.xml", "C:/evil.xml", "word\\evil.xml"] {
        let file = write_docx(&[
            ("word/document.xml", DOCUMENT_XML.as_bytes()),
            ("word/_rels/document.xml.rels", b"<Relationships/>"),
            (unsafe_name, b"evil"),
        ]);
        let error = inspect_docx_path(file.path()).unwrap_err();
        assert_eq!(error.code, ErrorCode::PathNotAllowed);
        assert_eq!(error.phase, "docx_package");
    }
}

#[test]
fn package_rejects_invalid_or_oversized_docx_before_parts_are_read() {
    let mut invalid = tempfile::Builder::new().suffix(".docx").tempfile().unwrap();
    invalid.write_all(b"not a zip").unwrap();
    invalid.flush().unwrap();
    let error = inspect_docx_path(invalid.path()).unwrap_err();
    assert_eq!(error.code, ErrorCode::UnsupportedFormat);
    assert_eq!(error.phase, "docx_package");

    let oversized = tempfile::Builder::new().suffix(".docx").tempfile().unwrap();
    oversized.as_file().set_len(64 * 1024 * 1024 + 1).unwrap();
    let error = inspect_docx_path(oversized.path()).unwrap_err();
    assert_eq!(error.code, ErrorCode::SizeLimitExceeded);
    assert_eq!(error.phase, "docx_read");
    assert_eq!(error.expected.as_deref(), Some("67108864"));
    assert_eq!(error.actual.as_deref(), Some("67108865"));
}

#[test]
#[ignore = "실물 work/pct_a 필요(공개 저장소에 없음 · 있으면 --ignored 로)"]
fn real_package_inventory_matches_the_original_docx() {
    let path = support::repo_root().join("work/pct_a/diagnostics/pct_a_source.docx");
    let result = inspect_docx_path(&path).unwrap();

    assert_eq!(
        result.source_sha256,
        "FC02485BA73976BBA7D89F07ED9E1F6A941930B13176B217D13F4117630D73FD"
    );
    assert_eq!(result.package.entry_count, 80);
    assert_eq!(result.package.main_document_bytes, 448_848);
    assert_eq!(result.package.styles_bytes, Some(29_775));
    assert_eq!(result.package.relationships_bytes, 10_119);
    assert_eq!(result.package.media_count, 69);
    assert_eq!(result.package.media_bytes, 2_181_213);
    assert_eq!(result.media.len(), 69);
    let first = result
        .media
        .iter()
        .find(|media| media.relationship_id == "rId4")
        .unwrap();
    assert_eq!(first.target, "word/media/image1.jpeg");
    assert_eq!(first.pixel_width, 493);
    assert_eq!(first.pixel_height, 702);
}

/// 통특기 2026.11.05 판부터 【해결하고자 하는 과제】는 【해결하려는 과제】다 — 워드 원고가 옛 이름이어도 새 이름으로 읽는다.
#[test]
fn old_problem_heading_reads_as_the_new_one() {
    let xml = DOCUMENT_XML.replace(
        "<w:p><w:r><w:t>시험</w:t></w:r></w:p>",
        "<w:p><w:r><w:t>【해결하고자 </w:t></w:r><w:r><w:t>하는 과제】</w:t></w:r></w:p><w:p><w:r><w:t>과제 문단이다.</w:t></w:r></w:p>",
    );
    let mut parts = valid_parts();
    parts[1] = ("word/document.xml", xml.as_bytes());
    let file = write_docx(&parts);
    let document = inspect_docx_path(file.path()).unwrap().document;
    let heading = &document.paragraphs[0];
    assert_eq!(heading.marker.as_deref(), Some("【해결하려는 과제】"));
    assert_eq!(heading.text, "【해결하려는 과제】");
    assert!(
        matches!(&heading.inlines[..], [HmlInline::Text { text, .. }] if text == "【해결하려는 과제】")
    );
    assert_eq!(document.sections[0].title, "【해결하려는 과제】");
    assert_eq!(document.paragraphs[1].text, "과제 문단이다.");
}

#[test]
fn paragraph_normalization_preserves_markers_runs_images_and_source_page_breaks() {
    let parts = vec![
        ("[Content_Types].xml", b"<Types/>".as_slice()),
        ("word/document.xml", PARAGRAPH_DOCUMENT_XML.as_bytes()),
        ("word/_rels/document.xml.rels", RELS_XML.as_bytes()),
        ("word/media/image1.png", PNG_1X1),
    ];
    let file = write_docx(&parts);
    let result = inspect_docx_path(file.path()).unwrap();
    let document = &result.document;

    assert_eq!(
        document
            .sections
            .iter()
            .map(|section| section.title.as_str())
            .collect::<Vec<_>>(),
        [
            "【발명의 설명】",
            "【발명의 명칭】",
            "【기술분야】",
            "【청구범위】",
            "【청구항 5】",
        ]
    );
    assert_eq!(document.summary.section_count, 5);
    assert_eq!(document.summary.top_level_paragraph_count, 9);
    assert_eq!(document.summary.content_paragraph_count, 4);
    assert_eq!(document.summary.image_count, 1);

    assert_eq!(document.paragraphs[0].align, "center");
    assert_eq!(document.paragraphs[2].text, "시험 발명");
    assert_eq!(document.paragraphs[2].align, "justified");
    assert_eq!(document.paragraphs[2].indent_raw, 1000);

    let heading = &document.paragraphs[4];
    assert_eq!(heading.text, "관련 출원");
    assert_eq!(heading.align, "center");
    assert_eq!(heading.indent_raw, 0);
    assert_eq!(heading.lspace, 160);
    assert!(
        matches!(&heading.inlines[0], HmlInline::Text { text, formats, .. } if text == "관련 출원" && formats == &[CharacterFormat::Underline])
    );

    let mixed = &document.paragraphs[5];
    assert_eq!(mixed.text, "일반 굵게둘\t2 끝");
    assert_eq!(mixed.indent_raw, 1000);
    assert_eq!(mixed.inlines.len(), 7);
    assert!(
        matches!(&mixed.inlines[0], HmlInline::Text { text, formats, .. } if text == "일반 " && formats.is_empty())
    );
    assert!(
        matches!(&mixed.inlines[1], HmlInline::Text { text, formats, .. } if text == "굵게" && formats == &[CharacterFormat::Bold])
    );
    assert!(
        matches!(&mixed.inlines[2], HmlInline::Text { text, formats, .. } if text == "둘" && formats == &[CharacterFormat::Bold, CharacterFormat::Italic])
    );
    assert!(matches!(&mixed.inlines[3], HmlInline::Image { image_id } if image_id == "image:0"));
    assert!(
        matches!(&mixed.inlines[4], HmlInline::Text { text, formats, .. } if text == "\t" && formats.is_empty())
    );
    assert!(
        matches!(&mixed.inlines[5], HmlInline::Text { text, formats, .. } if text == "2" && formats == &[CharacterFormat::Superscript])
    );
    assert!(
        matches!(&mixed.inlines[6], HmlInline::Text { text, formats, .. } if text == " 끝" && formats.is_empty())
    );

    let image = &document.images[0];
    assert_eq!(image.name, "pct00001.png");
    assert_eq!(image.width, Some(539));
    assert_eq!(image.height, Some(539));
    assert_eq!(image.secondary_width, Some(404));
    assert_eq!(image.secondary_height, Some(404));
    assert_eq!(image.paragraph_id.as_deref(), Some("paragraph:6"));

    assert_eq!(result.page_breaks.len(), 1);
    assert_eq!(result.page_breaks[0].body_paragraph_index, 7);
    assert_eq!(
        result.page_breaks[0].semantic_paragraph_id.as_deref(),
        Some("paragraph:7")
    );
    assert!(!document.paragraphs[6].page_break);
}

#[test]
fn table_normalization_preserves_grid_merges_image_caption_and_tail_order() {
    let parts = vec![
        ("word/document.xml", TABLE_DOCUMENT_XML.as_bytes()),
        ("word/_rels/document.xml.rels", RELS_XML.as_bytes()),
        ("word/media/image1.png", PNG_1X1),
    ];
    let file = write_docx(&parts);
    let result = inspect_docx_path(file.path()).unwrap();
    let document = &result.document;

    assert_eq!(document.summary.section_count, 3);
    assert_eq!(document.summary.top_level_paragraph_count, 5);
    assert_eq!(document.summary.content_paragraph_count, 2);
    assert_eq!(document.summary.table_count, 1);
    assert_eq!(document.summary.row_count, 8);
    assert_eq!(document.summary.cell_count, 23);
    assert_eq!(document.summary.image_count, 1);
    assert_eq!(document.sections[2].title, "【표 1】");

    let caption = &document.paragraphs[3];
    assert_eq!(caption.text, "구성품 시험 결과");
    assert_eq!(caption.indent_raw, 800);
    let table_paragraph = &document.paragraphs[4];
    assert_eq!(table_paragraph.table_id.as_deref(), Some("table:1"));
    assert_eq!(table_paragraph.indent_raw, 1188);
    assert_eq!(table_paragraph.text, "표 뒤 문단");
    assert_eq!(table_paragraph.tail_text, "표 뒤 문단");

    let table = &document.tables[0];
    assert_eq!(table.paragraph_id, table_paragraph.id);
    assert_eq!(table.max_columns, 3);
    assert_eq!(table.row_count, 8);
    assert_eq!(table.cell_ids.len(), 23);

    let first = &document.cells[0];
    assert_eq!(first.id, "cell:1:1:1");
    assert_eq!(first.text, "화합물");
    assert_eq!(first.start_raw, None);
    assert_eq!(first.width_raw, Some(2520));
    assert_eq!(first.hwidth_raw, None);
    assert_eq!(first.rowspan, 2);
    assert_eq!(first.colspan, 1);
    assert!(!first.merge_continuation);
    assert!(
        matches!(&first.inlines[0], HmlInline::Text { text, formats, .. } if text == "화합물" && formats == &[CharacterFormat::Bold])
    );

    let wide = &document.cells[1];
    assert_eq!(wide.width_raw, Some(6090));
    assert_eq!(wide.hwidth_raw, None);
    assert_eq!(wide.colspan, 2);
    let continuation = &document.cells[2];
    assert_eq!(continuation.id, "cell:1:2:1");
    assert_eq!(continuation.width_raw, Some(2520));
    assert_eq!(continuation.hwidth_raw, None);
    assert!(continuation.merge_continuation);
    assert_eq!(continuation.text, "");
    assert_eq!(document.cells[3].text, "t-값");
    assert_eq!(document.cells[3].align, "center");
    assert_eq!(document.cells[4].text, "0.01");
    assert_eq!(document.cells[4].image_ids, ["image:0"]);
    assert_eq!(document.images[0].cell_id.as_deref(), Some("cell:1:2:3"));
    assert_eq!(
        document.images[0].paragraph_id.as_deref(),
        Some("paragraph:5")
    );
}

#[test]
#[ignore = "실물 work/pct_a 필요(공개 저장소에 없음 · 있으면 --ignored 로)"]
fn real_docx_preserves_normalized_counts_and_native_word_table_geometry() {
    let path = support::repo_root().join("work/pct_a/diagnostics/pct_a_source.docx");
    let result = inspect_docx_path(&path).unwrap();
    let document = &result.document;

    assert_eq!(document.summary.section_count, 151);
    assert_eq!(document.summary.top_level_paragraph_count, 561);
    assert_eq!(document.summary.content_paragraph_count, 410);
    assert_eq!(document.summary.table_count, 1);
    assert_eq!(document.summary.row_count, 8);
    assert_eq!(document.summary.cell_count, 16);
    assert_eq!(document.summary.image_count, 69);
    assert_eq!(result.page_breaks.len(), 58);
    assert_eq!(result.media.len(), 69);
    assert_eq!(
        hml_semantic_sha256(document),
        "7DD8B6ACA163097A7706DE15FBFE4FBB3E332940B109B0FBE75A9A49E3C677F4"
    );

    assert_eq!(document.sections[0].title, "【발명의 설명】");
    assert_eq!(document.sections[7].title, "【표 1】");
    assert_eq!(document.sections[8].title, "【청구범위】");
    assert_eq!(document.sections[9].title, "【청구항 1】");
    assert_eq!(document.sections[78].title, "【요약서】");
    assert_eq!(document.sections[81].title, "【도면】");
    assert_eq!(document.sections[82].title, "【도 1】");

    let related = document
        .paragraphs
        .iter()
        .find(|paragraph| paragraph.text == "관련 출원")
        .unwrap();
    assert_eq!(related.align, "center");
    assert_eq!(related.indent_raw, 0);
    assert_eq!(related.lspace, 160);
    assert!(
        matches!(&related.inlines[0], HmlInline::Text { formats, .. } if formats == &[CharacterFormat::Underline])
    );

    let table = &document.tables[0];
    assert_eq!(table.max_columns, 2);
    assert_eq!(table.row_count, 8);
    assert_eq!(document.cells[0].text, "구성품");
    assert_eq!(document.cells[0].width_raw, Some(3600));
    assert_eq!(document.cells[0].hwidth_raw, None);
    assert_eq!(document.cells[1].text, "t-값");
    assert_eq!(document.cells[1].width_raw, Some(3510));
    assert_eq!(document.cells[1].hwidth_raw, None);
    assert!(
        matches!(&document.cells[0].inlines[0], HmlInline::Text { formats, .. } if formats == &[CharacterFormat::Bold])
    );
    assert!(
        matches!(&document.cells[1].inlines[0], HmlInline::Text { formats, .. } if formats == &[CharacterFormat::Bold])
    );

    let first_image = &document.images[0];
    assert_eq!(first_image.name, "pct00001.jpg");
    assert_eq!(first_image.width, Some(539));
    assert_eq!(first_image.height, Some(766));
    assert_eq!(first_image.secondary_width, Some(404));
    assert_eq!(first_image.secondary_height, Some(575));
}

#[test]
#[ignore = "실물 work/pct_a 필요(공개 저장소에 없음 · 있으면 --ignored 로)"]
fn real_docx_table_runs_carry_their_ten_point_size_while_body_runs_stay_default() {
    // 네이티브 저장본 `pct_a_source.HLT` 실측: 표 셀 문자는 문자모양
    // attr=0/font=10, attr=2/font=10 만 쓰고 본문은 font=12 다. DOCX 는 정확히 그
    // 셀 런에만 `<w:sz w:val="20"/>`(=10pt) 를 달아 두었다. 이미지 런의 sz=2 는
    // 글자가 없으므로 크기를 만들지 않는다.
    let path = support::repo_root().join("work/pct_a/diagnostics/pct_a_source.docx");
    let document = inspect_docx_path(&path).unwrap().document;

    for (index, cell) in document.cells.iter().enumerate() {
        for inline in &cell.inlines {
            assert!(
                matches!(inline, HmlInline::Text { size, .. } if *size == Some(10)),
                "cell {index} inline lost its 10pt size: {inline:?}"
            );
        }
    }

    let body_sizes: Vec<_> = document
        .paragraphs
        .iter()
        .filter(|paragraph| paragraph.table_id.is_none())
        .flat_map(|paragraph| paragraph.inlines.iter())
        .filter_map(|inline| match inline {
            HmlInline::Text { size, .. } => Some(*size),
            HmlInline::Image { .. } => None,
        })
        .collect();
    assert!(!body_sizes.is_empty());
    assert!(body_sizes.iter().all(Option::is_none));
}

#[test]
#[ignore = "실물 work/pct_a 필요(공개 저장소에 없음 · 있으면 --ignored 로)"]
fn centered_paragraphs_without_first_line_indent_take_the_native_line_spacing() {
    // 네이티브 저장본 `pct_a_source.HLT` 실측: 줄간격 160 문단모양
    // (가운데, 들여쓰기 0)을 쓰는 문단은 정확히 8건이고 -- 【발명의 설명】,【청구범위】,
    // 【요약서】,【도면】, 관련 출원, 발명의 분야, 정부 지원, 도면 문단 1건 -- DOCX 에서
    // `w:jc=center` 이면서 `w:ind firstLine` 이 없는 문단 8건과 1:1 대응한다. 가운데
    // 정렬이지만 들여쓰기 800 인 도면 문단 68건은 원본에서 280 이다.
    let path = support::repo_root().join("work/pct_a/diagnostics/pct_a_source.docx");
    let document = inspect_docx_path(&path).unwrap().document;

    let flat: Vec<_> = document
        .paragraphs
        .iter()
        .filter(|paragraph| paragraph.align == "center" && paragraph.indent_raw == 0)
        .collect();
    assert_eq!(flat.len(), 8);
    assert!(flat.iter().all(|paragraph| paragraph.lspace == 160));
    assert_eq!(flat[0].text, "【발명의 설명】");
    assert_eq!(flat[1].text, "관련 출원");
    assert_eq!(flat[4].text, "【청구범위】");

    let indented: Vec<_> = document
        .paragraphs
        .iter()
        .filter(|paragraph| paragraph.align == "center" && paragraph.indent_raw != 0)
        .collect();
    assert_eq!(indented.len(), 68);
    assert!(indented.iter().all(|paragraph| paragraph.lspace == 280));
}

/// 칸 그림이 글 줄보다 높으면 그 행 상자가 그림을 다 덮고 다음 행은 그림 아래에서 시작한다(겹쳐 그리지 않는다).
#[test]
fn a_table_row_grows_to_its_cell_picture_when_printed() {
    // 칸 그림 = Word 크기 40×30mm(글 한 줄 ≈ 5mm 보다 훨씬 높다).
    let xml = TABLE_DOCUMENT_XML.replace(
        r#"<w:pict><v:shape><v:imagedata r:id="rId4"/></v:shape></w:pict>"#,
        r#"<w:drawing><wp:inline xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing"><wp:extent cx="1440000" cy="1080000"/><a:graphic xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:graphicData><pic:pic xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:blipFill><a:blip r:embed="rId4"/></pic:blipFill></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing>"#,
    );
    let mut png = Vec::new();
    image::RgbImage::from_pixel(80, 60, image::Rgb([0, 0, 0]))
        .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    let parts = vec![
        ("word/document.xml", xml.as_bytes()),
        ("word/_rels/document.xml.rels", RELS_XML.as_bytes()),
        ("word/media/image1.png", png.as_slice()),
    ];
    let file = write_docx(&parts);
    let (document, payloads, _) = hlt_core::load_generation_input(file.path()).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let hlt = dir.path().join("표그림.HLT");
    hlt_core::save_generated_hlt_as_new(
        file.path(),
        &document,
        hlt_core::GenerationDialect::PctPatent,
        &payloads,
        &hlt,
        hlt_core::WriteOptions::default(),
    )
    .unwrap();
    let (_, inflated) = hlt_core::inflate_hlt(&hlt).unwrap();
    let inspected = hlt_core::inspect_path(&hlt, hlt_core::InspectOptions::default()).unwrap();
    let plan = hlt_core::page_plan(&inspected, &inflated, hlt_core::PrintOptions::default());
    let page = plan
        .pages
        .iter()
        .find(|page| !page.cells.is_empty())
        .unwrap();
    let image = page
        .images
        .iter()
        .find(|image| image.height > 50.0)
        .expect("칸 그림");
    let holder = page
        .cells
        .iter()
        .filter(|cell| cell.top <= image.top + 1.0 && image.top < cell.top + cell.height)
        .min_by(|a, b| a.height.total_cmp(&b.height))
        .expect("그림을 품은 칸");
    assert!(
        holder.top + holder.height >= image.top + image.height,
        "칸 {holder:?} 이 그림 {image:?} 을 덮는다"
    );
    let below = page
        .cells
        .iter()
        .filter(|cell| cell.top > holder.top + 1.0)
        .map(|cell| cell.top)
        .fold(f64::INFINITY, f64::min);
    assert!(
        below >= image.top + image.height,
        "다음 행 {below} 은 그림 아래"
    );
}

/// CP949 에 없는 글자: 대응표에 있으면 바꿔 굽고(목록을 낸다) · 없으면 그런 글자 전부를 들고 거부한다.
#[test]
fn word_characters_outside_cp949_are_substituted_or_listed() {
    let xml = TABLE_DOCUMENT_XML
        .replace("구성품 시험 결과", "5 \u{2212} 3 \u{00B5}m\u{00A0}값")
        .replace(">t-값<", ">café<");
    let parts = vec![
        ("word/document.xml", xml.as_bytes()),
        ("word/_rels/document.xml.rels", RELS_XML.as_bytes()),
        ("word/media/image1.png", PNG_1X1),
    ];
    let file = write_docx(&parts);
    let (document, _, substitutions) = hlt_core::load_generation_input(file.path()).unwrap();
    let pairs: Vec<(char, &str)> = substitutions
        .iter()
        .map(|item| (item.from, item.to.as_str()))
        .collect();
    assert_eq!(
        pairs,
        [
            ('\u{A0}', " "),
            ('\u{B5}', "\u{3BC}"),
            ('é', "e"),
            ('\u{2212}', "-")
        ]
    );
    let caption = document
        .paragraphs
        .iter()
        .find(|p| p.text.starts_with("5 "))
        .unwrap();
    assert_eq!(caption.text, "5 - 3 \u{3BC}m 값");
    let run_text: String = caption
        .inlines
        .iter()
        .filter_map(|inline| match inline {
            HmlInline::Text { text, .. } => Some(text.as_str()),
            HmlInline::Image { .. } => None,
        })
        .collect();
    assert_eq!(run_text, caption.text, "런 글도 같게 바뀐다");
    assert!(document.cells.iter().any(|cell| cell.text == "cafe"));

    // 대응표에 없는 글자 둘 → 둘 다 이름을 들고 거부.
    let xml = TABLE_DOCUMENT_XML.replace("구성품 시험 결과", "\u{1F600} \u{2603}");
    let parts = vec![
        ("word/document.xml", xml.as_bytes()),
        ("word/_rels/document.xml.rels", RELS_XML.as_bytes()),
        ("word/media/image1.png", PNG_1X1),
    ];
    let file = write_docx(&parts);
    let error = hlt_core::load_generation_input(file.path()).unwrap_err();
    assert_eq!(error.code, ErrorCode::Cp949Invalid);
    let chars = &error.details["chars"];
    assert!(
        chars.contains("U+1F600") && chars.contains("U+2603"),
        "{chars}"
    );
}

/// 확인 표 두 단계: 찾기(바꾸지 않음 · 종류별 횟수 · 앞뒤 글 · 제안) → 고른 대응대로 바꾸기.
#[test]
fn cp949_review_scans_then_applies_the_chosen_replacements() {
    let xml = TABLE_DOCUMENT_XML
        .replace("구성품 시험 결과", "10\u{2075} \u{2212} 3 \u{2212} 1")
        .replace(">t-값<", ">café<");
    let parts = vec![
        ("word/document.xml", xml.as_bytes()),
        ("word/_rels/document.xml.rels", RELS_XML.as_bytes()),
        ("word/media/image1.png", PNG_1X1),
    ];
    let file = write_docx(&parts);
    let (document, _) = hlt_core::load_generation_source(file.path()).unwrap();
    let findings = hlt_core::scan_cp949(&document);
    let rows: Vec<(char, Option<&str>, usize)> = findings
        .iter()
        .map(|item| (item.from, item.suggestion.as_deref(), item.count))
        .collect();
    // 첨자 ⁵ 는 대응표에 없다(None) · − 는 두 번(런과 문단 글을 두 번 세지 않는다).
    assert_eq!(
        rows,
        [
            ('é', Some("e"), 1),
            ('\u{2075}', None, 1),
            ('\u{2212}', Some("-"), 2)
        ]
    );
    assert!(
        findings[1].context.contains("10\u{2075} \u{2212} 3"),
        "{:?}",
        findings[1]
    );
    assert_eq!(findings[1].code, "U+2075");

    // 고르지 않은 대응 없는 글자(⁵)는 여전히 거부.
    let mut untouched = document.clone();
    assert!(hlt_core::make_cp949_safe(&mut untouched).is_err());
    // 고른 글이 CP949 밖이면 거부.
    let mut bad = document.clone();
    let error = hlt_core::apply_cp949(&mut bad, &[('\u{2075}', "\u{2076}".to_string())].into())
        .unwrap_err();
    assert_eq!(error.phase, "cp949_choice");

    // 고른 대응: ⁵ → ^5 · − → 대응표와 다른 ～ · é → 지움.
    let mut chosen = document.clone();
    let choices = [
        ('\u{2075}', "^5".to_string()),
        ('\u{2212}', "\u{FF5E}".to_string()),
        ('é', String::new()),
    ]
    .into();
    hlt_core::apply_cp949(&mut chosen, &choices).unwrap();
    let caption = chosen
        .paragraphs
        .iter()
        .find(|p| p.text.starts_with("10"))
        .unwrap();
    assert_eq!(caption.text, "10^5 \u{FF5E} 3 \u{FF5E} 1");
    assert!(chosen.cells.iter().any(|cell| cell.text == "caf"));
}

/// 워드에서 첫 줄만 두 단 넘게 들여쓴 문단 · 왼쪽 들여쓰기 문단: HLT 로 구워 다시 열어도 그 깊이가 남는다.
#[test]
fn word_indents_survive_the_hlt() {
    let xml = PARAGRAPH_DOCUMENT_XML.replace(
        r#"<w:ind w:firstLine="800"/></w:pPr><w:r><w:t>청구 내용"#,
        r#"<w:ind w:firstLine="1598"/></w:pPr><w:r><w:t>청구 내용"#,
    );
    let xml = xml.replace(
        "<w:ind w:firstLine=\"800\"/></w:pPr>\n <w:r><w:t xml:space=\"preserve\">일반",
        "<w:ind w:left=\"1280\" w:firstLine=\"800\"/></w:pPr>\n <w:r><w:t xml:space=\"preserve\">일반",
    );
    assert_eq!(xml.matches("w:left=").count(), 1);
    let mut png = Vec::new();
    image::RgbImage::from_pixel(8, 8, image::Rgb([0, 0, 0]))
        .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    let parts = vec![
        ("[Content_Types].xml", b"<Types/>".as_slice()),
        ("word/document.xml", xml.as_bytes()),
        ("word/_rels/document.xml.rels", RELS_XML.as_bytes()),
        ("word/media/image1.png", png.as_slice()),
    ];
    let file = write_docx(&parts);
    let (document, payloads, _) = hlt_core::load_generation_input(file.path()).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let hlt = dir.path().join("첫줄.HLT");
    hlt_core::save_generated_hlt_as_new(
        file.path(),
        &document,
        hlt_core::GenerationDialect::PatentSpecificationKo,
        &payloads,
        &hlt,
        hlt_core::WriteOptions::default(),
    )
    .unwrap();
    let (reopened, _, _) = hlt_core::load_generation_input(&hlt).unwrap();
    let indent = |text: &str| {
        reopened
            .paragraphs
            .iter()
            .find(|p| p.text.contains(text))
            .map(|p| (p.indent_raw, p.lmargin_raw))
            .unwrap()
    };
    assert_eq!(indent("청구 내용"), (1998, 0));
    assert_eq!(indent("시험 발명"), (800, 0));
    // 워드의 왼쪽 들여쓰기(w:left · 「들여쓰기 늘리기」)는 문단 전체 여백으로 온다.
    assert_eq!(indent("일반"), (800, 1600));
}

/// 원문 창은 글만 읽는다 — 해독 못 하는 그림(EMF 등)이나 그림 관계 때문에 실패하지 않는다.
/// 「HLT 만들기」의 `inspect_docx_path` 는 종전대로 그림을 해독하고 실패하면 거절한다.
#[test]
fn text_only_read_skips_undecodable_pictures_but_hlt_build_still_rejects_them() {
    const DOC: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"
 xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"
 xmlns:v="urn:schemas-microsoft-com:vml"><w:body>
<w:p><w:r><w:t xml:space="preserve">그림 앞 </w:t></w:r><w:r><w:pict><v:shape><v:imagedata r:id="rId9"/></v:shape></w:pict></w:r><w:r><w:t xml:space="preserve"> 그림 뒤</w:t></w:r></w:p>
<w:p><w:r><w:t>보통 문단</w:t></w:r></w:p>
</w:body></w:document>"#;
    const RELS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
<Relationship Id="rId9" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/image1.emf"/>
</Relationships>"#;
    let file = write_docx(&[
        ("[Content_Types].xml", b"<Types/>"),
        ("word/document.xml", DOC.as_bytes()),
        ("word/_rels/document.xml.rels", RELS.as_bytes()),
        (
            "word/media/image1.emf",
            b"\x01\x00\x00\x00not a decodable picture",
        ),
    ]);

    let texts = hlt_core::docx_paragraph_texts(file.path()).unwrap();
    assert_eq!(
        texts,
        vec!["그림 앞  그림 뒤".to_string(), "보통 문단".to_string()]
    );

    let error = inspect_docx_path(file.path()).unwrap_err();
    assert_eq!(error.code, ErrorCode::StructureInvalid);
    assert_eq!(error.phase, "docx_relationships");
    // 화면이 알아볼 수 있게: 읽지 못하는 그림이라는 한국어 안내 + 화면 · 폴더 일괄 표가 고르는 까닭.
    assert!(
        error.message.contains("읽지 못하는 그림"),
        "{}",
        error.message
    );
    assert_eq!(
        error.details.get("reason").map(String::as_str),
        Some("picture_unreadable")
    );

    // 그림 파트가 아예 없어도(관계만 남음) 글은 나온다.
    let missing = write_docx(&[
        ("[Content_Types].xml", b"<Types/>"),
        ("word/document.xml", DOC.as_bytes()),
        ("word/_rels/document.xml.rels", RELS.as_bytes()),
    ]);
    assert_eq!(
        hlt_core::docx_paragraph_texts(missing.path())
            .unwrap()
            .len(),
        2
    );
}

/// 출원서 서식이지만 들여쓰기 · 양쪽 정렬이 빠진 워드 원고는 불러올 때 본문에 표준 모양을 입힌다
/// (사용자 요청 2026-11-23). 표제 · 가운데 정렬 · 왼쪽 여백 · 표는 그대로 둔다.
const BARE_FORM_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"
 xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"
 xmlns:v="urn:schemas-microsoft-com:vml"><w:body>
<w:p><w:r><w:t>【발명의 설명】</w:t></w:r></w:p>
<w:p><w:r><w:t>【발명의 명칭】</w:t></w:r></w:p>
<w:p><w:pPr><w:jc w:val="left"/></w:pPr><w:r><w:t>맨 문단</w:t></w:r></w:p>
<w:p><w:r><w:t>【기술분야】</w:t></w:r></w:p>
<w:p><w:r><w:t>정렬 없는 문단</w:t></w:r></w:p>
<w:p><w:pPr><w:jc w:val="left"/><w:ind w:firstLine="400"/></w:pPr><w:r><w:t>왼쪽 들여쓴 문단</w:t></w:r></w:p>
<w:p><w:pPr><w:ind w:left="1280"/></w:pPr><w:r><w:t>여백 문단</w:t></w:r></w:p>
<w:p><w:pPr><w:jc w:val="center"/></w:pPr><w:r><w:t>가운데 문단</w:t></w:r></w:p>
<w:p><w:pPr><w:jc w:val="right"/></w:pPr><w:r><w:t>오른쪽 문단</w:t></w:r></w:p>
<w:p><w:pPr><w:jc w:val="left"/></w:pPr><w:r><w:pict><v:shape><v:imagedata r:id="rId4"/></v:shape></w:pict></w:r></w:p>
<w:p><w:r><w:t>【청구범위】</w:t></w:r></w:p>
<w:p><w:r><w:t>【청구항 1】</w:t></w:r></w:p>
<w:p><w:pPr><w:jc w:val="left"/></w:pPr><w:r><w:t>청구 내용</w:t></w:r></w:p>
</w:body></w:document>"#;

fn bare_docx(xml: &str) -> (tempfile::NamedTempFile, Vec<u8>) {
    let mut png = Vec::new();
    image::RgbImage::from_pixel(8, 8, image::Rgb([0, 0, 0]))
        .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    let parts = vec![
        ("[Content_Types].xml", b"<Types/>".as_slice()),
        ("word/document.xml", xml.as_bytes()),
        ("word/_rels/document.xml.rels", RELS_XML.as_bytes()),
        ("word/media/image1.png", png.as_slice()),
    ];
    (write_docx(&parts), png)
}

#[test]
fn bare_kipo_form_docx_gets_standard_indent_and_justify_on_import() {
    let (file, _) = bare_docx(BARE_FORM_XML);
    let (document, payloads, _) = hlt_core::load_generation_input(file.path()).unwrap();
    let shape = |text: &str| {
        document
            .paragraphs
            .iter()
            .find(|p| p.text == text)
            .map(|p| (p.align.as_str(), p.indent_raw, p.lmargin_raw))
            .unwrap_or_else(|| panic!("{text}"))
    };
    let indent = hlt_core::KIPO_BODY_INDENT_RAW;
    assert_eq!(shape("맨 문단"), ("justified", indent, 0));
    assert_eq!(shape("정렬 없는 문단"), ("justified", indent, 0));
    assert_eq!(shape("청구 내용"), ("justified", indent, 0));
    // 이미 들여쓴 값 · 왼쪽 여백은 지키고 정렬만 맞춘다.
    assert_eq!(shape("왼쪽 들여쓴 문단"), ("justified", 500, 0));
    assert_eq!(shape("여백 문단"), ("justified", 0, 1600));
    // 가운데 · 오른쪽 · 표제는 그대로.
    assert_eq!(shape("가운데 문단"), ("center", 0, 0));
    assert_eq!(shape("오른쪽 문단"), ("right", 0, 0));
    assert_eq!(shape("【청구항 1】").1, 0);
    // 그림만 든 문단은 들여쓰기만(KIPO XML 처럼 왼쪽 정렬 유지).
    let picture = document
        .paragraphs
        .iter()
        .find(|p| !p.image_ids.is_empty())
        .unwrap();
    assert_eq!(
        (picture.align.as_str(), picture.indent_raw),
        ("left", indent)
    );

    // HLT 로 구워 다시 읽어도 본문 첫 줄 들여쓰기(파일 값 800)가 남는다.
    let dir = tempfile::tempdir().unwrap();
    let hlt = dir.path().join("서식.HLT");
    hlt_core::save_generated_hlt_as_new(
        file.path(),
        &document,
        hlt_core::GenerationDialect::PatentSpecificationKo,
        &payloads,
        &hlt,
        hlt_core::WriteOptions::default(),
    )
    .unwrap();
    let (reopened, _, _) = hlt_core::load_generation_input(&hlt).unwrap();
    let reopened_shape = |text: &str| {
        reopened
            .paragraphs
            .iter()
            .find(|p| p.text == text)
            .map(|p| (p.align.clone(), p.indent_raw))
            .unwrap()
    };
    assert_eq!(reopened_shape("맨 문단"), ("justified".to_string(), 800));
    assert_eq!(reopened_shape("청구 내용"), ("justified".to_string(), 800));
}

#[test]
fn docx_without_kipo_headings_keeps_its_own_layout() {
    let xml = BARE_FORM_XML
        .replace("<w:p><w:r><w:t>【발명의 설명】</w:t></w:r></w:p>", "")
        .replace("<w:p><w:r><w:t>【발명의 명칭】</w:t></w:r></w:p>", "")
        .replace("<w:p><w:r><w:t>【기술분야】</w:t></w:r></w:p>", "")
        .replace("<w:p><w:r><w:t>【청구범위】</w:t></w:r></w:p>", "");
    let (file, _) = bare_docx(&xml);
    let (document, _, _) = hlt_core::load_generation_input(file.path()).unwrap();
    let plain = document
        .paragraphs
        .iter()
        .find(|p| p.text == "맨 문단")
        .unwrap();
    assert_eq!((plain.align.as_str(), plain.indent_raw), ("left", 0));
}

/// 본문 조각을 최소 워드 한 벌로 — 그림 관계 `rId4` 하나(8×8 PNG).
fn body_docx(body: &str) -> tempfile::NamedTempFile {
    body_docx_with(body, &[])
}

fn body_docx_with(body: &str, extra: &[(&str, &str)]) -> tempfile::NamedTempFile {
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"
 xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"
 xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math"
 xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006"
 xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing"
 xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"
 xmlns:wpg="http://schemas.microsoft.com/office/word/2010/wordprocessingGroup"
 xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"
 xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart"
 xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture"
 xmlns:v="urn:schemas-microsoft-com:vml"><w:body>{body}</w:body></w:document>"#
    );
    let (_, png) = bare_docx(&xml);
    let mut parts = vec![
        ("[Content_Types].xml", b"<Types/>".as_slice()),
        ("word/document.xml", xml.as_bytes()),
        ("word/_rels/document.xml.rels", RELS_XML.as_bytes()),
        ("word/media/image1.png", png.as_slice()),
    ];
    parts.extend(extra.iter().map(|(name, xml)| (*name, xml.as_bytes())));
    write_docx(&parts)
}

fn read_texts(file: &tempfile::NamedTempFile) -> Vec<String> {
    inspect_docx_path(file.path())
        .unwrap()
        .document
        .paragraphs
        .into_iter()
        .map(|paragraph| paragraph.text)
        .collect()
}

/// 거절한 까닭 · 문단 자리.
fn refusal(file: &tempfile::NamedTempFile) -> (String, String) {
    let error = inspect_docx_path(file.path()).unwrap_err();
    assert_eq!(error.code, ErrorCode::StructureInvalid);
    assert_eq!(error.phase, "docx_document");
    assert!(
        error.message.contains(&error.details["place"]),
        "{}",
        error.message
    );
    (
        error.details["reason"].clone(),
        error.details["place"].clone(),
    )
}

/// 추적된 변경: HLT 로는 까닭을 들어 거절하고(옮긴 글은 두 번 들어왔다), 글만 견주는 길은 적용한 마지막 모습으로 읽는다.
#[test]
fn tracked_changes_are_refused_with_a_reason_but_read_only_uses_see_the_final_text() {
    let moved = r#"<w:p><w:r><w:t>첫 문단</w:t></w:r></w:p>
<w:p><w:moveFrom w:id="1"><w:r><w:t>옮긴 문장.</w:t></w:r></w:moveFrom><w:r><w:t>사이 글.</w:t></w:r><w:moveTo w:id="2"><w:r><w:t>옮긴 문장.</w:t></w:r></w:moveTo></w:p>"#;
    let edited = r#"<w:p><w:r><w:t xml:space="preserve">길이는 </w:t></w:r><w:del w:id="1"><w:r><w:delText>1</w:delText></w:r></w:del><w:ins w:id="2"><w:r><w:t>2</w:t></w:r></w:ins><w:r><w:t> mm</w:t></w:r></w:p>"#;
    for (body, place, last) in [
        (moved, "옮긴 문장.사이 글.옮긴 문장.", "사이 글.옮긴 문장."),
        (edited, "길이는 2 mm", "길이는 2 mm"),
    ] {
        let file = body_docx(body);
        assert_eq!(
            refusal(&file),
            ("tracked_changes".to_string(), format!("「{place}」 문단"))
        );
        let texts = hlt_core::docx_paragraph_texts(file.path()).unwrap();
        assert_eq!(texts.last().unwrap(), last);
        let baseline = hlt_core::docx_baseline(file.path()).unwrap();
        assert_eq!(baseline.last().unwrap().text, last);
        let source = hlt_core::source_paragraphs(file.path()).unwrap();
        assert_eq!(source.last().unwrap().text, last);
    }

    // 문단 기호만 추적된 문서(`pPr/rPr/ins`)는 글이 온전하므로 그대로 받는다.
    let mark = body_docx(
        r#"<w:p><w:pPr><w:rPr><w:ins w:id="1"/></w:rPr></w:pPr><w:r><w:t>온전한 문단</w:t></w:r></w:p>"#,
    );
    assert_eq!(read_texts(&mark), ["온전한 문단"]);
}

/// 구조가 있는 수식은 글자만 이으면 다른 식이 된다 — 거절한다. 글자뿐인 수식은 글로 받고, 글만 읽는 길은 표시를 남긴다.
#[test]
fn structured_equations_are_refused_and_plain_ones_stay_text() {
    let run = |text: &str| format!("<m:r><m:t>{text}</m:t></m:r>");
    let fraction = format!(
        "<w:p><w:r><w:t>수학식 앞 문단</w:t></w:r></w:p>\
         <w:p><m:oMathPara><m:oMath>{}<m:f><m:num>{}</m:num><m:den>{}</m:den></m:f></m:oMath></m:oMathPara></w:p>",
        run("x="),
        run("a+1"),
        run("b")
    );
    let file = body_docx(&fraction);
    assert_eq!(
        refusal(&file),
        ("equation".to_string(), "「x=a+1b」 문단".to_string())
    );
    assert_eq!(
        hlt_core::docx_paragraph_texts(file.path()).unwrap(),
        ["수학식 앞 문단", "[수식]"]
    );

    // 책갈피 · 맞춤법 표시가 끼어도 글자뿐인 수식이다(워드는 마지막 고친 자리에 `_GoBack` 책갈피를 넣는다).
    let plain = body_docx(&format!(
        r#"<w:p><w:r><w:t xml:space="preserve">여기서 </w:t></w:r><m:oMath>{}<w:bookmarkStart w:id="0" w:name="_GoBack"/><w:bookmarkEnd w:id="0"/><w:proofErr w:type="spellStart"/>{}</m:oMath><w:r><w:t>이다.</w:t></w:r></w:p>"#,
        run("n="),
        run("3")
    ));
    assert_eq!(read_texts(&plain), ["여기서 n=3이다."]);

    // 글줄 안의 첨자뿐인 수식은 첨자 서식으로 받는다. 첨자 안에 다시 구조가 있거나 따로 놓인 수식이면 거절한다.
    let script = |tag: &str, inner: &str| {
        format!("<m:{tag}><m:{tag}Pr><m:ctrlPr><w:rPr/></m:ctrlPr></m:{tag}Pr>{inner}</m:{tag}>")
    };
    let part = |tag: &str, inner: &str| format!("<m:{tag}>{inner}</m:{tag}>");
    let both = script(
        "sSubSup",
        &[
            part("e", &run("T")),
            part("sub", &run("1")),
            part("sup", &run("2")),
        ]
        .concat(),
    );
    let inline = body_docx(&format!(
        r#"<w:p><w:r><w:t xml:space="preserve">온도 </w:t></w:r><m:oMath>{both}{}</m:oMath><w:r><w:t>이다.</w:t></w:r></w:p>"#,
        run("=3")
    ));
    let document = inspect_docx_path(inline.path()).unwrap().document;
    let pieces: Vec<(&str, &[CharacterFormat])> = document.paragraphs[0]
        .inlines
        .iter()
        .map(|inline| match inline {
            HmlInline::Text { text, formats, .. } => (text.as_str(), formats.as_slice()),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(
        pieces,
        [
            ("온도 T", &[][..]),
            ("1", &[CharacterFormat::Subscript][..]),
            ("2", &[CharacterFormat::Superscript][..]),
            ("=3이다.", &[][..]),
        ]
    );
    let nested = script("sSup", &[part("e", &both), part("sup", &run("2"))].concat());
    for body in [
        format!("<m:oMath>{nested}</m:oMath>"),
        format!("<m:oMathPara><m:oMath>{both}</m:oMath></m:oMathPara>"),
    ] {
        assert_eq!(
            refusal(&body_docx(&format!("<w:p>{body}</w:p>"))).0,
            "equation"
        );
    }

    // 문단 밖에 놓인 수식도 조용히 빠지지 않는다. 글만 읽는 길은 그대로 넘어간다.
    let outside = body_docx(&format!(
        "<w:p><w:r><w:t>앞 문단</w:t></w:r></w:p><m:oMathPara><m:oMath>{}</m:oMath></m:oMathPara>",
        run("a=b")
    ));
    assert_eq!(
        refusal(&outside),
        ("equation".to_string(), "「a=b」 문단".to_string())
    );
    assert_eq!(
        hlt_core::docx_paragraph_texts(outside.path()).unwrap(),
        ["앞 문단"]
    );
}

/// 표 한 칸(`cell` = 칸 안 문단들)짜리 문서.
fn one_cell_docx(cell: &str) -> tempfile::NamedTempFile {
    body_docx(&format!(
        r#"<w:p><w:r><w:t>【발명의 설명】</w:t></w:r></w:p><w:tbl><w:tblGrid><w:gridCol w:w="4000"/></w:tblGrid><w:tr><w:tc>{cell}</w:tc></w:tr></w:tbl><w:p/>"#
    ))
}

fn only_cell(file: &tempfile::NamedTempFile) -> hlt_core::HmlCell {
    let mut cells = inspect_docx_path(file.path()).unwrap().document.cells;
    assert_eq!(cells.len(), 1);
    cells.remove(0)
}

/// 칸 안의 여러 문단은 빈칸 하나로 잇는다 — 붙여 쓰면 「10」「20」이 「1020」이 된다.
#[test]
fn paragraphs_of_one_cell_are_joined_with_one_space() {
    let p = |text: &str| {
        format!(
            r#"<w:p><w:r><w:rPr><w:sz w:val="20"/></w:rPr><w:t xml:space="preserve">{text}</w:t></w:r></w:p>"#
        )
    };
    let picture =
        r#"<w:p><w:r><w:pict><v:shape><v:imagedata r:id="rId4"/></v:shape></w:pict></w:r></w:p>"#;
    let cell = only_cell(&one_cell_docx(&[p("10"), p("20")].concat()));
    assert_eq!(cell.text, "10 20");
    assert!(
        matches!(&cell.inlines[..], [HmlInline::Text { size: Some(10), .. }]),
        "빈칸도 앞 글자 크기: {:?}",
        cell.inlines
    );
    // 이미 빈칸이 있거나 빈 문단이면 더 넣지 않는다 · 그림 옆에도 넣지 않는다.
    for (paragraphs, text) in [
        (vec![p("하나 "), p("둘")], "하나 둘"),
        (vec![p("하나"), "<w:p/>".to_string(), p("둘")], "하나 둘"),
        (vec![p("하나"), "<w:p/>".to_string()], "하나"),
        (vec![p("앞"), picture.to_string(), p("뒤")], "앞뒤"),
    ] {
        let cell = only_cell(&one_cell_docx(&paragraphs.concat()));
        assert_eq!(cell.text, text);
        assert_eq!(cell.image_ids.len(), usize::from(text == "앞뒤"));
    }
}

/// 줄 안 요소: 붙임표 · 기호는 글자로, 선택적 하이픈은 없는 것으로.
#[test]
fn hyphens_and_symbols_inside_a_run_are_kept() {
    let sym = |font: &str, code: &str| format!(r#"<w:sym w:font="{font}" w:char="{code}"/>"#);
    let file = body_docx(&format!(
        r#"<w:p><w:r><w:t>1</w:t><w:noBreakHyphen/><w:t>5 mm</w:t></w:r></w:p>
<w:p><w:r><w:t>반도</w:t><w:softHyphen/><w:t>체</w:t></w:r></w:p>
<w:p><w:r><w:t>25</w:t>{}<w:t xml:space="preserve">C, T </w:t>{}<w:t> 10, </w:t>{}{}{}</w:r></w:p>
<w:p><w:r><w:t>가</w:t>{}<w:t>나</w:t></w:r></w:p>"#,
        sym("Symbol", "F0B0"),
        sym("Symbol", "F0B3"),
        sym("Symbol", "F061"),
        sym("Symbol", "F06D"),
        sym("Symbol", "F0E5"),
        sym("Wingdings", "F0E0"),
    ));
    assert_eq!(
        read_texts(&file),
        ["1-5 mm", "반도체", "25°C, T ≥ 10, αμ∑", "가→나"]
    );

    // 기호 글꼴로 친 글자 — 그대로 읽으면 「10 μm」이 「10 mm」가 된다. 한글은 기호 글꼴로 그리지 않는다.
    let typed = |font: &str, text: &str| {
        format!(
            r#"<w:r><w:rPr><w:rFonts w:ascii="{font}" w:hAnsi="{font}"/></w:rPr><w:t xml:space="preserve">{text}</w:t></w:r>"#
        )
    };
    let file = body_docx(&format!(
        r#"<w:p><w:r><w:t xml:space="preserve">두께 10 </w:t></w:r>{}<w:r><w:t>m</w:t></w:r></w:p><w:p>{}</w:p><w:p>{}</w:p>"#,
        typed("Symbol", "m"),
        typed("Symbol", "\u{f044}T 가"),
        typed("Arial", "m"),
    ));
    assert_eq!(read_texts(&file), ["두께 10 μm", "ΔΤ 가", "m"]);
    let file = body_docx(&format!("<w:p>{}</w:p>", typed("Wingdings", "l")));
    assert_eq!(refusal(&file).0, "symbol_unknown");

    // 모르는 기호: 굽는 길은 까닭과 자리를 들어 거절하고, 글만 읽는 길은 표시를 남긴다.
    let unknown = body_docx(&format!(
        r#"<w:p><w:r><w:t>확인</w:t>{}<w:t>란</w:t></w:r></w:p>"#,
        sym("Wingdings", "F0FC")
    ));
    assert_eq!(
        refusal(&unknown),
        ("symbol_unknown".to_string(), "「확인란」 문단".to_string())
    );
    assert_eq!(
        hlt_core::docx_paragraph_texts(unknown.path()).unwrap(),
        ["확인[기호]란"]
    );
}

/// 문단 안 줄바꿈: 이어 붙이지 않고 문단을 나눈다(한글 입력과 같다). 앞뒤 줄바꿈은 빈 문단을 만들지 않는다.
#[test]
fn soft_line_breaks_split_the_paragraph() {
    let file = body_docx(
        r#"<w:p><w:r><w:t>【청구범위】</w:t></w:r></w:p>
<w:p><w:pPr><w:jc w:val="center"/><w:ind w:firstLine="800"/></w:pPr><w:r><w:br/><w:t>【청구항 1】</w:t><w:br/><w:br/><w:t>A;</w:t></w:r><w:r><w:cr/><w:t>B</w:t><w:br w:type="textWrapping"/></w:r></w:p>
<w:p><w:r><w:br/></w:r></w:p>
<w:p><w:r><w:t>【발명을 실시하기 위한</w:t><w:br/><w:t>구체적인 내용】</w:t></w:r></w:p>"#,
    );
    let result = inspect_docx_path(file.path()).unwrap();
    let document = &result.document;
    let texts: Vec<&str> = document
        .paragraphs
        .iter()
        .map(|p| p.text.as_str())
        .collect();
    assert_eq!(
        texts,
        [
            "【청구범위】",
            "【청구항 1】",
            "A;",
            "B",
            "",
            "【발명을 실시하기 위한 구체적인 내용】"
        ]
    );
    assert_eq!(document.sections[1].title, "【청구항 1】");
    assert_eq!(document.sections[1].paragraph_ids.len(), 4);
    for paragraph in &document.paragraphs[1..4] {
        assert_eq!(
            (paragraph.align.as_str(), paragraph.indent_raw),
            ("center", 1000)
        );
    }
}

/// 명칭과 표 제목은 한 문단짜리 자리다 — 줄을 바꿔 써도 나누지 않는다(나누면 제출 XML 에 한 줄만 실린다).
#[test]
fn line_breaks_in_a_title_do_not_split_it() {
    let p = |lines: &[&str]| {
        let lines: Vec<String> = lines.iter().map(|x| format!("<w:t>{x}</w:t>")).collect();
        format!("<w:p><w:r>{}</w:r></w:p>", lines.join("<w:br/>"))
    };
    let table = r#"<w:tbl><w:tblGrid><w:gridCol w:w="4000"/></w:tblGrid><w:tr><w:tc><w:p/></w:tc></w:tr></w:tbl>"#;
    for (body, texts) in [
        (
            p(&["【발명의 명칭】"]) + &p(&["표시 장치 및", "그 제조 방법", "{DISPLAY", "DEVICE}"]),
            vec![
                "【발명의 명칭】",
                "표시 장치 및 그 제조 방법{DISPLAY DEVICE}",
            ],
        ),
        (
            p(&[
                "【고안의 명칭】",
                "걸이",
                "{HANGER}",
                "【기술분야】",
                "하나",
                "둘",
            ]),
            vec![
                "【고안의 명칭】",
                "걸이{HANGER}",
                "【기술분야】",
                "하나",
                "둘",
            ],
        ),
        (
            p(&["【표 1】"])
                + &p(&["물성 시험", "(단위: mm)"])
                + table
                + &p(&["【표 2】", "가", "나"]),
            vec!["【표 1】", "물성 시험 (단위: mm)", "【표 2】", "가 나"],
        ),
    ] {
        assert_eq!(read_texts(&body_docx(&body)), texts);
    }
}

/// 쪽 나누기는 글 한가운데 있을 때만 문단을 나눈다. 쪽 나눔 기록은 워드 문단 차례로 센다.
#[test]
fn a_page_break_splits_only_between_text() {
    let file = body_docx(
        r#"<w:p><w:r><w:t>하나</w:t><w:br/><w:t>둘</w:t></w:r></w:p>
<w:p><w:r><w:t>앞</w:t><w:br w:type="page"/><w:t>뒤</w:t></w:r></w:p>
<w:p><w:r><w:br w:type="page"/><w:t>【청구범위】</w:t></w:r></w:p>
<w:p><w:r><w:t>끝</w:t><w:br w:type="page"/></w:r></w:p>"#,
    );
    let result = inspect_docx_path(file.path()).unwrap();
    let texts: Vec<&str> = result
        .document
        .paragraphs
        .iter()
        .map(|p| p.text.as_str())
        .collect();
    assert_eq!(texts, ["하나", "둘", "앞", "뒤", "【청구범위】", "끝"]);
    let breaks: Vec<(u32, &str)> = result
        .page_breaks
        .iter()
        .map(|at| {
            (
                at.body_paragraph_index,
                at.semantic_paragraph_id.as_deref().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        breaks,
        [(2, "paragraph:3"), (3, "paragraph:5"), (4, "paragraph:6")]
    );
}

/// 칸 안 줄바꿈은 빈칸 하나 · 표 꼬리의 줄바꿈은 첫 줄만 꼬리로 두고 나머지는 보통 문단.
#[test]
fn line_breaks_in_a_cell_and_in_a_table_tail() {
    let cell = only_cell(&one_cell_docx(
        "<w:p><w:r><w:t>10</w:t><w:br/><w:t>20</w:t><w:br/></w:r></w:p>",
    ));
    assert_eq!(cell.text, "10 20");

    let file = body_docx(
        r#"<w:p><w:r><w:t>【발명의 설명】</w:t></w:r></w:p><w:tbl><w:tblGrid><w:gridCol w:w="4000"/></w:tblGrid><w:tr><w:tc><w:p/></w:tc></w:tr></w:tbl>
<w:p><w:r><w:t>【표 2】</w:t><w:br/><w:t>표 2 제목</w:t></w:r></w:p>"#,
    );
    let document = inspect_docx_path(file.path()).unwrap().document;
    assert_eq!(document.paragraphs.len(), 3);
    assert_eq!(document.paragraphs[1].tail_text, "【표 2】");
    assert!(document.paragraphs[1].table_id.is_some());
    assert_eq!(document.paragraphs[2].text, "표 2 제목");
    assert_eq!(document.paragraphs[2].table_id, None);
}

/// 콘텐츠 컨트롤 · customXml 그릇 안의 문단 · 표 · 행 · 칸도 읽는다. 차례(목차)는 본문이 아니라 뺀다.
#[test]
fn content_control_containers_are_unwrapped_at_every_level() {
    let p = |text: &str| format!("<w:p><w:r><w:t>{text}</w:t></w:r></w:p>");
    let sdt = |content: &str| {
        format!(
            "<w:sdt><w:sdtPr><w:id w:val=\"1\"/></w:sdtPr><w:sdtContent>{content}</w:sdtContent></w:sdt>"
        )
    };
    let cell = |content: &str| format!("<w:tc>{content}</w:tc>");
    let toc = r#"<w:sdt><w:sdtPr><w:docPartObj><w:docPartGallery w:val="Table of Contents"/></w:docPartObj></w:sdtPr><w:sdtContent><w:p><w:r><w:t>차례 1</w:t></w:r></w:p></w:sdtContent></w:sdt>"#;
    let table = format!(
        r#"<w:tbl><w:tblGrid><w:gridCol w:w="2000"/><w:gridCol w:w="2000"/></w:tblGrid><w:tr>{}{}</w:tr>{}</w:tbl>"#,
        cell(&sdt(&p("칸 안"))),
        sdt(&cell(&p("칸째"))),
        sdt(&format!(
            "<w:tr>{}{}</w:tr>",
            cell(&p("행째 1")),
            cell(&p("행째 2"))
        )),
    );
    let file = body_docx(&format!(
        "{}{toc}{}<w:customXml>{}</w:customXml><mc:AlternateContent><mc:Choice/><mc:Fallback>{}</mc:Fallback></mc:AlternateContent>{}{}",
        p("【발명의 설명】"),
        sdt(&sdt(&p("콘텐츠 컨트롤 안 문단."))),
        p("customXml 안 문단."),
        p("두 벌 가운데 하나."),
        sdt(&table),
        sdt(&p("표 뒤 글.")),
    ));
    let document = inspect_docx_path(file.path()).unwrap().document;
    let texts: Vec<&str> = document
        .paragraphs
        .iter()
        .map(|p| p.text.as_str())
        .collect();
    assert_eq!(
        texts,
        [
            "【발명의 설명】",
            "콘텐츠 컨트롤 안 문단.",
            "customXml 안 문단.",
            "두 벌 가운데 하나.",
            "표 뒤 글."
        ]
    );
    assert_eq!(document.paragraphs[4].tail_text, "표 뒤 글.");
    let cells: Vec<&str> = document.cells.iter().map(|c| c.text.as_str()).collect();
    assert_eq!(cells, ["칸 안", "칸째", "행째 1", "행째 2"]);
}

/// 표 안의 표는 글(과 그림)을 바깥 칸에 빈칸으로 이어 남긴다.
#[test]
fn a_nested_table_keeps_its_text_in_the_outer_cell() {
    let p = |text: &str| format!("<w:p><w:r><w:t>{text}</w:t></w:r></w:p>");
    let nested = format!(
        r#"{}<w:tbl><w:tblGrid><w:gridCol w:w="1000"/><w:gridCol w:w="1000"/></w:tblGrid><w:tr><w:tc>{}</w:tc><w:tc>{}</w:tc></w:tr><w:tr><w:tc>{}</w:tc><w:tc><w:p><w:r><w:pict><v:shape><v:imagedata r:id="rId4"/></v:shape></w:pict></w:r></w:p></w:tc></w:tr></w:tbl><w:p/>"#,
        p("x"),
        p("10"),
        p("20"),
        p("30")
    );
    let cell = only_cell(&one_cell_docx(&nested));
    assert_eq!(cell.text, "x 10 20 30");
    assert_eq!(cell.image_ids.len(), 1);
}

/// 블록 자리의 추적된 변경도 거절한다. 글만 읽는 길은 새로 읽게 된 그릇 안의 낯선 표 · 모양 값으로 실패하지 않는다.
#[test]
fn block_level_changes_are_refused_and_read_only_uses_never_start_failing() {
    let tracked = body_docx("<w:ins w:id=\"1\"><w:p><w:r><w:t>넣은 문단</w:t></w:r></w:p></w:ins>");
    assert_eq!(
        refusal(&tracked),
        (
            "tracked_changes".to_string(),
            "「넣은 문단」 문단".to_string()
        )
    );
    assert_eq!(
        hlt_core::docx_paragraph_texts(tracked.path()).unwrap(),
        ["넣은 문단"]
    );

    let odd = body_docx(
        r#"<w:sdt><w:sdtContent><w:p><w:pPr><w:ind w:firstLine="1.5cm"/></w:pPr><w:r><w:t>모양 값이 낯선 문단</w:t></w:r></w:p>
<w:tbl><w:tblPr><w:tblInd w:w="5%"/></w:tblPr><w:tblGrid><w:gridCol w:w="1000"/></w:tblGrid><w:tr><w:tc><w:p/></w:tc><w:tc><w:p/></w:tc></w:tr></w:tbl>
<w:p><w:r><w:t>꼬리</w:t></w:r></w:p>
<w:p><w:r><w:drawing><a:blip r:link="rId77"/></w:drawing></w:r></w:p></w:sdtContent></w:sdt>"#,
    );
    assert!(inspect_docx_path(odd.path()).is_err());
    assert_eq!(
        hlt_core::docx_paragraph_texts(odd.path()).unwrap(),
        ["모양 값이 낯선 문단", "꼬리", ""]
    );
    let baseline = hlt_core::docx_baseline(odd.path()).unwrap();
    let objects: Vec<bool> = baseline.iter().map(|p| p.has_objects).collect();
    assert_eq!(objects, [false, true, true]);
}

/// 묶은 그림은 같은 그림이 두 벌(Choice · Fallback) 들어 있다 — 한 번만 가져온다. Choice 에 그림이 없으면 Fallback 을 쓴다.
#[test]
fn grouped_pictures_are_imported_once() {
    let drawing = |inside: &str| {
        format!(
            r#"<w:drawing><wp:inline><wp:extent cx="1800000" cy="3600000"/><a:graphic><a:graphicData>{inside}</a:graphicData></a:graphic></wp:inline></w:drawing>"#
        )
    };
    let blip = r#"<pic:pic><pic:blipFill><a:blip r:embed="rId4"/></pic:blipFill></pic:pic>"#;
    let vml =
        r#"<w:pict><v:group><v:shape><v:imagedata r:id="rId4"/></v:shape></v:group></w:pict>"#;
    let alternate = |choice: &str, fallback: &str| {
        format!(
            r#"<mc:AlternateContent><mc:Choice Requires="wpg">{choice}</mc:Choice><mc:Fallback>{fallback}</mc:Fallback></mc:AlternateContent>"#
        )
    };
    let group = alternate(&drawing(&format!("<wpg:wgp>{blip}</wpg:wgp>")), vml);
    let ink = alternate(&drawing("<w14:contentPart xmlns:w14=\"x\"/>"), vml);
    let inside = drawing(&alternate(blip, blip));
    for (name, body, width) in [
        ("런 안", format!("<w:p><w:r>{group}</w:r></w:p>"), 177),
        (
            "런 밖",
            format!(
                "<w:p>{}</w:p>",
                alternate(
                    &format!("<w:r>{}</w:r>", drawing(blip)),
                    &format!("<w:r>{vml}</w:r>")
                )
            ),
            177,
        ),
        (
            "그림 개체 안",
            format!("<w:p><w:r>{inside}</w:r></w:p>"),
            177,
        ),
        // 잉크: Choice 에는 그림이 없다(크기는 Fallback 의 화소 비율로).
        ("잉크", format!("<w:p><w:r>{ink}</w:r></w:p>"), 539),
    ] {
        let document = inspect_docx_path(body_docx(&body).path()).unwrap().document;
        assert_eq!(document.paragraphs[0].image_ids, ["image:0"], "{name}");
        assert_eq!(document.images.len(), 1, "{name}");
        assert_eq!(document.images[0].width, Some(width), "{name}");
    }
}

/// 표 바로 뒤의 표제는 표의 꼬리로 삼키지 않는다. 【표 N】(띄어 쓰지 않은 것도)과 본문 글은 종전대로 꼬리다.
#[test]
fn a_heading_right_after_a_table_stays_a_heading() {
    let table = r#"<w:tbl><w:tblGrid><w:gridCol w:w="4000"/></w:tblGrid><w:tr><w:tc><w:p/></w:tc></w:tr></w:tbl>"#;
    let p = |text: &str| format!("<w:p><w:r><w:t>{text}</w:t></w:r></w:p>");
    let read = |after: &str| {
        let file =
            body_docx(&[p("【발명의 설명】"), table.to_string(), after.to_string()].concat());
        inspect_docx_path(file.path()).unwrap().document
    };
    for heading in [
        "【청구범위】",
        "【발명을 실시하기 위한 구체적인 내용】",
        "【표시부의 구성】",
    ] {
        let direct = read(&[p(heading), p("다음 글")].concat());
        assert_eq!(direct.paragraphs[1].tail_text, "");
        assert_eq!(direct.paragraphs[2].marker.as_deref(), Some(heading));
        assert_eq!(direct.sections[1].title, heading);
        // 빈 줄을 사이에 둔 것과 같은 문서다.
        let spaced = read(&["<w:p/>".to_string(), p(heading), p("다음 글")].concat());
        assert_eq!(direct.paragraphs, spaced.paragraphs);
        assert_eq!(direct.sections, spaced.sections);
    }
    for tail in ["【표 2】", "【표2】", "표 뒤 문단"] {
        let document = read(&[p(tail), p("다음 글")].concat());
        assert_eq!(document.paragraphs[1].tail_text, tail);
        assert_eq!(document.sections.len(), 1);
    }

    // 만든 HLT 에서도 필수 표제로 선다.
    let heading = "【발명을 실시하기 위한 구체적인 내용】";
    let file = body_docx(
        &[
            p("【발명의 설명】"),
            table.to_string(),
            p(heading),
            p("다음 글"),
        ]
        .concat(),
    );
    let (document, payloads, _) = hlt_core::load_generation_input(file.path()).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let hlt = dir.path().join("표제.HLT");
    hlt_core::save_generated_hlt_as_new(
        file.path(),
        &document,
        hlt_core::GenerationDialect::PatentSpecificationKo,
        &payloads,
        &hlt,
        hlt_core::WriteOptions::default(),
    )
    .unwrap();
    let paragraphs = hlt_core::EditorSession::open(&hlt).unwrap().paragraphs();
    assert!(paragraphs.iter().any(|p| p.text == heading));
    assert!(
        !hlt_core::missing_required_headings(&paragraphs)
            .iter()
            .any(|name| heading.contains(name))
    );
}

/// 옮기지 못한 것은 종류별 수와 처음 나온 자리로 알린다. 알림은 글을 바꾸지 않는다.
#[test]
fn losses_are_noted_with_a_count_and_the_first_place() {
    use hlt_core::ImportNoteKind::*;
    let run = |inside: &str| format!("<w:r>{inside}</w:r>");
    let text = |text: &str| run(&format!("<w:t>{text}</w:t>"));
    let p = |inside: &str| format!("<w:p>{inside}</w:p>");
    let drawing = |inside: &str| {
        format!(
            "<w:drawing><wp:anchor><a:graphic><a:graphicData>{inside}</a:graphicData></a:graphic></wp:anchor></w:drawing>"
        )
    };
    let text_box = |inside: &str| {
        format!("<wps:wsp><wps:txbx><w:txbxContent>{inside}</w:txbxContent></wps:txbx></wps:wsp>")
    };
    let file = body_docx(
        &[
            p(&text("【발명의 설명】")),
            "<w:altChunk r:id=\"rId8\"/>".to_string(),
            p(&format!(
                "{}{}{}",
                text("각주가 달린 문단"),
                run("<w:footnoteReference w:id=\"2\"/>"),
                run("<w:endnoteReference w:id=\"3\"/>")
            )),
            // 글상자: 같은 것이 두 벌(Choice · Fallback) 있어도 한 개.
            p(&format!(
                "<w:r><mc:AlternateContent><mc:Choice>{}</mc:Choice><mc:Fallback><w:pict><v:shape><v:textbox><w:txbxContent>{}</w:txbxContent></v:textbox></v:shape></w:pict></mc:Fallback></mc:AlternateContent></w:r>",
                drawing(&text_box(&p(&text("글상자 글")))),
                p(&text("글상자 글"))
            )),
            p(&(text("메모 문단") + &run("<w:commentReference w:id=\"1\"/>"))),
            p(&run(&drawing("<c:chart r:id=\"rId9\"/>"))),
            // 지시선 두 가닥을 묶은 도형 하나.
            p(&run(&drawing("<wpg:wgp><wps:wsp/><wps:wsp/></wpg:wgp>"))),
            "<w:sdt><w:sdtPr><w:showingPlcHdr/></w:sdtPr><w:sdtContent><w:p><w:r><w:t>여기를 누르세요</w:t></w:r></w:p></w:sdtContent></w:sdt>".to_string(),
            "<w:sdt><w:sdtPr><w:docPartObj><w:docPartGallery w:val=\"Table of Contents\"/></w:docPartObj></w:sdtPr><w:sdtContent><w:p><w:r><w:t>차례</w:t></w:r></w:p></w:sdtContent></w:sdt>".to_string(),
            "<w:tbl><w:tblGrid><w:gridCol w:w=\"4000\"/></w:tblGrid><w:tr><w:tc><w:p/><w:tbl><w:tr><w:tc><w:p><w:r><w:t>안쪽</w:t></w:r></w:p></w:tc></w:tr></w:tbl><w:p/></w:tc></w:tr></w:tbl><w:p/>".to_string(),
        ]
        .concat(),
    );
    let result = inspect_docx_path(file.path()).unwrap();
    let notes: Vec<_> = result
        .notes
        .iter()
        .map(|note| (note.kind, note.count, note.place.as_str()))
        .collect();
    assert_eq!(
        notes,
        [
            (OtherObject, 1, ""),
            (Placeholder, 1, "「여기를 누르세요」 문단"),
            (TableOfContents, 1, "「차례」 문단"),
            (Footnote, 2, "「각주가 달린 문단」 문단"),
            (TextBox, 1, "「각주가 달린 문단」 다음 문단"),
            (Comment, 1, "「메모 문단」 문단"),
            (Chart, 1, "「메모 문단」 다음 문단"),
            (Shape, 1, "「메모 문단」 다음 문단"),
            (NestedTable, 1, "「안쪽」 문단"),
        ]
    );
    assert_eq!(
        result.notes[3].line(),
        "각주 · 미주 2곳은 옮기지 않았습니다(처음 나온 곳: 「각주가 달린 문단」 문단)"
    );
    assert!(!read_texts(&file).iter().any(|text| text.contains("글상자")));

    // 그림 · 표 · 서식 · 쪽 나눔만 든 보통 문서에는 알림이 없다.
    for xml in [PARAGRAPH_DOCUMENT_XML, TABLE_DOCUMENT_XML] {
        let (file, _) = bare_docx(xml);
        assert_eq!(inspect_docx_path(file.path()).unwrap().notes, []);
    }
}

/// 자동 번호는 글에 없으므로 알린다: 문단의 `numPr` · 번호 스타일(물려받은 것까지). `numId` 0 은 번호를 끈 것이다.
#[test]
fn automatic_numbers_are_noted() {
    let number =
        |id: &str| format!(r#"<w:numPr><w:ilvl w:val="0"/><w:numId w:val="{id}"/></w:numPr>"#);
    let p = |properties: &str, text: &str| {
        format!("<w:p><w:pPr>{properties}</w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>")
    };
    let body = [
        p("", "보통"),
        p(&number("3"), "직접"),
        p(r#"<w:pStyle w:val="Child"/>"#, "스타일"),
        p(
            &format!(r#"<w:pStyle w:val="Child"/>{}"#, number("0")),
            "끔",
        ),
        p(r#"<w:pStyle w:val="Off"/>"#, "스타일에서 끔"),
    ]
    .concat();
    let styles = format!(
        r#"<w:styles xmlns:w="w"><w:style w:type="paragraph" w:styleId="Child"><w:basedOn w:val="Base"/></w:style><w:style w:type="paragraph" w:styleId="Base"><w:pPr>{}</w:pPr></w:style><w:style w:type="paragraph" w:styleId="Off"><w:basedOn w:val="Base"/><w:pPr>{}</w:pPr></w:style></w:styles>"#,
        number("1"),
        number("0")
    );
    let file = body_docx_with(&body, &[("word/styles.xml", &styles)]);
    let notes = inspect_docx_path(file.path()).unwrap().notes;
    assert_eq!(notes.len(), 1);
    assert_eq!(
        notes[0].line(),
        "자동 번호 2곳은 글로 옮기지 않았습니다(처음 나온 곳: 「직접」 문단)"
    );
    // 스타일 파일이 깨져 있어도 불러오기는 그대로 간다.
    let broken = body_docx_with(&body, &[("word/styles.xml", "<w:styles")]);
    assert_eq!(inspect_docx_path(broken.path()).unwrap().notes[0].count, 1);
}
