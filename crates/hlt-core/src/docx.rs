use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{Cursor, Read},
    path::Path,
};

use image::ImageReader;
use quick_xml::{Reader, events::Event};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zip::ZipArchive;

use crate::{
    CharacterFormat, GeneratedImagePayload, HmlCell, HmlDocument, HmlImage, HmlInline,
    HmlParagraph, HmlSection, HmlSummary, HmlTable, ImportNote, ImportNoteKind,
    error::{CoreError, ErrorCode, io_error, safe_source},
    import_notes::NoteTaker,
};

const MAX_DOCX_BYTES: u64 = 64 * 1024 * 1024;
use crate::zip_limits::{
    MAX_ENTRY_BYTES as MAX_MEDIA_PART_BYTES, MAX_TOTAL_BYTES as MAX_TOTAL_MEDIA_BYTES,
    MAX_XML_BYTES as MAX_XML_PART_BYTES,
};
const DOCUMENT_PART: &str = "word/document.xml";
const STYLES_PART: &str = "word/styles.xml";
const RELATIONSHIPS_PART: &str = "word/_rels/document.xml.rels";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocxPackageSummary {
    pub entry_count: u32,
    #[serde(with = "crate::serde_u64::as_string")]
    pub main_document_bytes: u64,
    #[serde(with = "crate::serde_u64::option")]
    pub styles_bytes: Option<u64>,
    #[serde(with = "crate::serde_u64::as_string")]
    pub relationships_bytes: u64,
    pub media_count: u32,
    #[serde(with = "crate::serde_u64::as_string")]
    pub media_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocxMediaAsset {
    pub relationship_id: String,
    pub target: String,
    pub media_name: String,
    #[serde(with = "crate::serde_u64::as_string")]
    pub byte_size: u64,
    pub sha256: String,
    pub pixel_width: u32,
    pub pixel_height: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocxPageBreak {
    pub body_paragraph_index: u32,
    pub semantic_paragraph_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocxDocument {
    pub source: String,
    pub source_sha256: String,
    pub package: DocxPackageSummary,
    pub page_breaks: Vec<DocxPageBreak>,
    pub media: Vec<DocxMediaAsset>,
    pub document: HmlDocument,
    /// 옮기지 못했거나 글만 옮긴 것.
    #[serde(default)]
    pub notes: Vec<ImportNote>,
    #[serde(skip)]
    image_sources: Vec<DocxImageSource>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct DocxImageSource {
    image_id: String,
    relationship_id: String,
    target: String,
}

#[derive(Debug, Clone)]
struct PartInfo {
    index: usize,
    size: u64,
}

#[derive(Debug)]
struct Relationship {
    id: String,
    target: String,
}

#[derive(Debug, Clone)]
enum WordContent {
    Text(String),
    Element(WordNode),
}

#[derive(Debug, Clone)]
struct WordNode {
    name: String,
    attributes: BTreeMap<String, String>,
    content: Vec<WordContent>,
}

impl WordNode {
    fn first_child(&self, name: &str) -> Option<&Self> {
        self.content.iter().find_map(|content| match content {
            WordContent::Element(node) if node.name.eq_ignore_ascii_case(name) => Some(node),
            _ => None,
        })
    }

    fn child_elements(&self) -> impl Iterator<Item = &Self> {
        self.content.iter().filter_map(|content| match content {
            WordContent::Element(node) => Some(node),
            WordContent::Text(_) => None,
        })
    }

    fn first_descendant(&self, name: &str) -> Option<&Self> {
        if self.name.eq_ignore_ascii_case(name) {
            return Some(self);
        }
        self.child_elements()
            .find_map(|child| child.first_descendant(name))
    }

    fn descendants_named<'a>(&'a self, name: &str, output: &mut Vec<&'a Self>) {
        for child in self.child_elements() {
            if child.name.eq_ignore_ascii_case(name) {
                output.push(child);
            }
            child.descendants_named(name, output);
        }
    }

    fn text(&self) -> String {
        let mut output = String::new();
        self.push_text(&mut output);
        output
    }

    fn push_text(&self, output: &mut String) {
        for content in &self.content {
            match content {
                WordContent::Text(text) => output.push_str(text),
                WordContent::Element(node) => node.push_text(output),
            }
        }
    }

    fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes.get(name).map(String::as_str)
    }
}

#[derive(Debug)]
enum DocxInlineSeed {
    Text {
        text: String,
        formats: Vec<CharacterFormat>,
        size: Option<u32>,
    },
    Image {
        relationship_id: String,
        /// Word 가 그리는 크기(mm · `wp:extent`). 없으면 화소 비율로 쪽에 맞춘다.
        extent_mm: Option<(f64, f64)>,
    },
    /// 문단 안 줄바꿈(`page` = 쪽 · 단 나누기). [`split_at_breaks`] 가 문단을 나누며 없앤다.
    Break { page: bool },
}

#[derive(Debug)]
struct ParagraphDraft {
    /// 문단 안 줄바꿈으로 나눈 조각(늘 하나 이상).
    pieces: Vec<Vec<DocxInlineSeed>>,
    align: String,
    indent_raw: i32,
    lmargin_raw: i32,
    page_break: bool,
}

/// 워드 본문을 읽는 동안 들고 다니는 것.
struct WordReader<'a> {
    source: &'a str,
    /// HLT 로 굽지 않고 글만 견준다([`read_docx_text`]). 옮길 수 없는 것이 있어도 실패하지 않는다.
    read_only: bool,
    notes: NoteTaker,
    /// 번호를 다는 문단 스타일(`styles.xml` 의 `numPr`).
    numbered_styles: BTreeSet<String>,
}

impl<'a> WordReader<'a> {
    fn new(source: &'a str, read_only: bool) -> Self {
        Self {
            source,
            read_only,
            notes: NoteTaker::default(),
            numbered_styles: BTreeSet::new(),
        }
    }

    /// 이제 읽을 문단.
    fn enter(&mut self, paragraph: &WordNode) {
        self.notes.enter(&snippet(paragraph));
    }

    /// 안내 글(「텍스트를 입력하려면 …」)이 그대로 든 콘텐츠 컨트롤.
    fn note_placeholder(&mut self, sdt: &WordNode) {
        let shown = sdt
            .first_child("sdtPr")
            .and_then(|node| node.first_child("showingPlcHdr"))
            .is_some_and(property_is_on);
        self.notes
            .add(ImportNoteKind::Placeholder, u32::from(shown));
    }

    /// 글만 읽을 때는 모양 값이 이상해도 넘어간다.
    fn tolerate<T: Default>(&self, value: Result<T, CoreError>) -> Result<T, CoreError> {
        if self.read_only {
            Ok(value.unwrap_or_default())
        } else {
            value
        }
    }

    /// 자식 블록(문단 · 표 · 행 · 칸)을 차례대로 — 콘텐츠 컨트롤(`sdt`) · `customXml` 그릇은 벗긴다.
    fn blocks<'n>(&mut self, node: &'n WordNode) -> Result<Vec<&'n WordNode>, CoreError> {
        let mut blocks = Vec::new();
        self.collect_blocks(node, &mut blocks)?;
        Ok(blocks)
    }

    fn collect_blocks<'n>(
        &mut self,
        node: &'n WordNode,
        blocks: &mut Vec<&'n WordNode>,
    ) -> Result<(), CoreError> {
        for child in node.child_elements() {
            match child.name.to_ascii_lowercase().as_str() {
                // 차례(목차)는 워드가 만든 글이라 명세서 본문이 아니다.
                "sdt" if is_table_of_contents(child) => {
                    self.enter(child);
                    self.notes.add(ImportNoteKind::TableOfContents, 1);
                }
                "sdt" => {
                    if let Some(content) = child.first_child("sdtContent") {
                        self.enter(content);
                        self.note_placeholder(child);
                        self.collect_blocks(content, blocks)?;
                    }
                }
                "customxml" | "smarttag" => self.collect_blocks(child, blocks)?,
                // 같은 것이 두 벌이면 블록이 나온 첫 벌만.
                "alternatecontent" => {
                    let before = blocks.len();
                    for branch in child.child_elements() {
                        self.collect_blocks(branch, blocks)?;
                        if blocks.len() > before {
                            break;
                        }
                    }
                }
                // 끼워 넣은 다른 파일 — 자리를 가리킬 글이 없다.
                "altchunk" => {
                    self.notes.leave();
                    self.notes.add(ImportNoteKind::OtherObject, 1);
                }
                // 문단 밖(본문 바로 아래)에 놓인 수식 — 블록이 아니라 그냥 두면 조용히 빠진다.
                "omath" | "omathpara" if !self.read_only => {
                    self.enter(child);
                    return Err(self.equation());
                }
                "ins" | "moveto" if self.read_only => self.collect_blocks(child, blocks)?,
                "del" | "movefrom" if self.read_only => {}
                "ins" | "del" | "moveto" | "movefrom" => {
                    self.enter(child);
                    return Err(self.tracked_changes());
                }
                _ => blocks.push(child),
            }
        }
        Ok(())
    }

    /// 옮기면 글이 달라지는 것 — 까닭과 자리를 들고 거절한다.
    fn refuse(&self, reason: &str, message: &str) -> CoreError {
        let mut error = document_error(self.source);
        let place = self.notes.place();
        error.message = if place.is_empty() {
            message.to_string()
        } else {
            format!("{message} ({place})")
        };
        error.details.insert("reason".into(), reason.into());
        if !place.is_empty() {
            error.details.insert("place".into(), place.into());
        }
        error
    }

    fn tracked_changes(&self) -> CoreError {
        self.refuse(
            "tracked_changes",
            "이 워드에는 반영하지 않은 변경 내용(추적)이 있어 HLT 로 만들 수 없습니다. \
             워드의 「검토」에서 변경 내용을 모두 적용하거나 취소하고 저장한 뒤 다시 시도하세요.",
        )
    }

    fn unknown_symbol(&self) -> CoreError {
        self.refuse(
            "symbol_unknown",
            "이 워드에는 서안이 어떤 글자인지 모르는 기호(「기호」 삽입)가 있어 HLT 로 만들 수 없습니다. \
             그 기호를 지우고 같은 글자를 직접 넣은 뒤 다시 시도하세요.",
        )
    }

    fn equation(&self) -> CoreError {
        self.refuse(
            "equation",
            "이 워드에는 글로 옮길 수 없는 수식(수식 개체)이 있어 HLT 로 만들 수 없습니다. \
             수식을 그림(PNG · JPG)으로 바꿔 【수학식 N】 아래에 넣고 저장한 뒤 다시 시도하세요.",
        )
    }
}

fn is_table_of_contents(sdt: &WordNode) -> bool {
    sdt.first_child("sdtPr")
        .and_then(|node| node.first_child("docPartObj"))
        .and_then(|node| node.first_child("docPartGallery"))
        .and_then(|node| node.attribute("val"))
        .is_some_and(|value| value.eq_ignore_ascii_case("Table of Contents"))
}

/// 문단을 찾을 앞머리 글(글상자 글은 그 문단에 보이지 않으므로 뺀다).
fn snippet(node: &WordNode) -> String {
    const ENOUGH: usize = 200;
    fn collect(node: &WordNode, out: &mut String) {
        for child in node.child_elements() {
            if out.len() > ENOUGH {
                return;
            }
            if child.name.eq_ignore_ascii_case("t") {
                out.push_str(&child.text());
            } else if !child.name.eq_ignore_ascii_case("txbxContent") {
                collect(child, out);
            }
        }
    }
    let mut text = String::new();
    collect(node, &mut text);
    text
}

pub fn inspect_docx_path(path: &Path) -> Result<DocxDocument, CoreError> {
    inspect_docx(path, false)
}

/// 글만 견주는 쓰임(원문 창 · 수 대조 · 비교 기준) — 그림 관계는 읽지 않고(해독 못 하는 EMF · 없는 미디어 파트 ·
/// 낯선 관계로 실패하지 않는다) 추적된 변경은 모두 적용한 마지막 모습으로 읽는다.
pub(crate) fn read_docx_text(path: &Path) -> Result<HmlDocument, CoreError> {
    Ok(inspect_docx(path, true)?.document)
}

/// 원문 창용 — 문단 글만([`read_docx_text`]).
pub fn docx_paragraph_texts(path: &Path) -> Result<Vec<String>, CoreError> {
    Ok(read_docx_text(path)?
        .paragraphs
        .into_iter()
        .map(|paragraph| paragraph.text)
        .collect())
}

fn inspect_docx(path: &Path, read_only: bool) -> Result<DocxDocument, CoreError> {
    let source_text = path.to_string_lossy();
    let metadata =
        fs::metadata(path).map_err(|error| io_error(&error, "docx_read", &source_text))?;
    if metadata.len() > MAX_DOCX_BYTES {
        let mut error = CoreError::new(ErrorCode::SizeLimitExceeded, "docx_read", false);
        error.source = safe_source(&source_text);
        error.expected = Some(MAX_DOCX_BYTES.to_string());
        error.actual = Some(metadata.len().to_string());
        return Err(error);
    }
    let bytes = fs::read(path).map_err(|error| io_error(&error, "docx_read", &source_text))?;
    let source_sha256 = format!("{:X}", Sha256::digest(&bytes));
    let mut archive =
        ZipArchive::new(Cursor::new(bytes.as_slice())).map_err(|_| package_error(&source_text))?;
    let entry_count = u32::try_from(archive.len()).map_err(|_| package_error(&source_text))?;
    let parts = index_parts(&mut archive, &source_text)?;
    let main = required_part(
        &parts,
        DOCUMENT_PART,
        ErrorCode::UnsupportedFormat,
        &source_text,
    )?;
    let relationships = required_part(
        &parts,
        RELATIONSHIPS_PART,
        ErrorCode::StructureInvalid,
        &source_text,
    )?;
    if main.size > MAX_XML_PART_BYTES || relationships.size > MAX_XML_PART_BYTES {
        return Err(part_limit_error(&source_text));
    }
    let styles_bytes = parts.get(STYLES_PART).map(|part| part.size);
    if styles_bytes.is_some_and(|size| size > MAX_XML_PART_BYTES) {
        return Err(part_limit_error(&source_text));
    }

    let media_parts: Vec<_> = parts
        .iter()
        .filter(|(name, _)| name.starts_with("word/media/"))
        .collect();
    let media_bytes = media_parts.iter().try_fold(0_u64, |total, (_, part)| {
        if part.size > MAX_MEDIA_PART_BYTES {
            return Err(part_limit_error(&source_text));
        }
        total
            .checked_add(part.size)
            .filter(|value| *value <= MAX_TOTAL_MEDIA_BYTES)
            .ok_or_else(|| part_limit_error(&source_text))
    })?;
    let media_count = u32::try_from(media_parts.len()).map_err(|_| package_error(&source_text))?;

    let main_bytes = read_part(&mut archive, main, &source_text)?;
    let mut media = Vec::new();
    let image_relationships = if read_only {
        Vec::new()
    } else {
        let relationships_bytes = read_part(&mut archive, relationships, &source_text)?;
        parse_image_relationships(&relationships_bytes, &source_text)?
    };
    for relationship in image_relationships {
        let target = normalize_relationship_target(&relationship.target, &source_text)?;
        let part = parts
            .get(target.as_str())
            .ok_or_else(|| relationships_error(&source_text))?;
        let payload = read_part(&mut archive, part, &source_text)?;
        let (pixel_width, pixel_height) = ImageReader::new(Cursor::new(payload.as_slice()))
            .with_guessed_format()
            .map_err(|_| picture_unreadable_error(&source_text))?
            .into_dimensions()
            .map_err(|_| picture_unreadable_error(&source_text))?;
        let media_name = target.rsplit('/').next().unwrap_or(&target).to_string();
        media.push(DocxMediaAsset {
            relationship_id: relationship.id,
            target,
            media_name,
            byte_size: payload.len() as u64,
            sha256: format!("{:X}", Sha256::digest(&payload)),
            pixel_width,
            pixel_height,
        });
    }

    let mut reader = WordReader::new(&source_text, read_only);
    if let Some(styles) = parts.get(STYLES_PART) {
        // 번호 알림에만 쓴다 — 읽지 못해도 불러오기는 그대로 간다.
        reader.numbered_styles = read_part(&mut archive, styles, &source_text)
            .and_then(|bytes| parse_word_xml(&bytes, &source_text))
            .map(|styles| numbered_styles(&styles))
            .unwrap_or_default();
    }

    let source = safe_source(&source_text).unwrap_or_default();
    let (document, page_breaks, image_sources) = normalize_word_document(
        &main_bytes,
        &media,
        source.clone(),
        source_sha256.clone(),
        &mut reader,
    )?;
    Ok(DocxDocument {
        source,
        source_sha256,
        package: DocxPackageSummary {
            entry_count,
            main_document_bytes: main.size,
            styles_bytes,
            relationships_bytes: relationships.size,
            media_count,
            media_bytes,
        },
        page_breaks,
        media,
        document,
        notes: reader.notes.finish(),
        image_sources,
    })
}

pub fn load_docx_image_payloads(
    path: &Path,
    document: &DocxDocument,
) -> Result<Vec<GeneratedImagePayload>, CoreError> {
    let source_text = path.to_string_lossy();
    let bytes = fs::read(path).map_err(|error| io_error(&error, "docx_read", &source_text))?;
    if bytes.len() as u64 > MAX_DOCX_BYTES
        || format!("{:X}", Sha256::digest(&bytes)) != document.source_sha256
    {
        return Err(package_error(&source_text));
    }
    let mut archive =
        ZipArchive::new(Cursor::new(bytes.as_slice())).map_err(|_| package_error(&source_text))?;
    let parts = index_parts(&mut archive, &source_text)?;
    let media_by_relationship: BTreeMap<_, _> = document
        .media
        .iter()
        .map(|asset| (asset.relationship_id.as_str(), asset))
        .collect();
    let mut payloads = Vec::with_capacity(document.image_sources.len());
    for source in &document.image_sources {
        let asset = media_by_relationship
            .get(source.relationship_id.as_str())
            .ok_or_else(|| relationships_error(&source_text))?;
        if asset.target != source.target {
            return Err(relationships_error(&source_text));
        }
        let part = parts
            .get(source.target.as_str())
            .ok_or_else(|| relationships_error(&source_text))?;
        if part.size > MAX_MEDIA_PART_BYTES {
            return Err(part_limit_error(&source_text));
        }
        let payload = read_part(&mut archive, part, &source_text)?;
        if payload.len() as u64 != asset.byte_size
            || format!("{:X}", Sha256::digest(&payload)) != asset.sha256
        {
            return Err(package_error(&source_text));
        }
        payloads.push(GeneratedImagePayload {
            image_id: source.image_id.clone(),
            bytes: payload,
        });
    }
    Ok(payloads)
}

fn normalize_word_document(
    bytes: &[u8],
    media: &[DocxMediaAsset],
    source: String,
    source_sha256: String,
    reader: &mut WordReader<'_>,
) -> Result<(HmlDocument, Vec<DocxPageBreak>, Vec<DocxImageSource>), CoreError> {
    let root = parse_word_xml(bytes, reader.source)?;
    if !root.name.eq_ignore_ascii_case("document") {
        return Err(document_error(reader.source));
    }
    let body = root
        .first_descendant("body")
        .ok_or_else(|| document_error(reader.source))?;
    let media_by_relationship: BTreeMap<_, _> = media
        .iter()
        .map(|asset| (asset.relationship_id.as_str(), asset))
        .collect();
    let media_by_relationship = &media_by_relationship;
    let mut document = HmlDocument {
        source,
        source_sha256,
        encoding: "utf-8".to_string(),
        title: "특허 출원서의 명세서등 서식".to_string(),
        fonts: vec!["신명조".to_string(); 3],
        summary: empty_hml_summary(),
        sections: Vec::new(),
        paragraphs: Vec::new(),
        tables: Vec::new(),
        cells: Vec::new(),
        images: Vec::new(),
    };
    let mut page_breaks = Vec::new();
    let mut image_sources = Vec::new();
    let mut current_section = None;
    let mut body_paragraph_index = 0_u32;

    let body_children = reader.blocks(body)?;
    reader.notes.leave();
    let mut body_index = 0_usize;
    while body_index < body_children.len() {
        let child = body_children[body_index];
        if child.name.eq_ignore_ascii_case("p") {
            body_paragraph_index += 1;
            append_word_paragraph(
                &mut document,
                &mut current_section,
                &mut page_breaks,
                &mut image_sources,
                media_by_relationship,
                child,
                body_paragraph_index,
                reader,
            )?;
        } else if child.name.eq_ignore_ascii_case("tbl") {
            let tail = body_children.get(body_index + 1).copied().filter(|node| {
                node.name.eq_ignore_ascii_case("p")
                    && node.first_descendant("imagedata").is_none()
                    && node.first_descendant("blip").is_none()
                    && !paragraph_has_page_break(node)
            });
            if tail.is_some() {
                body_paragraph_index += 1;
                body_index += 1;
            }
            let rest = append_word_table(
                &mut document,
                &mut image_sources,
                media_by_relationship,
                child,
                tail,
                reader,
            )?;
            if let Some(rest) = rest {
                append_word_draft(
                    &mut document,
                    &mut current_section,
                    &mut image_sources,
                    media_by_relationship,
                    rest,
                    reader,
                )?;
            }
        }
        body_index += 1;
    }

    document.summary = HmlSummary {
        section_count: document.sections.len() as u64,
        top_level_paragraph_count: document.paragraphs.len() as u64,
        content_paragraph_count: document
            .paragraphs
            .iter()
            .filter(|paragraph| paragraph.marker.is_none())
            .count() as u64,
        table_count: document.tables.len() as u64,
        row_count: document
            .tables
            .iter()
            .map(|table| u64::from(table.row_count))
            .sum(),
        cell_count: document.cells.len() as u64,
        image_count: document.images.len() as u64,
    };
    Ok((document, page_breaks, image_sources))
}

#[allow(clippy::too_many_arguments)]
fn append_word_paragraph(
    document: &mut HmlDocument,
    current_section: &mut Option<String>,
    page_breaks: &mut Vec<DocxPageBreak>,
    image_sources: &mut Vec<DocxImageSource>,
    media: &BTreeMap<&str, &DocxMediaAsset>,
    paragraph: &WordNode,
    body_paragraph_index: u32,
    reader: &mut WordReader<'_>,
) -> Result<(), CoreError> {
    let draft = parse_word_paragraph(paragraph, reader)?;
    let page_break = draft.page_break;
    let first = document.paragraphs.len();
    append_word_draft(
        document,
        current_section,
        image_sources,
        media,
        draft,
        reader,
    )?;
    if page_break {
        page_breaks.push(DocxPageBreak {
            body_paragraph_index,
            semantic_paragraph_id: Some(document.paragraphs[first].id.clone()),
        });
    }
    Ok(())
}

/// 읽은 문단을 의미 모델로 — 조각마다 문단 하나(정렬 · 들여쓰기는 같다). 명칭 · 표 제목 자리만은 한 문단으로 잇는다.
fn append_word_draft(
    document: &mut HmlDocument,
    current_section: &mut Option<String>,
    image_sources: &mut Vec<DocxImageSource>,
    media: &BTreeMap<&str, &DocxMediaAsset>,
    draft: ParagraphDraft,
    reader: &WordReader<'_>,
) -> Result<(), CoreError> {
    let mut pieces = draft.pieces.into_iter().peekable();
    while let Some(mut piece) = pieces.next() {
        let is_text = |piece: &Vec<_>| section_marker(&seed_text(piece)).is_none();
        if expects_one_line(document) && is_text(&piece) {
            while let Some(next) = pieces.next_if(is_text) {
                join_in_line(&mut piece, next);
            }
        }
        let paragraph_id = format!("paragraph:{}", document.paragraphs.len() + 1);
        let (mut inlines, image_ids) = materialize_docx_inlines(
            document,
            image_sources,
            media,
            &paragraph_id,
            None,
            piece,
            reader,
        )?;
        let mut text = hml_inline_text(&inlines);
        // 통특기 2026.11.05 판부터 이 표제는 【해결하려는 과제】다. 옛 이름으로 쓴 원고도 새 이름으로 굽는다.
        if section_marker(&text).as_deref() == Some("【해결하고자 하는 과제】") {
            let (formats, size) = match inlines.first() {
                Some(HmlInline::Text { formats, size, .. }) => (formats.clone(), *size),
                _ => (Vec::new(), None),
            };
            text = "【해결하려는 과제】".to_string();
            inlines = vec![HmlInline::Text {
                text: text.clone(),
                formats,
                size,
            }];
        }
        let marker = section_marker(&text);
        let section_id = if let Some(title) = marker.as_ref() {
            let index = document.sections.len() as u32 + 1;
            let id = format!("section:{index}");
            document.sections.push(HmlSection {
                id: id.clone(),
                index,
                title: title.clone(),
                kind: section_kind(title).to_string(),
                level: section_level(title),
                paragraph_ids: vec![paragraph_id.clone()],
            });
            *current_section = Some(id.clone());
            Some(id)
        } else {
            if let Some(section) = document.sections.last_mut() {
                section.paragraph_ids.push(paragraph_id.clone());
            }
            current_section.clone()
        };
        let lspace = paragraph_lspace(&draft.align, draft.indent_raw);
        document.paragraphs.push(HmlParagraph {
            id: paragraph_id,
            section_id,
            marker,
            text,
            tail_text: String::new(),
            align: draft.align.clone(),
            indent_raw: draft.indent_raw,
            lmargin_raw: draft.lmargin_raw,
            rmargin_raw: 0,
            lspace,
            page_break: false,
            table_id: None,
            image_ids,
            inlines,
            source_line_bytes: Vec::new(),
            number: None,
        });
    }
    Ok(())
}

/// 다음 문단이 한 문단짜리 자리인가: 명칭(「장치」 줄바꿈 「{DEVICE}」)과 표 제목. 나누면 제출 XML 의
/// 명칭에는 마지막 줄만, 표 제목에는 첫 줄만 실린다.
fn expects_one_line(document: &HmlDocument) -> bool {
    document
        .paragraphs
        .last()
        .and_then(|paragraph| section_marker(&paragraph.text))
        .is_some_and(|title| is_table_heading(&title) || is_name_heading(&title))
}

/// 【발명의 명칭】 · 【고안의 명칭】.
pub(crate) fn is_name_heading(title: &str) -> bool {
    matches!(
        title.trim_matches(['【', '】', ' ']),
        "발명의 명칭" | "고안의 명칭"
    )
}

/// 【표 N】(띄어 쓰지 않은 「【표2】」도 — 제출 XML 도 같은 표제로 읽는다).
pub(crate) fn is_table_heading(title: &str) -> bool {
    title.strip_prefix("【표").is_some_and(|number| {
        number.starts_with(|ch: char| ch.is_whitespace() || ch.is_ascii_digit())
    })
}

/// 표 문단을 붙인다. `tail` = 표 바로 뒤 문단 — 첫 조각만 표의 꼬리가 되고 남은 조각은 돌려준다(보통 문단).
fn append_word_table(
    document: &mut HmlDocument,
    image_sources: &mut Vec<DocxImageSource>,
    media: &BTreeMap<&str, &DocxMediaAsset>,
    table: &WordNode,
    tail: Option<&WordNode>,
    reader: &mut WordReader<'_>,
) -> Result<Option<ParagraphDraft>, CoreError> {
    let source = reader.source;
    // 글만 읽을 때는 칸을 보지 않는다 — 격자가 낯선 표 하나 때문에 원문 창이 실패하지 않게.
    let (widths, rows) = if reader.read_only {
        (Vec::new(), Vec::new())
    } else {
        let rows = named(reader.blocks(table)?, "tr");
        if rows.is_empty() {
            return Err(table_error(source));
        }
        (word_table_grid(table, source)?, rows)
    };
    let occurrence = document.tables.len() as u32 + 1;
    let table_id = format!("table:{occurrence}");
    let table_paragraph_id = format!("paragraph:{}", document.paragraphs.len() + 1);
    let mut cell_ids = Vec::new();
    let mut vertical_anchors: Vec<Option<usize>> = vec![None; widths.len()];

    for (row_index, row) in rows.iter().enumerate() {
        let mut column = 0_usize;
        let mut stored_occurrence = 0_u32;
        for cell in named(reader.blocks(row)?, "tc") {
            let properties = cell.first_child("tcPr");
            let colspan = properties
                .and_then(|node| node.first_child("gridSpan"))
                .and_then(|node| node.attribute("val"))
                .map(|value| value.parse::<usize>().map_err(|_| table_error(source)))
                .transpose()?
                .unwrap_or(1);
            if colspan == 0 || column + colspan > widths.len() {
                return Err(table_error(source));
            }
            let vertical_merge = properties.and_then(|node| node.first_child("vMerge"));
            let merge_continuation = vertical_merge.is_some_and(|node| {
                !node
                    .attribute("val")
                    .is_some_and(|value| value.eq_ignore_ascii_case("restart"))
            });
            let merge_restart = vertical_merge.is_some() && !merge_continuation;
            stored_occurrence += 1;
            let cell_id = format!("cell:{occurrence}:{}:{stored_occurrence}", row_index + 1);
            let mut align = "justified".to_string();
            let seeds = word_cell_line(cell, &mut align, reader)?;
            let (inlines, image_ids) = materialize_docx_inlines(
                document,
                image_sources,
                media,
                &table_paragraph_id,
                Some(&cell_id),
                seeds,
                reader,
            )?;
            let cell_index = document.cells.len();
            document.cells.push(HmlCell {
                id: cell_id.clone(),
                table_id: table_id.clone(),
                row: u32::try_from(row_index + 1).map_err(|_| table_error(source))?,
                occurrence: stored_occurrence,
                text: hml_inline_text(&inlines),
                start_raw: None,
                width_raw: Some(widths[column..column + colspan].iter().sum()),
                hwidth_raw: None,
                column_begin: Some(u32::try_from(column + 1).map_err(|_| table_error(source))?),
                row_begin: Some(u32::try_from(row_index + 1).map_err(|_| table_error(source))?),
                rowspan: 1,
                colspan: u32::try_from(colspan).map_err(|_| table_error(source))?,
                merge_continuation,
                align,
                indent_raw: 0,
                lspace: 280,
                image_ids,
                inlines,
            });
            if merge_continuation {
                let anchors: BTreeSet<_> = vertical_anchors[column..column + colspan]
                    .iter()
                    .copied()
                    .collect();
                if anchors.contains(&None) || anchors.len() != 1 {
                    return Err(table_error(source));
                }
                let anchor = anchors.into_iter().next().flatten().expect("checked");
                document.cells[anchor].rowspan += 1;
            } else if merge_restart {
                for slot in &mut vertical_anchors[column..column + colspan] {
                    *slot = Some(cell_index);
                }
            } else {
                for slot in &mut vertical_anchors[column..column + colspan] {
                    *slot = None;
                }
            }
            cell_ids.push(cell_id);
            column += colspan;
        }
        if column != widths.len() {
            return Err(table_error(source));
        }
    }

    let mut rest = tail
        .map(|paragraph| parse_word_paragraph(paragraph, reader))
        .transpose()?;
    // 표제는 꼬리가 되지 않는다 — 꼬리에 든 표제는 절로 서지 못한다(필수 표제가 없다고 막히고 새 쪽에서 시작하지도 않는다).
    // 【표 N】만은 통특기도 앞 표의 꼬리로 적는다.
    let tail_inlines = rest
        .as_mut()
        .filter(|draft| {
            section_marker(&seed_text(&draft.pieces[0]))
                .is_none_or(|title| is_table_heading(&title))
        })
        .map(|draft| draft.pieces.remove(0));
    let (tail_inlines, tail_image_ids) = materialize_docx_inlines(
        document,
        image_sources,
        media,
        &table_paragraph_id,
        None,
        tail_inlines.unwrap_or_default(),
        reader,
    )?;
    let tail_text = hml_inline_text(&tail_inlines);
    let table_indent = table
        .first_child("tblPr")
        .and_then(|node| node.first_child("tblInd"))
        .and_then(|node| node.attribute("w"))
        .map(|value| reader.tolerate(value.parse::<i32>().map_err(|_| table_error(source))))
        .transpose()?
        .unwrap_or(1000);
    let section_id = document.sections.last().map(|section| section.id.clone());
    if let Some(section) = document.sections.last_mut() {
        section.paragraph_ids.push(table_paragraph_id.clone());
    }
    document.paragraphs.push(HmlParagraph {
        id: table_paragraph_id.clone(),
        section_id,
        marker: None,
        text: tail_text.clone(),
        tail_text,
        align: "justified".to_string(),
        indent_raw: table_indent,
        lmargin_raw: 0,
        rmargin_raw: 0,
        lspace: 280,
        page_break: false,
        table_id: Some(table_id.clone()),
        image_ids: tail_image_ids,
        inlines: tail_inlines,
        source_line_bytes: Vec::new(),
        number: None,
    });
    document.tables.push(HmlTable {
        id: table_id,
        occurrence,
        paragraph_id: table_paragraph_id,
        max_columns: u32::try_from(widths.len()).map_err(|_| table_error(source))?,
        row_count: u32::try_from(rows.len()).map_err(|_| table_error(source))?,
        cell_ids,
    });
    Ok(rest)
}

fn named<'n>(mut nodes: Vec<&'n WordNode>, name: &str) -> Vec<&'n WordNode> {
    nodes.retain(|node| node.name.eq_ignore_ascii_case(name));
    nodes
}

fn word_table_grid(table: &WordNode, source: &str) -> Result<Vec<u32>, CoreError> {
    let grid = table
        .first_child("tblGrid")
        .ok_or_else(|| table_error(source))?;
    let mut widths = Vec::new();
    for column in grid
        .child_elements()
        .filter(|node| node.name.eq_ignore_ascii_case("gridCol"))
    {
        let dxa = column
            .attribute("w")
            .ok_or_else(|| table_error(source))?
            .parse::<u32>()
            .map_err(|_| table_error(source))?;
        widths.push(dxa);
    }
    if widths.is_empty() {
        return Err(table_error(source));
    }
    Ok(widths)
}

/// 칸 글 한 줄. 표 안의 표는 글만 빈칸으로 이어 남긴다(한글 입력과 같다).
fn word_cell_line(
    cell: &WordNode,
    align: &mut String,
    reader: &mut WordReader<'_>,
) -> Result<Vec<DocxInlineSeed>, CoreError> {
    let mut line = Vec::new();
    for block in reader.blocks(cell)? {
        if block.name.eq_ignore_ascii_case("p") {
            let draft = parse_word_paragraph(block, reader)?;
            if draft.align != "justified" {
                *align = draft.align;
            }
            for piece in draft.pieces {
                join_in_line(&mut line, piece);
            }
        } else if block.name.eq_ignore_ascii_case("tbl") {
            reader.enter(block);
            reader.notes.add(ImportNoteKind::NestedTable, 1);
            for row in named(reader.blocks(block)?, "tr") {
                for inner in named(reader.blocks(row)?, "tc") {
                    let text = word_cell_line(inner, &mut String::new(), reader)?;
                    join_in_line(&mut line, text);
                }
            }
        }
    }
    Ok(line)
}

/// 문단 줄간격. 원본 저장본에서 유도한 규칙이며 문단 제목을 이름으로 보지 않는다.
///
/// 네이티브 저장본: 줄간격 160 문단모양(가운데, 들여쓰기 0)을 쓰는 문단은
/// 정확히 8건이고, DOCX 에서 `w:jc=center` 이면서 `w:ind firstLine` 이 없는 문단 8건과 1:1
/// 대응한다. 가운데 정렬이지만 첫줄 들여쓰기가 있는 도면 문단 68건은 280 이다. 나머지 문단은
/// 정렬과 무관하게 전부 280 이다 (좌측 147건, 양쪽 325건).
fn paragraph_lspace(align: &str, indent_raw: i32) -> u32 {
    if align == "center" && indent_raw == 0 {
        160
    } else {
        280
    }
}

fn parse_word_paragraph(
    paragraph: &WordNode,
    reader: &mut WordReader<'_>,
) -> Result<ParagraphDraft, CoreError> {
    reader.enter(paragraph);
    let properties = paragraph.first_child("pPr");
    let align = properties
        .and_then(|node| node.first_child("jc"))
        .and_then(|node| node.attribute("val"))
        .map_or_else(|| "justified".to_string(), normalize_word_align);
    // 들여쓰기 칸(dxa)을 서안 단위로(×5/4). 왼쪽은 새 워드가 `w:start` 로도 쓴다.
    let ind = |names: &[&str]| {
        properties
            .and_then(|node| node.first_child("ind"))
            .and_then(|node| names.iter().find_map(|name| node.attribute(name)))
            .map(|value| {
                reader.tolerate(
                    value
                        .parse::<i32>()
                        .map(|dxa| (dxa * 5 + 2) / 4)
                        .map_err(|_| document_error(reader.source)),
                )
            })
            .transpose()
            .map(|value| value.unwrap_or(0))
    };
    let indent_raw = ind(&["firstline"])?;
    let lmargin_raw = ind(&["left", "start"])?.max(0);
    if properties.is_some_and(|node| is_numbered(node, &reader.numbered_styles)) {
        reader.notes.add(ImportNoteKind::Numbering, 1);
    }
    let page_break = paragraph_has_page_break(paragraph);
    let mut inlines = Vec::new();
    collect_paragraph_runs(paragraph, &mut inlines, reader)?;
    Ok(ParagraphDraft {
        pieces: split_at_breaks(inlines),
        align,
        indent_raw,
        lmargin_raw,
        page_break,
    })
}

/// 워드가 번호를 달아 보이는 문단인가(번호는 글에 없다). `numId` 0 = 번호 끔 · 문단에 없으면 스타일을 따른다.
fn is_numbered(properties: &WordNode, numbered_styles: &BTreeSet<String>) -> bool {
    properties
        .first_child("numPr")
        .and_then(|node| node.first_child("numId"))
        .and_then(|node| node.attribute("val"))
        .map_or_else(
            || {
                properties
                    .first_child("pStyle")
                    .and_then(|node| node.attribute("val"))
                    .is_some_and(|style| numbered_styles.contains(style))
            },
            |id| id != "0",
        )
}

/// 번호를 다는 스타일들(바탕 스타일에서 물려받은 것까지).
fn numbered_styles(styles: &WordNode) -> BTreeSet<String> {
    let named: Vec<(&str, &WordNode)> = styles
        .child_elements()
        .filter(|node| node.name.eq_ignore_ascii_case("style"))
        .filter_map(|node| Some((node.attribute("styleid")?, node)))
        .collect();
    let mut numbered = BTreeSet::new();
    loop {
        let before = numbered.len();
        for (id, style) in &named {
            let own = style.first_child("pPr");
            let based = style
                .first_child("basedOn")
                .and_then(|node| node.attribute("val"))
                .is_some_and(|base| numbered.contains(base));
            let number = own
                .and_then(|node| node.first_child("numPr"))
                .and_then(|node| node.first_child("numId"))
                .and_then(|node| node.attribute("val"));
            if number.map_or(based, |number| number != "0") {
                numbered.insert(id.to_string());
            }
        }
        if numbered.len() == before {
            return numbered;
        }
    }
}

fn collect_paragraph_runs(
    node: &WordNode,
    inlines: &mut Vec<DocxInlineSeed>,
    reader: &mut WordReader<'_>,
) -> Result<(), CoreError> {
    for child in node.child_elements() {
        match child.name.to_ascii_lowercase().as_str() {
            "ppr" | "tbl" => {}
            "r" => parse_word_run(child, inlines, reader)?,
            // 추적된 변경: 옮긴 글은 두 자리(moveFrom · moveTo)에 있어 그대로 읽으면 두 번 들어온다.
            "ins" | "moveto" if reader.read_only => collect_paragraph_runs(child, inlines, reader)?,
            "del" | "movefrom" if reader.read_only => {}
            "ins" | "del" | "moveto" | "movefrom" => return Err(reader.tracked_changes()),
            // 분수 · 합 기호는 구조라 글자만 이으면 다른 식이 된다. 글자뿐인 수식(「x=1」)은 보통 글로, 글줄 안의 첨자(「T₁」)는
            // 첨자 서식으로 받는다. 따로 놓인 수식(`oMathPara`)의 첨자는 【수학식 N】 그림감이라 거절한다.
            "omath" if !node.name.eq_ignore_ascii_case("oMathPara") && has_only_scripts(child) => {
                collect_equation(child, inlines, reader)?;
            }
            "omath" if !is_plain_equation(child) => {
                if !reader.read_only {
                    return Err(reader.equation());
                }
                push_docx_text(inlines, "[수식]".to_string(), Vec::new(), None);
            }
            "alternatecontent" => {
                collect_alternate(child, inlines, reader, collect_paragraph_runs)?;
            }
            "sdt" => {
                reader.note_placeholder(child);
                collect_paragraph_runs(child, inlines, reader)?;
            }
            _ => collect_paragraph_runs(child, inlines, reader)?,
        }
    }
    Ok(())
}

/// 글자뿐인 수식(워드가 마지막 고친 자리에 넣는 책갈피 · 맞춤법 표시는 속이 비어 있다).
fn is_plain_equation(node: &WordNode) -> bool {
    node.child_elements()
        .all(|part| part.name.eq_ignore_ascii_case("r") || part.child_elements().next().is_none())
}

/// 글자와 한 겹 첨자(`sSub` · `sSup` · `sSubSup`)뿐인 수식.
fn has_only_scripts(equation: &WordNode) -> bool {
    equation.child_elements().all(|part| {
        match part.name.to_ascii_lowercase().as_str() {
            "ssub" | "ssup" | "ssubsup" => part.child_elements().all(|piece| {
                match piece.name.to_ascii_lowercase().as_str() {
                    "e" | "sub" | "sup" => is_plain_equation(piece),
                    _ => true, // 속성(`sSubPr`)
                }
            }),
            "r" => true,
            _ => part.child_elements().next().is_none(),
        }
    })
}

fn collect_equation(
    node: &WordNode,
    inlines: &mut Vec<DocxInlineSeed>,
    reader: &mut WordReader<'_>,
) -> Result<(), CoreError> {
    for child in node.child_elements() {
        let name = child.name.to_ascii_lowercase();
        let script = match name.as_str() {
            "r" => {
                parse_word_run(child, inlines, reader)?;
                continue;
            }
            "ssub" | "ssup" | "ssubsup" | "e" => None,
            "sub" => Some(CharacterFormat::Subscript),
            "sup" => Some(CharacterFormat::Superscript),
            _ => continue,
        };
        let mut found = Vec::new();
        collect_equation(child, &mut found, reader)?;
        for mut seed in found {
            if let (Some(script), DocxInlineSeed::Text { formats, .. }) = (script, &mut seed) {
                formats.push(script);
            }
            inlines.push(seed);
        }
    }
    Ok(())
}

/// 런의 글자 모양.
struct RunStyle {
    formats: Vec<CharacterFormat>,
    size: Option<u32>,
    /// 기호 글꼴로 친 글이면 그 글꼴(소문자).
    symbol_font: Option<String>,
}

fn parse_word_run(
    run: &WordNode,
    inlines: &mut Vec<DocxInlineSeed>,
    reader: &mut WordReader<'_>,
) -> Result<(), CoreError> {
    let style = RunStyle {
        formats: word_run_formats(run),
        size: word_run_size(run),
        symbol_font: symbol_font(run),
    };
    collect_word_run_content(run, &style, inlines, reader)
}

/// 기호 글꼴이면 글자 「m」이 화면에는 「μ」다. 한글은 `eastAsia` 글꼴로 그리니 `ascii` 만 본다.
fn symbol_font(run: &WordNode) -> Option<String> {
    let font = run
        .first_child("rPr")?
        .first_child("rFonts")?
        .attribute("ascii")?
        .to_ascii_lowercase();
    matches!(
        font.as_str(),
        "symbol" | "wingdings" | "wingdings 2" | "wingdings 3" | "webdings"
    )
    .then_some(font)
}

/// 기호 글꼴로 친 글을 보이는 글자로 — 그대로 읽으면 「10 μm」이 「10 mm」가 된다.
fn symbol_text(text: &str, font: &str, reader: &WordReader<'_>) -> Result<String, CoreError> {
    let mut out = String::new();
    for ch in text.chars() {
        match ch {
            '!'..='~' => match symbol_glyph(font, ch as u32) {
                Some(glyph) => out.push(glyph),
                None if reader.read_only => out.push_str("[기호]"),
                None => return Err(reader.unknown_symbol()),
            },
            // 모르는 사용자 영역 글자는 그대로 두면 CP949 밖 글자로 물어본다.
            '\u{f020}'..='\u{f0ff}' => {
                out.push(symbol_glyph(font, ch as u32 & 0xff).unwrap_or(ch));
            }
            _ => out.push(ch),
        }
    }
    Ok(out)
}

fn collect_word_run_content(
    node: &WordNode,
    style: &RunStyle,
    inlines: &mut Vec<DocxInlineSeed>,
    reader: &mut WordReader<'_>,
) -> Result<(), CoreError> {
    let push = |inlines: &mut Vec<DocxInlineSeed>, text: String| {
        push_docx_text(inlines, text, style.formats.clone(), style.size);
    };
    for child in node.child_elements() {
        match child.name.to_ascii_lowercase().as_str() {
            // 선택적 하이픈(`softHyphen`)은 줄 끝에서만 보이는 자리라 글이 아니다.
            "rpr" | "lastrenderedpagebreak" | "instrtext" | "softhyphen" => {}
            "t" => {
                let text = child.text();
                push(
                    inlines,
                    match &style.symbol_font {
                        Some(font) => symbol_text(&text, font, reader)?,
                        None => text,
                    },
                );
            }
            "tab" => push(inlines, "\t".to_string()),
            "nobreakhyphen" => push(inlines, "-".to_string()),
            "sym" => {
                let text = match word_symbol(child) {
                    Some(symbol) => symbol.to_string(),
                    None if reader.read_only => "[기호]".to_string(),
                    None => return Err(reader.unknown_symbol()),
                };
                push(inlines, text);
            }
            "br" | "cr" => inlines.push(DocxInlineSeed::Break {
                page: child
                    .attribute("type")
                    .is_some_and(|value| !value.eq_ignore_ascii_case("textWrapping")),
            }),
            "footnotereference" | "endnotereference" => {
                reader.notes.add(ImportNoteKind::Footnote, 1);
            }
            "commentreference" => reader.notes.add(ImportNoteKind::Comment, 1),
            "pict" | "drawing" | "object" => {
                // ponytail: VML(`pict` · `object`)의 style 크기는 안 읽는다 — 그런 Word 가 오면 그때.
                let extent_mm = child.first_descendant("extent").and_then(|extent| {
                    let emu = |name| extent.attribute(name)?.parse::<f64>().ok();
                    Some((emu("cx")? / 36_000.0, emu("cy")? / 36_000.0))
                });
                let parts = DrawingParts::read(child);
                parts.note_losses(&mut reader.notes);
                let mut image_nodes = parts.pictures;
                image_nodes.sort_by_key(|image| image.name.eq_ignore_ascii_case("blip"));
                for image in image_nodes {
                    let relationship_id = image
                        .attribute("id")
                        .or_else(|| image.attribute("embed"))
                        .map(str::to_string)
                        .ok_or_else(|| document_error(reader.source));
                    inlines.push(DocxInlineSeed::Image {
                        relationship_id: reader.tolerate(relationship_id)?,
                        extent_mm,
                    });
                }
            }
            "alternatecontent" => {
                collect_alternate(child, inlines, reader, |branch, found, reader| {
                    collect_word_run_content(branch, style, found, reader)
                })?;
            }
            _ => collect_word_run_content(child, style, inlines, reader)?,
        }
    }
    Ok(())
}

/// `mc:AlternateContent` 는 같은 것을 두 벌(Choice · 옛 워드용 Fallback) 담는다 — 다 읽으면 그림이 두 번 들어온다.
/// 앞에서부터 보아 글이나 그림이 나온 첫 벌만 쓴다. 어느 벌에도 없으면(글상자뿐) 첫 벌의 알림만 남긴다.
fn collect_alternate(
    node: &WordNode,
    inlines: &mut Vec<DocxInlineSeed>,
    reader: &mut WordReader<'_>,
    collect: impl Fn(&WordNode, &mut Vec<DocxInlineSeed>, &mut WordReader<'_>) -> Result<(), CoreError>,
) -> Result<(), CoreError> {
    let before = reader.notes.clone();
    let mut first = None;
    for branch in node.child_elements() {
        reader.notes = before.clone();
        let mut found = Vec::new();
        collect(branch, &mut found, reader)?;
        if !found.is_empty() {
            inlines.append(&mut found);
            return Ok(());
        }
        first.get_or_insert_with(|| reader.notes.clone());
    }
    reader.notes = first.unwrap_or(before);
    Ok(())
}

/// 그림 개체(`drawing` · `pict` · `object`) 하나에 든 것. 그림만 옮기고 나머지는 수만 센다.
#[derive(Default)]
struct DrawingParts<'n> {
    /// VML `imagedata` · DrawingML `blip`.
    pictures: Vec<&'n WordNode>,
    /// 글이 든 글상자.
    text_boxes: u32,
    charts: u32,
    /// 글도 그림도 없는 도형(지시선 등).
    shapes: u32,
}

impl<'n> DrawingParts<'n> {
    fn read(node: &'n WordNode) -> Self {
        let mut parts = Self::default();
        for child in node.child_elements() {
            let mut inner = Self::default();
            match child.name.to_ascii_lowercase().as_str() {
                // 두 벌 담긴 자리는 그림이 있는 첫 벌만(없으면 첫 벌).
                "alternatecontent" => {
                    let mut branches: Vec<_> = child.child_elements().map(Self::read).collect();
                    let with_picture = branches
                        .iter()
                        .position(|branch| !branch.pictures.is_empty());
                    if !branches.is_empty() {
                        inner = branches.swap_remove(with_picture.unwrap_or(0));
                    }
                }
                name => {
                    inner = Self::read(child);
                    match name {
                        "imagedata" | "blip" => parts.pictures.push(child),
                        "txbxcontent" if !snippet(child).trim().is_empty() => inner.text_boxes += 1,
                        "chart" | "relids" => inner.charts += 1,
                        "wsp" if inner.text_boxes == 0 && inner.pictures.is_empty() => {
                            inner.shapes += 1;
                        }
                        _ => {}
                    }
                }
            }
            parts.pictures.append(&mut inner.pictures);
            parts.text_boxes += inner.text_boxes;
            parts.charts += inner.charts;
            parts.shapes += inner.shapes;
        }
        parts
    }

    fn note_losses(&self, notes: &mut NoteTaker) {
        notes.add(ImportNoteKind::TextBox, self.text_boxes);
        notes.add(ImportNoteKind::Chart, self.charts);
        let nothing_else = self.pictures.is_empty() && self.text_boxes == 0 && self.charts == 0;
        // 도형은 조각마다 세지 않고 개체마다 한 번.
        notes.add(
            ImportNoteKind::Shape,
            u32::from(self.shapes > 0 || nothing_else),
        );
    }
}

/// Symbol 글꼴의 0x20 부터 0x7E 까지(Adobe Symbol 부호 · `\0` = 대응 없는 자리).
const SYMBOL_LOW: &str = " !∀#∃%&∋()∗+,−./0123456789:;<=>?≅ΑΒΧΔΕΦΓΗΙϑΚΛΜΝΟΠΘΡΣΤΥςΩΞΨΖ[∴]⊥_\0αβχδεφγηιϕκλμνοπθρστυϖωξψζ{|}∼";
/// Symbol 글꼴의 0xA1 부터 0xE5 까지.
const SYMBOL_HIGH: &str =
    "ϒ′≤⁄∞ƒ♣♦♥♠↔←↑→↓°±″≥×∝∂•÷≠≡≈…\0\0\0ℵℑℜ℘⊗⊕∅∩∪⊃⊇⊄⊂⊆∈∉∠∇®©™∏√⋅¬∧∨⇔⇐⇑⇒⇓◊〈®©™∑";

/// 「기호」 삽입(`w:sym`)의 글자. 기호 글꼴의 부호(0xF000 대 · 0xFF 이하)는 아는 것만 옮기고, 그 밖은 유니코드 그대로다.
fn word_symbol(node: &WordNode) -> Option<char> {
    let code = u32::from_str_radix(node.attribute("char")?, 16).ok()?;
    if !matches!(code, 0..=0xff | 0xf000..=0xf0ff) {
        return char::from_u32(code)
            .filter(|ch| !ch.is_control() && !matches!(ch, '\u{e000}'..='\u{f8ff}'));
    }
    symbol_glyph(&node.attribute("font")?.to_ascii_lowercase(), code & 0xff)
}

/// 기호 글꼴(소문자 이름)의 부호(0xFF 이하)가 화면에 보이는 글자.
fn symbol_glyph(font: &str, code: u32) -> Option<char> {
    match font {
        "symbol" => match code {
            0x20..=0x7e => SYMBOL_LOW.chars().nth(code as usize - 0x20),
            0xa1..=0xe5 => SYMBOL_HIGH.chars().nth(code as usize - 0xa1),
            0xf1 => Some('〉'),
            0xf2 => Some('∫'),
            _ => None,
        }
        .filter(|ch| *ch != '\0'),
        // 「-->」를 치면 워드가 바꿔 넣는 화살표들.
        "wingdings" => match code {
            0xdf => Some('←'),
            0xe0 => Some('→'),
            0xe1 => Some('↑'),
            0xe2 => Some('↓'),
            _ => None,
        },
        _ => None,
    }
}

fn word_run_formats(run: &WordNode) -> Vec<CharacterFormat> {
    let Some(properties) = run.first_child("rPr") else {
        return Vec::new();
    };
    let mut formats = Vec::new();
    if properties.first_child("u").is_some_and(property_is_on) {
        formats.push(CharacterFormat::Underline);
    }
    if properties.first_child("b").is_some_and(property_is_on) {
        formats.push(CharacterFormat::Bold);
    }
    if properties.first_child("i").is_some_and(property_is_on) {
        formats.push(CharacterFormat::Italic);
    }
    if let Some(align) = properties
        .first_child("vertAlign")
        .and_then(|node| node.attribute("val"))
    {
        if align.eq_ignore_ascii_case("superscript") {
            formats.push(CharacterFormat::Superscript);
        } else if align.eq_ignore_ascii_case("subscript") {
            formats.push(CharacterFormat::Subscript);
        }
    }
    formats
}

/// 런이 명시한 글자 크기(하프포인트 `w:sz`)를 포인트로 준다.
///
/// 네이티브 저장본: 통특기는 크기를 명시하지 않은
/// 런을 font=12 로, `<w:sz w:val="20"/>`(=10pt)를 단 표 셀 런을 font=10 문자모양
/// (attr=0/font=10, attr=2/font=10)으로 기록한다. 크기 없는 런은 `None` 으로 두어
/// 방언 기본값이 그대로 쓰이게 한다. 글자 없는 이미지 런의 `w:sz w:val="2"` 는
/// 텍스트를 만들지 않으므로 문자모양이 되지 않는다.
fn word_run_size(run: &WordNode) -> Option<u32> {
    let value = run
        .first_child("rPr")?
        .first_child("sz")?
        .attribute("val")?
        .parse::<u32>()
        .ok()?;
    Some(value.div_ceil(2))
}

fn property_is_on(node: &WordNode) -> bool {
    !node.attribute("val").is_some_and(|value| {
        matches!(
            value.to_ascii_lowercase().as_str(),
            "0" | "false" | "off" | "none"
        )
    })
}

fn paragraph_has_page_break(paragraph: &WordNode) -> bool {
    let mut breaks = Vec::new();
    paragraph.descendants_named("br", &mut breaks);
    // 워드 문단 속성 「앞에서 쪽 나눔」(`w:pageBreakBefore` · `w:val="0|false"` 이면 끈 것).
    let mut before = Vec::new();
    paragraph.descendants_named("pageBreakBefore", &mut before);
    breaks.into_iter().any(|node| {
        node.attribute("type")
            .is_some_and(|value| value.eq_ignore_ascii_case("page"))
    }) || before.into_iter().any(|node| {
        !node
            .attribute("val")
            .is_some_and(|value| matches!(value, "0" | "false" | "off"))
    })
}

fn materialize_docx_inlines(
    document: &mut HmlDocument,
    image_sources: &mut Vec<DocxImageSource>,
    media: &BTreeMap<&str, &DocxMediaAsset>,
    paragraph_id: &str,
    cell_id: Option<&str>,
    seeds: Vec<DocxInlineSeed>,
    reader: &WordReader<'_>,
) -> Result<(Vec<HmlInline>, Vec<String>), CoreError> {
    let mut inlines = Vec::new();
    let mut image_ids = Vec::new();
    for seed in seeds {
        match seed {
            DocxInlineSeed::Text {
                text,
                formats,
                size,
            } => {
                push_hml_text(&mut inlines, text, formats, size);
            }
            DocxInlineSeed::Break { .. } => {}
            DocxInlineSeed::Image {
                relationship_id,
                extent_mm,
            } => {
                // 글만 읽을 때는 그림이 있다는 것만 남긴다.
                if reader.read_only {
                    image_ids.push(relationship_id);
                    continue;
                }
                let asset = media
                    .get(relationship_id.as_str())
                    .ok_or_else(|| relationships_error(reader.source))?;
                let occurrence = document.images.len() as u32;
                let image_id = format!("image:{occurrence}");
                let extension = Path::new(&asset.media_name)
                    .extension()
                    .and_then(|value| value.to_str())
                    .map(|value| value.to_ascii_lowercase())
                    .unwrap_or_else(|| "bin".to_string());
                let extension = if extension == "jpeg" {
                    "jpg".to_string()
                } else {
                    extension
                };
                let (width, height) = match extent_mm {
                    Some((width_mm, height_mm)) if width_mm > 0.0 && height_mm > 0.0 => {
                        // Word 크기 그대로 · HLT 쪽 본문(가로 174 · 세로 240mm)보다 크면 비율대로 줄이기만 한다.
                        let scale = (174.0 / width_mm).min(240.0 / height_mm).min(1.0);
                        let units = |mm: f64| ((mm * scale * 1000.0 / 282.0).round() as u32).max(1);
                        (units(width_mm), units(height_mm))
                    }
                    _ => {
                        let (width_mm, height_mm) =
                            fit_image_mm(asset.pixel_width, asset.pixel_height)?;
                        (
                            image_display_units(width_mm),
                            image_display_units(height_mm),
                        )
                    }
                };
                document.images.push(HmlImage {
                    id: image_id.clone(),
                    occurrence,
                    name: format!("pct{:05}.{extension}", occurrence + 1),
                    width: Some(width),
                    height: Some(height),
                    secondary_width: Some(secondary_image_units(width)),
                    secondary_height: Some(secondary_image_units(height)),
                    paragraph_id: Some(paragraph_id.to_string()),
                    cell_id: cell_id.map(str::to_string),
                });
                image_sources.push(DocxImageSource {
                    image_id: image_id.clone(),
                    relationship_id: asset.relationship_id.clone(),
                    target: asset.target.clone(),
                });
                image_ids.push(image_id.clone());
                inlines.push(HmlInline::Image { image_id });
            }
        }
    }
    Ok((inlines, image_ids))
}

fn fit_image_mm(pixel_width: u32, pixel_height: u32) -> Result<(u32, u32), CoreError> {
    if pixel_width == 0 || pixel_height == 0 {
        return Err(CoreError::new(
            ErrorCode::GeometryInvalid,
            "docx_image",
            false,
        ));
    }
    let scale = (152.0 / f64::from(pixel_width)).min(220.0 / f64::from(pixel_height));
    Ok((
        (f64::from(pixel_width) * scale).round() as u32,
        (f64::from(pixel_height) * scale).round() as u32,
    ))
}

fn image_display_units(mm: u32) -> u32 {
    (mm * 1000 + 141) / 282
}

fn secondary_image_units(primary: u32) -> u32 {
    (primary * 3 + 2) / 4
}

fn push_docx_text(
    inlines: &mut Vec<DocxInlineSeed>,
    text: String,
    formats: Vec<CharacterFormat>,
    size: Option<u32>,
) {
    if text.is_empty() {
        return;
    }
    if let Some(DocxInlineSeed::Text {
        text: previous,
        formats: previous_formats,
        size: previous_size,
    }) = inlines.last_mut()
        && *previous_formats == formats
        && *previous_size == size
    {
        previous.push_str(&text);
        return;
    }
    inlines.push(DocxInlineSeed::Text {
        text,
        formats,
        size,
    });
}

fn seed_text(seeds: &[DocxInlineSeed]) -> String {
    seeds
        .iter()
        .filter_map(|seed| match seed {
            DocxInlineSeed::Text { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

/// 문단 안 줄바꿈 자리에서 문단을 나눈다(한글 입력과 같다 — 이어 붙이면 「A;」「B」가 「A;B」가 된다).
/// 쪽 · 단 나누기는 앞뒤에 다 글이 있을 때만 나눈다. 빈 조각은 버린다 — 앞뒤 줄바꿈이 빈 문단을 만들지 않게.
fn split_at_breaks(seeds: Vec<DocxInlineSeed>) -> Vec<Vec<DocxInlineSeed>> {
    if !seeds
        .iter()
        .any(|seed| matches!(seed, DocxInlineSeed::Break { .. }))
    {
        return vec![seeds];
    }
    let blank = |piece: &[DocxInlineSeed]| seed_text(piece).trim().is_empty();
    let mut pieces = vec![Vec::new()];
    let mut line = Vec::new();
    let mut page = true;
    let mut close = |line: Vec<DocxInlineSeed>, page: bool| {
        let last: &mut Vec<DocxInlineSeed> = pieces.last_mut().expect("하나 이상");
        let before = seed_text(last);
        if page && (blank(last) || blank(&line)) {
            last.extend(line);
        } else if before.rfind('【') > before.rfind('】') && seed_text(&line).contains('】') {
            // 두 줄로 나눠 쓴 표제 하나 — 쪼개면 표제가 사라진다.
            join_in_line(last, line);
        } else {
            pieces.push(line);
        }
    };
    for seed in seeds {
        if let DocxInlineSeed::Break { page: next } = seed {
            close(std::mem::take(&mut line), page);
            page = next;
        } else {
            line.push(seed);
        }
    }
    close(line, page);
    let has_picture = |piece: &[DocxInlineSeed]| {
        piece
            .iter()
            .any(|seed| matches!(seed, DocxInlineSeed::Image { .. }))
    };
    if pieces
        .iter()
        .all(|piece| blank(piece) && !has_picture(piece))
    {
        return vec![pieces.into_iter().flatten().collect()];
    }
    pieces.retain(|piece| !blank(piece) || has_picture(piece));
    pieces
}

/// 칸은 글 한 줄이라 문단 · 줄바꿈 사이에 빈칸 하나를 둔다(한글 입력의 칸 줄바꿈과 같다) — 「10」「20」이 「1020」이 되지 않게.
/// 그림 옆이나 이미 빈칸이 있는 자리, 영문 명칭의 괄호(「장치{DEVICE}」) 앞에는 넣지 않는다.
fn join_in_line(line: &mut Vec<DocxInlineSeed>, next: Vec<DocxInlineSeed>) {
    if let (
        Some(DocxInlineSeed::Text {
            text: before, size, ..
        }),
        Some(DocxInlineSeed::Text { text: after, .. }),
    ) = (line.last(), next.first())
        && !before.ends_with(char::is_whitespace)
        && !after.starts_with(|ch: char| ch.is_whitespace() || matches!(ch, '{' | '}'))
    {
        let size = *size;
        push_docx_text(line, " ".to_string(), Vec::new(), size);
    }
    line.extend(next);
}

fn push_hml_text(
    inlines: &mut Vec<HmlInline>,
    text: String,
    formats: Vec<CharacterFormat>,
    size: Option<u32>,
) {
    if let Some(HmlInline::Text {
        text: previous,
        formats: previous_formats,
        size: previous_size,
    }) = inlines.last_mut()
        && *previous_formats == formats
        && *previous_size == size
    {
        previous.push_str(&text);
        return;
    }
    inlines.push(HmlInline::Text {
        text,
        formats,
        size,
    });
}

fn hml_inline_text(inlines: &[HmlInline]) -> String {
    inlines
        .iter()
        .filter_map(|inline| match inline {
            HmlInline::Text { text, .. } => Some(text.as_str()),
            HmlInline::Image { .. } => None,
        })
        .collect()
}

fn section_marker(text: &str) -> Option<String> {
    let text = text.trim();
    (text.starts_with('【') && text.ends_with('】')).then(|| text.to_string())
}

fn section_kind(title: &str) -> &'static str {
    let title = title.trim_matches(['【', '】', ' ']);
    if title.starts_with("표 ") {
        "table"
    } else if title.starts_with("도 ") {
        "figure"
    } else if title.starts_with("청구항") {
        "claim"
    } else {
        "section"
    }
}

fn section_level(title: &str) -> u32 {
    let title = title.trim_matches(['【', '】', ' ']);
    match section_kind(title) {
        "table" => 2,
        "claim" | "figure" => 1,
        _ => match title {
            "발명의 설명" | "청구범위" | "요약서" | "도면" => 0,
            "과제의 해결 수단" => 2,
            _ => 1,
        },
    }
}

fn normalize_word_align(value: &str) -> String {
    match value.to_ascii_lowercase().as_str() {
        "left" => "left",
        "center" => "center",
        "right" => "right",
        "both" | "distribute" | "thai_distribute" => "justified",
        _ => "justified",
    }
    .to_string()
}

fn empty_hml_summary() -> HmlSummary {
    HmlSummary {
        section_count: 0,
        top_level_paragraph_count: 0,
        content_paragraph_count: 0,
        table_count: 0,
        row_count: 0,
        cell_count: 0,
        image_count: 0,
    }
}

fn parse_word_xml(bytes: &[u8], source: &str) -> Result<WordNode, CoreError> {
    let text = std::str::from_utf8(bytes).map_err(|_| document_error(source))?;
    let mut reader = Reader::from_str(text);
    reader.config_mut().trim_text(false);
    let mut stack = Vec::new();
    let mut root = None;
    loop {
        match reader.read_event().map_err(|_| document_error(source))? {
            Event::Start(start) => stack.push(word_node(&reader, &start, source)?),
            Event::Empty(start) => {
                let node = word_node(&reader, &start, source)?;
                append_word_node(&mut stack, &mut root, node, source)?;
            }
            Event::End(_) => {
                let node = stack.pop().ok_or_else(|| document_error(source))?;
                append_word_node(&mut stack, &mut root, node, source)?;
            }
            Event::Text(value) => {
                if let Some(parent) = stack.last_mut() {
                    let decoded = value.decode().map_err(|_| document_error(source))?;
                    let unescaped = quick_xml::escape::unescape(&decoded)
                        .map_err(|_| document_error(source))?;
                    parent
                        .content
                        .push(WordContent::Text(unescaped.into_owned()));
                }
            }
            Event::CData(value) => {
                if let Some(parent) = stack.last_mut() {
                    parent.content.push(WordContent::Text(
                        value
                            .decode()
                            .map_err(|_| document_error(source))?
                            .into_owned(),
                    ));
                }
            }
            Event::GeneralRef(reference) => {
                if let Some(parent) = stack.last_mut() {
                    let name = reference.decode().map_err(|_| document_error(source))?;
                    let character =
                        resolve_xml_reference(&name).ok_or_else(|| document_error(source))?;
                    parent
                        .content
                        .push(WordContent::Text(character.to_string()));
                }
            }
            Event::Eof => break,
            Event::Decl(_) | Event::PI(_) | Event::Comment(_) | Event::DocType(_) => {}
        }
    }
    if !stack.is_empty() {
        return Err(document_error(source));
    }
    root.ok_or_else(|| document_error(source))
}

fn word_node(
    reader: &Reader<&[u8]>,
    start: &quick_xml::events::BytesStart<'_>,
    source: &str,
) -> Result<WordNode, CoreError> {
    let raw_name = start.name();
    let qualified = std::str::from_utf8(raw_name.as_ref()).map_err(|_| document_error(source))?;
    let name = qualified
        .rsplit_once(':')
        .map_or(qualified, |(_, local)| local)
        .to_string();
    let mut attributes = BTreeMap::new();
    for attribute in start.attributes() {
        let attribute = attribute.map_err(|_| document_error(source))?;
        let qualified =
            std::str::from_utf8(attribute.key.as_ref()).map_err(|_| document_error(source))?;
        let key = qualified
            .rsplit_once(':')
            .map_or(qualified, |(_, local)| local)
            .to_ascii_lowercase();
        let value = attribute
            .decoded_and_normalized_value(quick_xml::XmlVersion::Implicit1_0, reader.decoder())
            .map_err(|_| document_error(source))?
            .into_owned();
        attributes.insert(key, value);
    }
    Ok(WordNode {
        name,
        attributes,
        content: Vec::new(),
    })
}

fn append_word_node(
    stack: &mut [WordNode],
    root: &mut Option<WordNode>,
    node: WordNode,
    source: &str,
) -> Result<(), CoreError> {
    if let Some(parent) = stack.last_mut() {
        parent.content.push(WordContent::Element(node));
    } else if root.is_none() {
        *root = Some(node);
    } else {
        return Err(document_error(source));
    }
    Ok(())
}

pub(crate) fn resolve_xml_reference(name: &str) -> Option<char> {
    match name {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        _ if name.starts_with("#x") || name.starts_with("#X") => {
            u32::from_str_radix(&name[2..], 16)
                .ok()
                .and_then(char::from_u32)
        }
        _ if name.starts_with('#') => name[1..].parse().ok().and_then(char::from_u32),
        _ => None,
    }
}

fn document_error(source: &str) -> CoreError {
    let mut error = CoreError::new(ErrorCode::StructureInvalid, "docx_document", false);
    error.source = safe_source(source);
    error
}

fn table_error(source: &str) -> CoreError {
    let mut error = CoreError::new(ErrorCode::GeometryInvalid, "docx_table", false);
    error.source = safe_source(source);
    error
}

fn index_parts(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    source: &str,
) -> Result<BTreeMap<String, PartInfo>, CoreError> {
    let mut parts = BTreeMap::new();
    let mut folded = BTreeSet::new();
    for index in 0..archive.len() {
        let file = archive.by_index(index).map_err(|_| package_error(source))?;
        if file.encrypted() {
            return Err(package_error(source));
        }
        let name = std::str::from_utf8(file.name_raw()).map_err(|_| package_error(source))?;
        validate_part_name(name, source)?;
        if file.is_dir() {
            continue;
        }
        let key = name.to_ascii_lowercase();
        if !folded.insert(key) || parts.contains_key(name) {
            return Err(duplicate_part_error(source));
        }
        parts.insert(
            name.to_string(),
            PartInfo {
                index,
                size: file.size(),
            },
        );
    }
    Ok(parts)
}

fn validate_part_name(name: &str, source: &str) -> Result<(), CoreError> {
    let unsafe_name = name.is_empty()
        || name.starts_with('/')
        || name.starts_with('\\')
        || name.contains('\\')
        || name.contains(':')
        || name
            .split('/')
            .any(|segment| segment == ".." || segment.is_empty());
    if unsafe_name {
        let mut error = CoreError::new(ErrorCode::PathNotAllowed, "docx_package", false);
        error.source = safe_source(source);
        return Err(error);
    }
    Ok(())
}

fn required_part<'a>(
    parts: &'a BTreeMap<String, PartInfo>,
    name: &str,
    code: ErrorCode,
    source: &str,
) -> Result<&'a PartInfo, CoreError> {
    parts.get(name).ok_or_else(|| {
        let mut error = CoreError::new(code, "docx_package", false);
        error.source = safe_source(source);
        error
    })
}

fn read_part(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    part: &PartInfo,
    source: &str,
) -> Result<Vec<u8>, CoreError> {
    let mut file = archive
        .by_index(part.index)
        .map_err(|_| package_error(source))?;
    let capacity = usize::try_from(part.size).map_err(|_| part_limit_error(source))?;
    let mut bytes = Vec::with_capacity(capacity);
    file.read_to_end(&mut bytes)
        .map_err(|error| io_error(&error, "docx_package", source))?;
    if bytes.len() as u64 != part.size {
        return Err(package_error(source));
    }
    Ok(bytes)
}

fn parse_image_relationships(bytes: &[u8], source: &str) -> Result<Vec<Relationship>, CoreError> {
    let text = std::str::from_utf8(bytes).map_err(|_| relationships_error(source))?;
    let mut reader = Reader::from_str(text);
    reader.config_mut().trim_text(true);
    let mut relationships = Vec::new();
    loop {
        match reader
            .read_event()
            .map_err(|_| relationships_error(source))?
        {
            Event::Start(start) | Event::Empty(start)
                if start.name().as_ref().eq_ignore_ascii_case(b"Relationship") =>
            {
                let mut attributes = BTreeMap::new();
                for attribute in start.attributes() {
                    let attribute = attribute.map_err(|_| relationships_error(source))?;
                    let key = std::str::from_utf8(attribute.key.as_ref())
                        .map_err(|_| relationships_error(source))?
                        .to_ascii_lowercase();
                    let value = attribute
                        .decoded_and_normalized_value(
                            quick_xml::XmlVersion::Implicit1_0,
                            reader.decoder(),
                        )
                        .map_err(|_| relationships_error(source))?
                        .into_owned();
                    attributes.insert(key, value);
                }
                let relationship_type = attributes.get("type").cloned().unwrap_or_default();
                let external = attributes
                    .get("targetmode")
                    .is_some_and(|value| value.eq_ignore_ascii_case("external"));
                if relationship_type.ends_with("/image") && !external {
                    relationships.push(Relationship {
                        id: attributes
                            .get("id")
                            .cloned()
                            .ok_or_else(|| relationships_error(source))?,
                        target: attributes
                            .get("target")
                            .cloned()
                            .ok_or_else(|| relationships_error(source))?,
                    });
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(relationships)
}

fn normalize_relationship_target(target: &str, source: &str) -> Result<String, CoreError> {
    if target.is_empty()
        || target.starts_with('/')
        || target.starts_with('\\')
        || target.contains('\\')
        || target.contains(':')
        || target
            .split('/')
            .any(|segment| segment == ".." || segment.is_empty())
    {
        return Err(relationships_error(source));
    }
    Ok(format!("word/{target}"))
}

fn package_error(source: &str) -> CoreError {
    let mut error = CoreError::new(ErrorCode::UnsupportedFormat, "docx_package", false);
    error.source = safe_source(source);
    error
}

fn duplicate_part_error(source: &str) -> CoreError {
    let mut error = CoreError::new(ErrorCode::StructureInvalid, "docx_package", false);
    error.source = safe_source(source);
    error
}

/// 그림 크기를 해독하지 못했다(EMF · WMF 등) — 오류 코드 · phase 는 관계 오류와 같고 안내만 덧붙인다.
fn picture_unreadable_error(source: &str) -> CoreError {
    let mut error = relationships_error(source);
    error.message = "이 워드에는 서안이 읽지 못하는 그림(EMF 등)이 있어 HLT 로 만들 수 없습니다. \
                     그림을 PNG · JPG 로 바꾼 KIPO 포맷 워드로 다시 시도하세요."
        .to_string();
    error
        .details
        .insert("reason".to_string(), "picture_unreadable".to_string());
    error
}

fn relationships_error(source: &str) -> CoreError {
    let mut error = CoreError::new(ErrorCode::StructureInvalid, "docx_relationships", false);
    error.source = safe_source(source);
    error
}

fn part_limit_error(source: &str) -> CoreError {
    let mut error = CoreError::new(ErrorCode::SizeLimitExceeded, "docx_package", false);
    error.source = safe_source(source);
    error
}
