use crate::{
    CoreError, ErrorCode, GeneratedImagePayload, GeneratedLineEnding, GenerationDialect,
    GenerationProfile, HLT_HEADER_LEN, HmlDocument, generate_cell_table, generate_font_table,
    generate_line_array, generate_section_register, generation_profile, plan_hlt_body,
    plan_hlt_characters, plan_hlt_images, plan_table_tail,
};
use encoding_rs::EUC_KR;
use std::collections::BTreeMap;

const CHARACTER_MARKER: &[u8] = b"~`!@#$%^&*()-+|=-TeCfMt\r\n";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedHltDocument {
    pub header: [u8; HLT_HEADER_LEN as usize],
    pub inflated: Vec<u8>,
    pub section_count: u32,
    pub line_count: u32,
    pub span_count: u32,
    pub table_count: u32,
    pub image_count: u32,
}

pub fn generate_hlt_document(
    document: &HmlDocument,
    dialect: GenerationDialect,
    payloads: &[GeneratedImagePayload],
) -> Result<GeneratedHltDocument, CoreError> {
    generate_hlt_document_with_profile(document, dialect, &generation_profile(dialect), payloads)
}

/// 프로필을 직접 준다 — 원본 틀 프로필(`source_generation_profile`)이면 그 파일의 헤더·모양 표·쪽 설정으로 굽는다.
/// 본문 규칙(줄나눔 · 표 꼬리 상수)은 `dialect` 를 따른다.
pub fn generate_hlt_document_with_profile(
    document: &HmlDocument,
    dialect: GenerationDialect,
    profile: &GenerationProfile,
    payloads: &[GeneratedImagePayload],
) -> Result<GeneratedHltDocument, CoreError> {
    let mut body = plan_hlt_body(document, dialect)?;
    let mut profile = std::borrow::Cow::Borrowed(profile);
    if profile.shape_map.is_some() {
        add_alignment_shapes(profile.to_mut(), document);
    }
    if let Some(map) = &profile.shape_map {
        remap_shapes(&mut body, document, map);
    }
    let map: Vec<_> = match &profile.shape_map {
        Some(map) => map.clone(),
        None => match dialect {
            GenerationDialect::PatentSpecificationKo => crate::generate_body::DOMESTIC_SHAPE_MAP,
            GenerationDialect::PctPatent => crate::generate_body::PCT_SHAPE_MAP,
        }
        .to_vec(),
    };
    add_indent_shapes(&mut profile, document, &mut body, &map);
    let profile = profile.as_ref();
    if body.lines.is_empty() {
        return Err(generation_error("empty_document"));
    }
    let line_count =
        u32::try_from(body.lines.len()).map_err(|_| generation_error("line_count_overflow"))?;
    let characters = plan_hlt_characters(&body)?;
    let images = plan_hlt_images(document, &body, &characters, payloads)?;
    let table_tail = plan_table_tail(document, dialect, &body.cell_ranges)?;
    let cell_table = generate_cell_table(
        &table_tail.rows,
        &table_tail.terminal_rows,
        dialect == GenerationDialect::PctPatent,
    )?;
    let font_table = generate_font_table(
        &table_tail.cells,
        &table_tail.terminal_cells,
        dialect == GenerationDialect::PctPatent,
    )?;
    let line_array = generate_line_array(document, &body)?;
    let title_indices = section_title_indices(document, &body)?;
    // Built-in new-document profiles do not contain the separate paragraph-information
    // objects that nonzero WIPO IDs reference. Emitting dangling IDs makes NKEditor report
    // "문단 정보가 없습니다", so only verified section slots are serialized here.
    // 보정 명세서(종류 111)만은 식별번호를 싣는다 — 보정서의 문단 번호가 이것이다.
    let document_type = u32::from_le_bytes(profile.header[0x20..0x24].try_into().expect("type"));
    let wipo_ids = if document_type & 0x7fff == crate::AMENDMENT_DOCUMENT_TYPE {
        amendment_wipo_ids(document, &body)
    } else {
        vec![None; body.lines.len()]
    };
    let register = generate_section_register(&title_indices, &wipo_ids, true)?;
    let geometry = patched_geometry(&profile.geometry, line_count)?;

    let mut header = profile.header;
    patch_header_title(&mut header, document)?;
    let mut inflated = vec![0; 0x2c];
    inflated.extend_from_slice(&body.section_table);
    inflated.extend_from_slice(&profile.pre_body_gap);
    inflated.extend_from_slice(&body.body);
    inflated.extend_from_slice(CHARACTER_MARKER);
    inflated.extend_from_slice(&images.spans);
    inflated.extend_from_slice(&images.object_table);
    inflated.push(0xbf);
    inflated.extend_from_slice(&line_array);
    inflated.push(0xbf);
    inflated.extend_from_slice(&profile.shape_count.to_le_bytes());
    inflated.extend_from_slice(&[0_u8; 8]);
    inflated.extend_from_slice(&profile.shapes);
    inflated.extend_from_slice(&profile.shape_order);
    inflated.extend_from_slice(&geometry);
    inflated.extend_from_slice(&cell_table);
    inflated.extend_from_slice(&font_table);
    inflated.extend_from_slice(&profile.second_shape_order);
    inflated.extend_from_slice(&profile.style_table);
    inflated.extend_from_slice(&register);
    inflated.extend_from_slice(&profile.ending);

    Ok(GeneratedHltDocument {
        header,
        inflated,
        section_count: u32::try_from(document.sections.len())
            .map_err(|_| generation_error("section_count_overflow"))?,
        line_count,
        span_count: line_count,
        table_count: u32::try_from(document.tables.len())
            .map_err(|_| generation_error("table_count_overflow"))?,
        image_count: u32::try_from(document.images.len())
            .map_err(|_| generation_error("image_count_overflow"))?,
    })
}

fn section_title_indices(
    document: &HmlDocument,
    body: &crate::HltBodyPlan,
) -> Result<Vec<u32>, CoreError> {
    // ⛔ 줄지도 슬롯은 **절 테이블 레코드와 1:1** 이다(실물 71건 전수 71/71). 슬롯 값은 `section_table` 이 쓰는
    // 레코드 **자리**(i+1)다 — 원본 idx 가 아니다. 통특기는 나중에 넣은 절(【서열목록】)에 max+1 idx 를 주고 표 가운데에
    // 끼우므로 원본 idx 를 그대로 찍으면 그 뒤 절이 하나씩 밀리고 마지막 절은 앵커를 잃었다.
    // 앵커 = 그 절의 첫 문단(`generate_body` 의 앵커 규칙과 같다). 표제 문단이 아닐 수 있다 — 【서열목록】 절은
    // 표제 다음 줄(서열목록 전자파일 첨부)에 걸린다.
    // 표제를 달았는데 레코드가 없는 문단(정본 `domestic_출원서` 의 `【도 12】`)은 어느 절의 첫 문단도 아니라 슬롯이 없다.
    // 한 문단이 레코드 여럿의 첫 문단이면 그 문단의 줄에 차례로 하나씩 싣는다.
    // ⚠️ `amend_a_의견서` 처럼 산문 한 문단의 줄마다 레코드가 붙은 문서는 우리 의미 모델로 재현하지 못한다(그대로 둔다).
    let mut anchors: BTreeMap<&str, std::collections::VecDeque<u32>> = BTreeMap::new();
    for (position, section) in document.sections.iter().enumerate() {
        if let Some(first) = section.paragraph_ids.first() {
            let slot = u32::try_from(position + 1)
                .map_err(|_| generation_error("section_count_overflow"))?;
            anchors.entry(first.as_str()).or_default().push_back(slot);
        }
    }
    Ok(body
        .lines
        .iter()
        .map(|line| {
            if line.ending == GeneratedLineEnding::PageBreak {
                return 0;
            }
            anchors
                .get_mut(line.paragraph_id.as_str())
                .and_then(|slots| slots.pop_front())
                .unwrap_or(0)
        })
        .collect())
}

fn patch_header_title(
    header: &mut [u8; HLT_HEADER_LEN as usize],
    document: &HmlDocument,
) -> Result<(), CoreError> {
    let title = if document.title.trim().is_empty() {
        document
            .sections
            .first()
            .map(|section| section.title.as_str())
            .unwrap_or("")
    } else {
        document.title.as_str()
    };
    let (encoded, _, bad) = EUC_KR.encode(title);
    if bad || encoded.len() > 40 {
        return Err(CoreError::new(
            ErrorCode::Cp949Invalid,
            "generate_header",
            false,
        ));
    }
    header[0x24..0x24 + 40].fill(0);
    header[0x24..0x24 + encoded.len()].copy_from_slice(&encoded);
    Ok(())
}

/// 원본 틀로 굽을 때 줄마다 모양 번호를 원본 모양 표에서 고른다 — 그 줄 문단(표 칸이면 칸)의 (들여쓰기, 정렬, 줄 간격) 그대로.
/// 같은 것이 없으면 같은 정렬에서 줄 간격 · 들여쓰기가 가장 가까운 것, 그것도 없으면 아무 정렬에서 가장 가까운 것.
/// 정렬 → 모양 레코드 +12 의 정렬 값(낮은 12비트).
pub(crate) fn align_code(align: &str) -> u32 {
    match align {
        "center" => 1,
        "right" => 2,
        "left" => 1024,
        _ => 2048,
    }
}

/// 원본 틀 모양 표에 없는 정렬은 정렬만 바꾼 모양을 표 끝에 덧붙인다. 통특기도 그렇게 한다(opinion4: 의견서 틀의
/// 양쪽 정렬 3개 뒤에 「왼쪽 + 800」). 같은 (들여쓰기, 줄 간격) 모양이 없으면 덧붙이지 않고 가까운 모양으로 둔다.
fn add_alignment_shapes(profile: &mut GenerationProfile, document: &HmlDocument) {
    let wanted = document
        .paragraphs
        .iter()
        .map(|p| (p.indent_raw, align_code(&p.align), p.lspace))
        .chain(document.cells.iter().map(|c| {
            (
                c.indent_raw,
                align_code(&c.align),
                crate::generate_body::TABLE_CELL_LSPACE,
            )
        }));
    for (indent, align, lspace) in wanted {
        let map = profile.shape_map.as_ref().expect("shape map");
        if map
            .iter()
            .any(|shape| (shape.0, shape.1 & 0xfff, shape.2) == (indent, align, lspace))
        {
            continue;
        }
        let Some(&(_, _, _, index)) = map
            .iter()
            .find(|shape| (shape.0, shape.2) == (indent, lspace))
        else {
            continue;
        };
        // 레코드 i 는 모양 바이트 72i-8 부터 72바이트(앞 8바이트는 파일에서 개수 뒤 0) · +12 = 정렬.
        let at = 72 * index as usize - 8;
        let mut record = profile.shapes[at..at + 72].to_vec();
        record[12..16].copy_from_slice(&align.to_le_bytes());
        profile.shapes.to_mut().extend_from_slice(&record);
        let added = profile.shape_count;
        profile.shape_count += 1;
        let map = profile.shape_map.as_mut().expect("shape map");
        map.push((indent, align, lspace, added));
    }
}

/// 모양 고르기(내장 줄지도 · 원본 틀 지도)는 왼쪽 여백을 모르고 첫 줄 들여쓰기는 지도에 있는 값(0 · 한 단)으로만 맞춘다.
/// 고른 모양이 문단과 다르면 — 여백이 있거나 첫 줄이 반 단 넘게 어긋나면(워드의 첫 줄 두 단) — 복사해 그 값으로 고쳐 표 끝에 덧붙인다.
/// 정렬: 모양 고르기는 같은 정렬 모양을 먼저 찾는다. 지도에 그 정렬이 아예 없을 때만(내장 지도의 오른쪽) 다른 정렬로
/// 떨어지므로, 그때만 정렬 값을 고친다. 지도에 있는 정렬과 다른 모양은 일부러 고른 것이다(표제는 왼쪽 · `generate_body.rs` is_anchor).
fn add_indent_shapes(
    profile: &mut std::borrow::Cow<'_, GenerationProfile>,
    document: &HmlDocument,
    body: &mut crate::HltBodyPlan,
    map: &[(i32, u32, u32, u32)],
) {
    let wanted: BTreeMap<&str, (i32, i32, Option<u32>)> = document
        .paragraphs
        .iter()
        .filter(|p| p.table_id.is_none())
        .map(|p| {
            let code = align_code(&p.align);
            let align = (matches!(p.align.as_str(), "center" | "right" | "left" | "justified")
                && !map.iter().any(|shape| shape.1 & 0xfff == code))
                .then_some(code);
            (p.id.as_str(), (p.lmargin_raw, p.indent_raw, align))
        })
        .collect();
    let mut added: BTreeMap<(u32, i32, i32, u32), u32> = BTreeMap::new();
    for line in &mut body.lines {
        let Some(&(margin, indent, align)) = wanted.get(line.paragraph_id.as_str()) else {
            continue;
        };
        if line.cell_id.is_some() || line.shape_index == 0 {
            continue;
        }
        // 레코드 i 는 모양 바이트 72i-8 부터 72바이트 · +0 = 왼쪽 여백 · +8 = 첫 줄 들여쓰기.
        let at = 72 * line.shape_index as usize - 8;
        let field = |offset: usize| {
            i32::from_le_bytes(
                profile.shapes[at + offset..at + offset + 4]
                    .try_into()
                    .unwrap(),
            )
        };
        let chosen = field(8);
        let indent = if (indent - chosen).abs() > 400 {
            indent
        } else {
            chosen
        };
        // +12 = 정렬(낮은 12비트 · 높은 비트는 그대로 둔다).
        let chosen_align = field(12) as u32;
        let align = align.map_or(chosen_align, |a| (chosen_align & !0xfff) | a);
        if margin == field(0) && indent == chosen && align == chosen_align {
            continue;
        }
        line.shape_index = *added
            .entry((line.shape_index, margin, indent, align))
            .or_insert_with(|| {
                let mut record = profile.shapes[at..at + 72].to_vec();
                record[0..4].copy_from_slice(&margin.to_le_bytes());
                record[8..12].copy_from_slice(&indent.to_le_bytes());
                record[12..16].copy_from_slice(&align.to_le_bytes());
                let profile = profile.to_mut();
                profile.shapes.to_mut().extend_from_slice(&record);
                profile.shape_count += 1;
                profile.shape_count - 1
            });
    }
}

fn remap_shapes(
    body: &mut crate::HltBodyPlan,
    document: &HmlDocument,
    map: &[(i32, u32, u32, u32)],
) {
    let paragraphs: BTreeMap<&str, (i32, u32, u32)> = document
        .paragraphs
        .iter()
        .map(|p| {
            (
                p.id.as_str(),
                (p.indent_raw, align_code(&p.align), p.lspace),
            )
        })
        .collect();
    let cells: BTreeMap<&str, (i32, u32, u32)> = document
        .cells
        .iter()
        .map(|c| {
            (
                c.id.as_str(),
                (
                    c.indent_raw,
                    align_code(&c.align),
                    crate::generate_body::TABLE_CELL_LSPACE,
                ),
            )
        })
        .collect();
    for line in &mut body.lines {
        let wanted = match &line.cell_id {
            Some(cell) => cells.get(cell.as_str()),
            None => paragraphs.get(line.paragraph_id.as_str()),
        };
        let Some(&(indent, align, lspace)) = wanted else {
            continue;
        };
        // HLT 에서 읽은 모델의 들여쓰기는 모양 값 그대로다(799 · 800 — `shape_index` 의 0.8 환산은 다른 입력용).
        let distance =
            |shape: &&(i32, u32, u32, u32)| (shape.2.abs_diff(lspace), shape.0.abs_diff(indent));
        let chosen = map
            .iter()
            .find(|shape| (shape.0, shape.1 & 0xfff, shape.2) == (indent, align, lspace))
            .or_else(|| {
                map.iter()
                    .filter(|shape| shape.1 & 0xfff == align)
                    .min_by_key(distance)
            })
            .or_else(|| map.iter().min_by_key(distance));
        if let Some(shape) = chosen {
            line.shape_index = shape.3;
        }
    }
}

fn patched_geometry(source: &[u8], line_count: u32) -> Result<Vec<u8>, CoreError> {
    let mut geometry = source.to_vec();
    let marker = [0x3f, 0xe9, 0x7b, 0x3f];
    let offset = geometry
        .windows(marker.len())
        .position(|window| window == marker)
        .ok_or_else(|| generation_error("geometry_marker"))?;
    let field = offset
        .checked_add(28)
        .ok_or_else(|| generation_error("geometry_offset"))?;
    if field + 4 > geometry.len() {
        return Err(generation_error("geometry_range"));
    }
    geometry[field..field + 4].copy_from_slice(&(line_count - 1).to_le_bytes());
    Ok(geometry)
}

fn generation_error(reason: &str) -> CoreError {
    let mut error = CoreError::new(ErrorCode::StructureInvalid, "generate_document", false);
    error.details.insert("reason".into(), reason.into());
    error
}

/// 생성 입력(`.docx` · KIPO `.xml` · `.hml` · `.HLT`/`.HBK`) → 의미 모델 + 그림 원본. 확장자로 고른다.
/// CLI `generate-hlt` 와 편집기 「불러와 HLT 만들기」가 같은 길을 쓴다.
/// `.docx` · `.hml` 이 출원서 서식이면 본문 문단의 빠진 들여쓰기 · 양쪽 정렬을 표준 값으로 채운다
/// ([`crate::apply_kipo_body_layout`]).
/// 글은 CP949 로 쓸 수 있게 바꿔서 낸다(바꾼 글자 목록 · 대응 없는 글자는 거부 — [`crate::make_cp949_safe`]).
pub fn load_generation_input(
    input: &std::path::Path,
) -> Result<
    (
        HmlDocument,
        Vec<GeneratedImagePayload>,
        Vec<crate::Cp949Substitution>,
    ),
    CoreError,
> {
    let (mut document, payloads) = load_generation_source(input)?;
    let substitutions = crate::make_cp949_safe(&mut document)?;
    Ok((document, payloads, substitutions))
}

/// [`load_generation_input`] 에서 CP949 바꾸기를 뺀 원본 — 확인 표([`crate::scan_cp949`])를 먼저 보여 줄 때.
pub fn load_generation_source(
    input: &std::path::Path,
) -> Result<(HmlDocument, Vec<GeneratedImagePayload>), CoreError> {
    load_generation_source_with_notes(input).map(|(document, payloads, _)| (document, payloads))
}

/// [`load_generation_source`] + 옮기지 못한 것의 목록(워드 · 한글).
pub fn load_generation_source_with_notes(
    input: &std::path::Path,
) -> Result<
    (
        HmlDocument,
        Vec<GeneratedImagePayload>,
        Vec<crate::ImportNote>,
    ),
    CoreError,
> {
    let extension = input
        .extension()
        .and_then(|value| value.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    // `Path::new("a.xml").parent()` 는 `Some("")` 이라 canonicalize 가 죽는다(파일명만 준 입력).
    let root = match input.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => std::path::Path::new("."),
    };
    match extension.as_str() {
        "hml" => {
            let mut document = crate::inspect_hml_path(input)?;
            crate::apply_kipo_body_layout(&mut document);
            let payloads = crate::load_hml_image_payloads_from_directory(&document, root)?;
            Ok((document, payloads, Vec::new()))
        }
        "xml" => {
            let parsed = crate::inspect_kipo_xml_path(input)?;
            let payloads = crate::load_hml_image_payloads_from_directory(&parsed.document, root)?;
            Ok((parsed.document, payloads, parsed.notes))
        }
        "docx" => {
            let mut parsed = crate::inspect_docx_path(input)?;
            let payloads = crate::load_docx_image_payloads(input, &parsed)?;
            crate::apply_kipo_body_layout(&mut parsed.document);
            Ok((parsed.document, payloads, parsed.notes))
        }
        // 이미 받은 HLT 안의 표를 고치는 길. 역변환기가 의미 모델과 그림 원본을 함께 낸다.
        "hlt" | "hbk" => crate::hml_document_from_hlt(input)
            .map(|(document, payloads)| (document, payloads, Vec::new())),
        // 한글 원본은 rhwp 로 읽어 최소 워드 패키지로 옮긴 뒤 워드 길을 그대로 탄다.
        "hwp" | "hwpx" => {
            let (mut document, payloads, notes) = load_hwp_source(input)?;
            crate::apply_kipo_body_layout(&mut document);
            Ok((document, payloads, notes))
        }
        _ => {
            let mut error = CoreError::new(ErrorCode::UnsupportedFormat, "generate_input", false);
            error.source = input
                .file_name()
                .and_then(|value| value.to_str())
                .map(str::to_string);
            Err(error)
        }
    }
}

/// `.hwp` · `.hwpx` → 의미 모델 + 그림 원본. 바꾼 워드 패키지는 임시 폴더에만 두고, 출처 이름 · 해시는 원본 한글 파일로 고친다.
fn load_hwp_source(
    input: &std::path::Path,
) -> Result<
    (
        HmlDocument,
        Vec<GeneratedImagePayload>,
        Vec<crate::ImportNote>,
    ),
    CoreError,
> {
    use sha2::{Digest, Sha256};
    let converted = crate::hwp_path_to_docx(input)?;
    let temp_error = |error: std::io::Error| crate::error::io_error(&error, "hwp_convert", "");
    let dir = tempfile::tempdir().map_err(temp_error)?;
    let stem = input
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("hwp");
    let docx = dir.path().join(format!("{stem}.docx"));
    std::fs::write(&docx, &converted.docx).map_err(temp_error)?;
    let mut parsed = crate::inspect_docx_path(&docx)?;
    let payloads = crate::load_docx_image_payloads(&docx, &parsed)?;
    let original = std::fs::read(input)
        .map_err(|error| crate::error::io_error(&error, "hwp_read", &input.to_string_lossy()))?;
    parsed.document.source = input
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_string();
    parsed.document.source_sha256 = format!("{:X}", Sha256::digest(&original));
    Ok((parsed.document, payloads, converted.notes))
}

/// 보정 명세서의 줄마다 식별번호(통특기 「최종본 불러오기」 HLT 와 줄마다 같다 · 실측 328/328):
/// 문단 첫 줄에만 · 번호 없는 줄(명칭 · 도면 설명 · 청구항 · 식 그림) = 0 · 새 문단(`+`) = 0xFFFFFFFF ·
/// 【표 N】·【수학식 N】·【화학식 N】 표제가 번호를 든다(들여올 때는 다음 문단에 달려 온다 — 표제로 옮긴다).
fn amendment_wipo_ids(document: &HmlDocument, body: &crate::HltBodyPlan) -> Vec<Option<u32>> {
    let parse = |number: Option<&str>| match number? {
        "+" => Some(u32::MAX),
        number => number.parse().ok(),
    };
    let carries = |paragraph: &crate::HmlParagraph| {
        let text = paragraph.text.trim_matches('\u{c}').trim();
        ["【표 ", "【수학식 ", "【화학식 "]
            .iter()
            .any(|head| text.starts_with(head))
    };
    let mut numbers: BTreeMap<&str, Option<u32>> = BTreeMap::new();
    let paragraphs = &document.paragraphs;
    let mut moved: Option<usize> = None;
    for (index, paragraph) in paragraphs.iter().enumerate() {
        let number = if carries(paragraph) && paragraph.number.is_none() {
            // 제 아래(이어진 표 · 식 표제는 건너뛴 첫 문단)의 번호만 옮긴다 — 보정하면서 새로 넣은 표제가 뒤 절 문단의
            // 번호를 가져가면 그 문단이 번호를 잃는다. 바로 이어진 표의 앞 표 문단은 뒤 표의 표제(【표 2】)를 꼬리로 들 뿐
            // 제 번호가 있는 표다 — 건너뛰지 않는다.
            let next = paragraphs[index + 1..]
                .iter()
                .position(|next| next.table_id.is_some() || !carries(next))
                .map(|offset| index + 1 + offset)
                .filter(|next| paragraphs[*next].number.is_some());
            moved = next;
            next.and_then(|next| parse(paragraphs[next].number.as_deref()))
        } else if moved == Some(index) {
            None
        } else {
            parse(paragraph.number.as_deref())
        };
        numbers.insert(paragraph.id.as_str(), number);
    }
    let mut previous: Option<&str> = None;
    body.lines
        .iter()
        .map(|line| {
            if line.text == "\x0c" {
                return None;
            }
            let first = line.cell_id.is_none() && previous != Some(line.paragraph_id.as_str());
            previous = Some(line.paragraph_id.as_str());
            if first {
                numbers.get(line.paragraph_id.as_str()).copied().flatten()
            } else {
                None
            }
        })
        .collect()
}
