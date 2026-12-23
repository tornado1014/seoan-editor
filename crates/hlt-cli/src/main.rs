#![allow(clippy::result_large_err)]

use std::{
    fs::File,
    io::{self, Read, Write},
    path::Path,
};

use hlt_core::{
    CONTRACT_VERSION, CellFormatEditPlan, CellFormatEditRequest, CellFormatEditSaveResult,
    CharacterFormat, CoreError, DocxPackageSummary, EditPlan, ErrorCode, ExactTextEditRequest,
    FormatEditPlan, FormatEditRequest, FormatEditSaveResult, GeneratedHltSaveResult,
    GeneratedImagePayload, GenerationDialect, HmlDocument, HmlSummary, InspectOptions,
    InspectSummary, KipoXmlDialect, SaveAsNewResult, TableEditPlan, TableEditRequest,
    TableEditSaveResult, VariableEditSaveResult, VerifyOptions, VerifyResult, WriteOptions,
    apply_table_edits, hml_semantic_sha256, inspect_cell_format_inventory, inspect_docx_path,
    inspect_format_inventory, inspect_hml_path, inspect_kipo_xml_path, inspect_path,
    plan_cell_format_edits, plan_format_edits, plan_table_edits, plan_variable_text_edits,
    repack_as_new, save_cell_format_edits_as_new, save_format_edits_as_new,
    save_generated_hlt_as_new, save_new_document_as_new, save_variable_text_as_new, verify_path,
};
use serde::Serialize;

mod audit;
mod check;
mod commands;
mod render;

const EXIT_OK: u8 = 0;
const EXIT_VERIFY_FAILED: u8 = 2;
const EXIT_USAGE: u8 = 64;
const MAX_OPERATIONS_FILE_BYTES: u64 = 5 * 1024 * 1024;
const MAX_EDIT_OPERATIONS: usize = 500;
const MAX_FORMAT_RUNS: usize = 5_000;
const MAX_REPLACEMENT_UTF8_BYTES: usize = 4 * 1024 * 1024;

#[derive(Serialize)]
pub struct CommandEnvelope<T> {
    pub contract_version: u32,
    pub request_id: String,
    pub command: String,
    pub ok: bool,
    pub document_id: Option<String>,
    #[serde(with = "option_u64_string")]
    pub revision: Option<u64>,
    pub result: Option<T>,
    pub warnings: Vec<String>,
    pub error: Option<CoreError>,
}

#[derive(Serialize)]
pub struct InspectPage {
    pub source: String,
    pub summary: InspectSummary,
    pub kind: String,
    #[serde(with = "u64_string")]
    pub cursor: u64,
    pub limit: u16,
    #[serde(with = "option_u64_string")]
    pub next_cursor: Option<u64>,
    pub has_more: bool,
    pub items: Vec<serde_json::Value>,
}

#[derive(Serialize)]
pub struct HmlInspectPage {
    pub source: String,
    pub source_sha256: String,
    pub encoding: String,
    pub title: String,
    pub fonts: Vec<String>,
    pub summary: HmlSummary,
    pub kind: String,
    #[serde(with = "u64_string")]
    pub cursor: u64,
    pub limit: u16,
    #[serde(with = "option_u64_string")]
    pub next_cursor: Option<u64>,
    pub has_more: bool,
    pub items: Vec<serde_json::Value>,
}

#[derive(Serialize)]
pub struct KipoXmlInspectPage {
    pub source: String,
    pub source_sha256: String,
    pub input_encoding: String,
    pub document_root: String,
    pub dialect: KipoXmlDialect,
    pub invention_title: String,
    pub semantic_sha256: String,
    pub page: HmlInspectPage,
}

#[derive(Serialize)]
pub struct DocxInspectPage {
    pub source: String,
    pub source_sha256: String,
    pub semantic_sha256: String,
    pub package: DocxPackageSummary,
    pub page_break_count: u32,
    pub kind: String,
    #[serde(with = "u64_string")]
    pub cursor: u64,
    pub limit: u16,
    #[serde(with = "option_u64_string")]
    pub next_cursor: Option<u64>,
    pub has_more: bool,
    pub page: Option<HmlInspectPage>,
    pub media_items: Vec<serde_json::Value>,
}

#[derive(Serialize)]
pub struct FormatSpanItem {
    pub paragraph_id: String,
    pub start: u32,
    pub end: u32,
    pub raw_code: u32,
    pub raw_attr: u32,
    pub formats: Vec<CharacterFormat>,
}

#[derive(Serialize)]
pub struct FormatInventoryPage {
    pub source: String,
    pub source_sha256: String,
    #[serde(with = "u64_string")]
    pub paragraph_count: u64,
    #[serde(with = "u64_string")]
    pub formatted_span_count: u64,
    #[serde(with = "u64_string")]
    pub unresolved_count: u64,
    #[serde(with = "u64_string")]
    pub cursor: u64,
    pub limit: u16,
    #[serde(with = "option_u64_string")]
    pub next_cursor: Option<u64>,
    pub has_more: bool,
    pub items: Vec<FormatSpanItem>,
}

#[derive(Serialize)]
pub struct CellFormatSpanItem {
    pub cell_id: String,
    pub table_id: String,
    pub start: u32,
    pub end: u32,
    pub raw_code: u32,
    pub raw_attr: u32,
    pub formats: Vec<CharacterFormat>,
}

#[derive(Serialize)]
pub struct CellFormatInventoryPage {
    pub source: String,
    pub source_sha256: String,
    #[serde(with = "u64_string")]
    pub cell_count: u64,
    #[serde(with = "u64_string")]
    pub formatted_span_count: u64,
    #[serde(with = "u64_string")]
    pub unresolved_count: u64,
    #[serde(with = "u64_string")]
    pub cursor: u64,
    pub limit: u16,
    #[serde(with = "option_u64_string")]
    pub next_cursor: Option<u64>,
    pub has_more: bool,
    pub items: Vec<CellFormatSpanItem>,
}

fn main() {
    // 지난 실행이 죽어 남긴 해제본 폴더를 치운다(실패는 무시).
    hlt_core::sweep_stale_spools();
    let mut stdout = io::stdout().lock();
    let mut stderr = io::stderr().lock();
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let started = std::time::Instant::now();
    let (exit_code, outcome) = run_recorded(argv.clone(), &mut stdout, &mut stderr);
    audit::record(&argv, exit_code, &outcome, started.elapsed());
    std::process::exit(i32::from(exit_code));
}

/// 전역 플래그 `--allow-large`(어느 자리든): 풀면 1GiB 를 넘는 문서도 묻지 않고 연다. 환경변수 `SEOAN_ALLOW_LARGE=1` 은 기본값을 켠다.
/// 돌려주는 값 = 종료 코드 · 감사 로그에 적을 결과(stdout 봉투에서 읽은 것).
fn run_recorded<I, O, E>(args: I, stdout: &mut O, stderr: &mut E) -> (u8, audit::Outcome)
where
    I: IntoIterator<Item = String>,
    O: Write,
    E: Write,
{
    let mut args: Vec<String> = args.into_iter().collect();
    let before = args.len();
    args.retain(|arg| arg != "--allow-large");
    let flagged = args.len() != before;
    if flagged {
        hlt_core::set_allow_large(true);
    }
    let mut tee = Tee {
        inner: stdout,
        seen: Vec::new(),
    };
    let code = run_command(args, &mut tee, stderr);
    if flagged {
        hlt_core::set_allow_large(false);
    }
    // 큰 문서 거절 안내: 크기는 stdout 오류 봉투(`details.inflated_bytes`)에서 읽는다.
    if code != EXIT_OK
        && let Some(bytes) = tee.large_document_bytes()
    {
        let _ = writeln!(
            stderr,
            "이 문서는 풀면 {:.1}GB 입니다. 계속하려면 --allow-large 를 붙이거나 SEOAN_ALLOW_LARGE=1 을 두세요.",
            bytes as f64 / 1_000_000_000.0
        );
    }
    (code, audit::Outcome::from_stdout(&tee.seen))
}

/// stdout 을 그대로 흘리며 내용을 모아 둔다(오류 봉투를 다시 읽기 위해).
struct Tee<'a, O: Write> {
    inner: &'a mut O,
    seen: Vec<u8>,
}

impl<O: Write> Write for Tee<'_, O> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let written = self.inner.write(buf)?;
        self.seen.extend_from_slice(&buf[..written]);
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

impl<O: Write> Tee<'_, O> {
    fn large_document_bytes(&self) -> Option<u64> {
        self.seen.split(|byte| *byte == b'\n').find_map(|line| {
            let envelope: serde_json::Value = serde_json::from_slice(line).ok()?;
            let error = envelope.get("error")?;
            (error.get("code")? == "large_document")
                .then(|| {
                    error
                        .get("details")?
                        .get("inflated_bytes")?
                        .as_str()?
                        .parse()
                        .ok()
                })
                .flatten()
        })
    }
}

fn run_command<O, E>(args: Vec<String>, stdout: &mut O, stderr: &mut E) -> u8
where
    O: Write,
    E: Write,
{
    let name = args.first().map(String::as_str).unwrap_or_default();
    if matches!(name, "help" | "--help" | "-h") {
        return commands::run_help(args.get(1).map(String::as_str), stdout);
    }
    let Some(def) = commands::find(name) else {
        return commands::unknown(name, stdout);
    };
    if args
        .get(1)
        .is_some_and(|arg| arg == "--help" || arg == "-h")
    {
        return commands::run_help(Some(name), stdout);
    }
    (def.run)(&args, stdout, stderr)
}

/// 사용법 오류 봉투(사용법 문장은 `error_envelope` 이 명령 표에서 붙인다).
fn usage_error(command: &str, stdout: &mut impl Write) -> u8 {
    let error = CoreError::new(ErrorCode::VerificationFailed, "usage", false);
    let _ = write_envelope(stdout, &error_envelope::<serde_json::Value>(command, error));
    EXIT_USAGE
}

fn run_export_docx(args: &[String], stdout: &mut impl Write) -> u8 {
    run_file_command(args, stdout, |input, output| {
        let bytes = hlt_core::EditorSession::open(input)?.docx()?;
        std::fs::write(output, &bytes)
            .map_err(|_| CoreError::new(ErrorCode::IoError, "write", false))?;
        Ok(serde_json::json!({ "bytes": bytes.len() }))
    })
}

fn run_open_package(args: &[String], stdout: &mut impl Write) -> u8 {
    run_file_command_with_warnings(args, stdout, |input, output, warnings| {
        let work =
            tempfile::tempdir().map_err(|_| CoreError::new(ErrorCode::IoError, "work", false))?;
        let (numbers, notes) =
            hlt_core::hlt_from_package_with_notes(input, work.path(), output)?;
        *warnings = import_warnings(&notes);
        Ok(serde_json::json!({ "paragraph_numbers": numbers }))
    })
}

fn run_verify<O: Write, E: Write>(args: &[String], stdout: &mut O, stderr: &mut E) -> u8 {
    let (input, human) = match args {
        [_, input] => (input, false),
        [_, input, flag] if flag == "--human" => (input, true),
        _ => return usage_error("verify", stdout),
    };

    match verify_path(Path::new(input), VerifyOptions::default()) {
        Ok(result) => {
            let source = result.source.clone();
            let envelope = success_envelope("verify", result);
            if write_envelope(stdout, &envelope).is_err() {
                return EXIT_VERIFY_FAILED;
            }
            if human {
                let _ = writeln!(stderr, "HLT 검증 성공: {source}");
            }
            EXIT_OK
        }
        Err(error) => {
            let code = error.code;
            let envelope: CommandEnvelope<VerifyResult> = error_envelope("verify", error);
            let _ = write_envelope(stdout, &envelope);
            if human {
                let _ = writeln!(stderr, "HLT 검증 실패: {code}");
            }
            EXIT_VERIFY_FAILED
        }
    }
}

fn run_inspect_docx<O: Write, E: Write>(args: &[String], stdout: &mut O, _stderr: &mut E) -> u8 {
    let Some(input) = args.get(1) else {
        return inspect_docx_usage(stdout);
    };
    let mut kind = "summary".to_string();
    let mut cursor = 0_u64;
    let mut limit = 100_u16;
    let mut index = 2_usize;
    while index < args.len() {
        let flag = args[index].as_str();
        let Some(value) = args.get(index + 1) else {
            return inspect_docx_usage(stdout);
        };
        match flag {
            "--kind"
                if matches!(
                    value.as_str(),
                    "summary" | "sections" | "paragraphs" | "tables" | "cells" | "images" | "media"
                ) =>
            {
                kind = value.clone()
            }
            "--cursor" => match value.parse::<u64>() {
                Ok(parsed) => cursor = parsed,
                Err(_) => return inspect_docx_usage(stdout),
            },
            "--limit" => match value.parse::<u16>() {
                Ok(parsed) if (1..=500).contains(&parsed) => limit = parsed,
                _ => return inspect_docx_usage(stdout),
            },
            _ => return inspect_docx_usage(stdout),
        }
        index += 2;
    }
    match inspect_docx_path(Path::new(input)) {
        Ok(result) => {
            let warnings = import_warnings(&result.notes);
            let semantic_sha256 = hml_semantic_sha256(&result.document);
            let (page, media_items, next_cursor, has_more) = if kind == "media" {
                let (items, next, more) = paginate(&result.media, cursor, limit);
                (None, items, next, more)
            } else {
                let document = result.document;
                let (items, next, more) = match kind.as_str() {
                    "summary" => (Vec::new(), None, false),
                    "sections" => paginate(&document.sections, cursor, limit),
                    "paragraphs" => paginate(&document.paragraphs, cursor, limit),
                    "tables" => paginate(&document.tables, cursor, limit),
                    "cells" => paginate(&document.cells, cursor, limit),
                    "images" => paginate(&document.images, cursor, limit),
                    _ => unreachable!("validated"),
                };
                let page = HmlInspectPage {
                    source: result.source.clone(),
                    source_sha256: result.source_sha256.clone(),
                    encoding: document.encoding,
                    title: document.title,
                    fonts: document.fonts,
                    summary: document.summary,
                    kind: kind.clone(),
                    cursor,
                    limit,
                    next_cursor: next,
                    has_more: more,
                    items,
                };
                (Some(page), Vec::new(), next, more)
            };
            let response = DocxInspectPage {
                source: result.source,
                source_sha256: result.source_sha256,
                semantic_sha256,
                package: result.package,
                page_break_count: result.page_breaks.len() as u32,
                kind,
                cursor,
                limit,
                next_cursor,
                has_more,
                page,
                media_items,
            };
            let mut envelope = success_envelope("inspect-docx", response);
            envelope.warnings = warnings;
            if write_envelope(stdout, &envelope).is_err() {
                return EXIT_VERIFY_FAILED;
            }
            EXIT_OK
        }
        Err(error) => {
            let envelope: CommandEnvelope<DocxInspectPage> = error_envelope("inspect-docx", error);
            let _ = write_envelope(stdout, &envelope);
            EXIT_VERIFY_FAILED
        }
    }
}

fn run_inspect_kipo_xml<O: Write, E: Write>(args: &[String], stdout: &mut O, stderr: &mut E) -> u8 {
    let Some(input) = args.get(1) else {
        return inspect_kipo_xml_usage(stdout);
    };
    let mut kind = "summary".to_string();
    let mut cursor = 0_u64;
    let mut limit = 100_u16;
    let mut human = false;
    let mut index = 2_usize;
    while index < args.len() {
        match args[index].as_str() {
            "--human" => {
                human = true;
                index += 1;
            }
            "--kind" | "--cursor" | "--limit" => {
                let flag = args[index].as_str();
                let Some(value) = args.get(index + 1) else {
                    return inspect_kipo_xml_usage(stdout);
                };
                match flag {
                    "--kind"
                        if matches!(
                            value.as_str(),
                            "summary" | "sections" | "paragraphs" | "tables" | "cells" | "images"
                        ) =>
                    {
                        kind = value.clone();
                    }
                    "--cursor" => match value.parse::<u64>() {
                        Ok(parsed) => cursor = parsed,
                        Err(_) => return inspect_kipo_xml_usage(stdout),
                    },
                    "--limit" => match value.parse::<u16>() {
                        Ok(parsed) if (1..=500).contains(&parsed) => limit = parsed,
                        _ => return inspect_kipo_xml_usage(stdout),
                    },
                    _ => return inspect_kipo_xml_usage(stdout),
                }
                index += 2;
            }
            _ => return inspect_kipo_xml_usage(stdout),
        }
    }

    match inspect_kipo_xml_path(Path::new(input)) {
        Ok(result) => {
            let document = result.document;
            let (items, next_cursor, has_more) = match kind.as_str() {
                "summary" => (Vec::new(), None, false),
                "sections" => paginate(&document.sections, cursor, limit),
                "paragraphs" => paginate(&document.paragraphs, cursor, limit),
                "tables" => paginate(&document.tables, cursor, limit),
                "cells" => paginate(&document.cells, cursor, limit),
                "images" => paginate(&document.images, cursor, limit),
                _ => unreachable!("kind validated above"),
            };
            let semantic_sha256 = hml_semantic_sha256(&document);
            let page = HmlInspectPage {
                source: result.source.clone(),
                source_sha256: result.source_sha256.clone(),
                encoding: result.input_encoding.clone(),
                title: document.title,
                fonts: document.fonts,
                summary: document.summary,
                kind,
                cursor,
                limit,
                next_cursor,
                has_more,
                items,
            };
            let source = result.source;
            let response = KipoXmlInspectPage {
                source: source.clone(),
                source_sha256: result.source_sha256,
                input_encoding: result.input_encoding,
                document_root: result.document_root,
                dialect: result.dialect,
                invention_title: result.invention_title,
                semantic_sha256,
                page,
            };
            let envelope = success_envelope("inspect-kipo-xml", response);
            if write_envelope(stdout, &envelope).is_err() {
                return EXIT_VERIFY_FAILED;
            }
            if human {
                let _ = writeln!(stderr, "KIPO XML 구조 검사 성공: {source}");
            }
            EXIT_OK
        }
        Err(error) => {
            let code = error.code;
            let envelope: CommandEnvelope<KipoXmlInspectPage> =
                error_envelope("inspect-kipo-xml", error);
            let _ = write_envelope(stdout, &envelope);
            if human {
                let _ = writeln!(stderr, "KIPO XML 구조 검사 실패: {code}");
            }
            EXIT_VERIFY_FAILED
        }
    }
}

fn run_inspect_hml<O: Write, E: Write>(args: &[String], stdout: &mut O, stderr: &mut E) -> u8 {
    let Some(input) = args.get(1) else {
        return inspect_hml_usage(stdout);
    };
    let mut kind = "summary".to_string();
    let mut cursor = 0_u64;
    let mut limit = 100_u16;
    let mut human = false;
    let mut index = 2_usize;
    while index < args.len() {
        match args[index].as_str() {
            "--human" => {
                human = true;
                index += 1;
            }
            "--kind" | "--cursor" | "--limit" => {
                let flag = args[index].as_str();
                let Some(value) = args.get(index + 1) else {
                    return inspect_hml_usage(stdout);
                };
                match flag {
                    "--kind"
                        if matches!(
                            value.as_str(),
                            "summary" | "sections" | "paragraphs" | "tables" | "cells" | "images"
                        ) =>
                    {
                        kind = value.clone();
                    }
                    "--cursor" => match value.parse::<u64>() {
                        Ok(parsed) => cursor = parsed,
                        Err(_) => return inspect_hml_usage(stdout),
                    },
                    "--limit" => match value.parse::<u16>() {
                        Ok(parsed) if (1..=500).contains(&parsed) => limit = parsed,
                        _ => return inspect_hml_usage(stdout),
                    },
                    _ => return inspect_hml_usage(stdout),
                }
                index += 2;
            }
            _ => return inspect_hml_usage(stdout),
        }
    }

    match inspect_hml_path(Path::new(input)) {
        Ok(document) => {
            let (items, next_cursor, has_more) = match kind.as_str() {
                "summary" => (Vec::new(), None, false),
                "sections" => paginate(&document.sections, cursor, limit),
                "paragraphs" => paginate(&document.paragraphs, cursor, limit),
                "tables" => paginate(&document.tables, cursor, limit),
                "cells" => paginate(&document.cells, cursor, limit),
                "images" => paginate(&document.images, cursor, limit),
                _ => unreachable!("kind validated above"),
            };
            let source = document.source.clone();
            let page = HmlInspectPage {
                source: source.clone(),
                source_sha256: document.source_sha256,
                encoding: document.encoding,
                title: document.title,
                fonts: document.fonts,
                summary: document.summary,
                kind,
                cursor,
                limit,
                next_cursor,
                has_more,
                items,
            };
            let envelope = success_envelope("inspect-hml", page);
            if write_envelope(stdout, &envelope).is_err() {
                return EXIT_VERIFY_FAILED;
            }
            if human {
                let _ = writeln!(stderr, "HML 구조 검사 성공: {source}");
            }
            EXIT_OK
        }
        Err(error) => {
            let code = error.code;
            let envelope: CommandEnvelope<HmlInspectPage> = error_envelope("inspect-hml", error);
            let _ = write_envelope(stdout, &envelope);
            if human {
                let _ = writeln!(stderr, "HML 구조 검사 실패: {code}");
            }
            EXIT_VERIFY_FAILED
        }
    }
}

fn run_inspect_formats(args: &[String], stdout: &mut impl Write) -> u8 {
    let Some(input) = args.get(1) else {
        return inspect_formats_usage(stdout);
    };
    let mut cursor = 0_u64;
    let mut limit = 100_u16;
    let mut index = 2_usize;
    while index < args.len() {
        let flag = args[index].as_str();
        let Some(value) = args.get(index + 1) else {
            return inspect_formats_usage(stdout);
        };
        match flag {
            "--cursor" => match value.parse::<u64>() {
                Ok(parsed) => cursor = parsed,
                Err(_) => return inspect_formats_usage(stdout),
            },
            "--limit" => match value.parse::<u16>() {
                Ok(parsed) if (1..=500).contains(&parsed) => limit = parsed,
                _ => return inspect_formats_usage(stdout),
            },
            _ => return inspect_formats_usage(stdout),
        }
        index += 2;
    }

    match inspect_format_inventory(Path::new(input)) {
        Ok(inventory) => {
            let paragraph_count = inventory.paragraphs.len() as u64;
            let unresolved_count = inventory.unresolved.len() as u64;
            let spans: Vec<FormatSpanItem> = inventory
                .paragraphs
                .into_iter()
                .flat_map(|paragraph| paragraph.spans)
                .map(|span| FormatSpanItem {
                    paragraph_id: span.paragraph_id,
                    start: span.start,
                    end: span.end,
                    raw_code: span.raw_code,
                    raw_attr: span.raw_attr,
                    formats: span.formats,
                })
                .collect();
            let formatted_span_count = spans.len() as u64;
            let start = usize::try_from(cursor)
                .unwrap_or(usize::MAX)
                .min(spans.len());
            let end = start.saturating_add(usize::from(limit)).min(spans.len());
            let has_more = end < spans.len();
            let next_cursor = has_more.then_some(end as u64);
            let page = FormatInventoryPage {
                source: inventory.source,
                source_sha256: inventory.source_sha256,
                paragraph_count,
                formatted_span_count,
                unresolved_count,
                cursor,
                limit,
                next_cursor,
                has_more,
                items: spans.into_iter().skip(start).take(end - start).collect(),
            };
            let envelope = success_envelope("inspect-formats", page);
            if write_envelope(stdout, &envelope).is_err() {
                return EXIT_VERIFY_FAILED;
            }
            EXIT_OK
        }
        Err(error) => {
            let envelope: CommandEnvelope<FormatInventoryPage> =
                error_envelope("inspect-formats", error);
            let _ = write_envelope(stdout, &envelope);
            EXIT_VERIFY_FAILED
        }
    }
}

fn run_inspect_cell_formats(args: &[String], stdout: &mut impl Write) -> u8 {
    let Some(input) = args.get(1) else {
        return inspect_cell_formats_usage(stdout);
    };
    let mut cursor = 0_u64;
    let mut limit = 100_u16;
    let mut index = 2_usize;
    while index < args.len() {
        let flag = args[index].as_str();
        let Some(value) = args.get(index + 1) else {
            return inspect_cell_formats_usage(stdout);
        };
        match flag {
            "--cursor" => match value.parse::<u64>() {
                Ok(parsed) => cursor = parsed,
                Err(_) => return inspect_cell_formats_usage(stdout),
            },
            "--limit" => match value.parse::<u16>() {
                Ok(parsed) if (1..=500).contains(&parsed) => limit = parsed,
                _ => return inspect_cell_formats_usage(stdout),
            },
            _ => return inspect_cell_formats_usage(stdout),
        }
        index += 2;
    }

    match inspect_cell_format_inventory(Path::new(input)) {
        Ok(inventory) => {
            let cell_count = inventory.cells.len() as u64;
            let unresolved_count = inventory.unresolved.len() as u64;
            let spans: Vec<CellFormatSpanItem> = inventory
                .cells
                .into_iter()
                .flat_map(|cell| {
                    let table_id = cell.table_id;
                    cell.spans.into_iter().map(move |span| CellFormatSpanItem {
                        cell_id: span.cell_id,
                        table_id: table_id.clone(),
                        start: span.start,
                        end: span.end,
                        raw_code: span.raw_code,
                        raw_attr: span.raw_attr,
                        formats: span.formats,
                    })
                })
                .collect();
            let formatted_span_count = spans.len() as u64;
            let start = usize::try_from(cursor)
                .unwrap_or(usize::MAX)
                .min(spans.len());
            let end = start.saturating_add(usize::from(limit)).min(spans.len());
            let has_more = end < spans.len();
            let next_cursor = has_more.then_some(end as u64);
            let page = CellFormatInventoryPage {
                source: inventory.source,
                source_sha256: inventory.source_sha256,
                cell_count,
                formatted_span_count,
                unresolved_count,
                cursor,
                limit,
                next_cursor,
                has_more,
                items: spans.into_iter().skip(start).take(end - start).collect(),
            };
            let envelope = success_envelope("inspect-cell-formats", page);
            if write_envelope(stdout, &envelope).is_err() {
                return EXIT_VERIFY_FAILED;
            }
            EXIT_OK
        }
        Err(error) => {
            let envelope: CommandEnvelope<CellFormatInventoryPage> =
                error_envelope("inspect-cell-formats", error);
            let _ = write_envelope(stdout, &envelope);
            EXIT_VERIFY_FAILED
        }
    }
}

fn run_format_edit_plan(args: &[String], stdout: &mut impl Write) -> u8 {
    let [command, input, operations_flag, operations_path] = args else {
        return format_edit_plan_usage(stdout);
    };
    debug_assert_eq!(command, "format-plan");
    if operations_flag != "--operations" {
        return format_edit_plan_usage(stdout);
    }
    let request = match load_format_operations(Path::new(operations_path)) {
        Ok(request) => request,
        Err(error) => {
            let envelope: CommandEnvelope<FormatEditPlan> = error_envelope("format-plan", *error);
            let _ = write_envelope(stdout, &envelope);
            return EXIT_VERIFY_FAILED;
        }
    };
    match plan_format_edits(Path::new(input), &request) {
        Ok(result) => {
            let envelope = success_envelope("format-plan", result);
            if write_envelope(stdout, &envelope).is_err() {
                return EXIT_VERIFY_FAILED;
            }
            EXIT_OK
        }
        Err(error) => {
            let envelope: CommandEnvelope<FormatEditPlan> = error_envelope("format-plan", error);
            let _ = write_envelope(stdout, &envelope);
            EXIT_VERIFY_FAILED
        }
    }
}

fn run_format_edit_save(args: &[String], stdout: &mut impl Write) -> u8 {
    let [command, input, output, operations_flag, operations_path] = args else {
        return format_edit_save_usage(stdout);
    };
    debug_assert_eq!(command, "save-formats-as-new");
    if operations_flag != "--operations" {
        return format_edit_save_usage(stdout);
    }
    let request = match load_format_operations(Path::new(operations_path)) {
        Ok(request) => request,
        Err(error) => {
            let envelope: CommandEnvelope<FormatEditSaveResult> =
                error_envelope("save-formats-as-new", *error);
            let _ = write_envelope(stdout, &envelope);
            return EXIT_VERIFY_FAILED;
        }
    };
    match save_format_edits_as_new(
        Path::new(input),
        Path::new(output),
        &request,
        WriteOptions::default(),
    ) {
        Ok(result) => {
            let envelope = success_envelope("save-formats-as-new", result);
            if write_envelope(stdout, &envelope).is_err() {
                return EXIT_VERIFY_FAILED;
            }
            EXIT_OK
        }
        Err(error) => {
            let envelope: CommandEnvelope<FormatEditSaveResult> =
                error_envelope("save-formats-as-new", error);
            let _ = write_envelope(stdout, &envelope);
            EXIT_VERIFY_FAILED
        }
    }
}

fn run_cell_format_edit_plan(args: &[String], stdout: &mut impl Write) -> u8 {
    let [command, input, operations_flag, operations_path] = args else {
        return cell_format_edit_plan_usage(stdout);
    };
    debug_assert_eq!(command, "cell-format-plan");
    if operations_flag != "--operations" {
        return cell_format_edit_plan_usage(stdout);
    }
    let request = match load_cell_format_operations(Path::new(operations_path)) {
        Ok(request) => request,
        Err(error) => {
            let envelope: CommandEnvelope<CellFormatEditPlan> =
                error_envelope("cell-format-plan", *error);
            let _ = write_envelope(stdout, &envelope);
            return EXIT_VERIFY_FAILED;
        }
    };
    match plan_cell_format_edits(Path::new(input), &request) {
        Ok(result) => {
            let envelope = success_envelope("cell-format-plan", result);
            if write_envelope(stdout, &envelope).is_err() {
                return EXIT_VERIFY_FAILED;
            }
            EXIT_OK
        }
        Err(error) => {
            let envelope: CommandEnvelope<CellFormatEditPlan> =
                error_envelope("cell-format-plan", error);
            let _ = write_envelope(stdout, &envelope);
            EXIT_VERIFY_FAILED
        }
    }
}

fn run_cell_format_edit_save(args: &[String], stdout: &mut impl Write) -> u8 {
    let [command, input, output, operations_flag, operations_path] = args else {
        return cell_format_edit_save_usage(stdout);
    };
    debug_assert_eq!(command, "save-cell-formats-as-new");
    if operations_flag != "--operations" {
        return cell_format_edit_save_usage(stdout);
    }
    let request = match load_cell_format_operations(Path::new(operations_path)) {
        Ok(request) => request,
        Err(error) => {
            let envelope: CommandEnvelope<CellFormatEditSaveResult> =
                error_envelope("save-cell-formats-as-new", *error);
            let _ = write_envelope(stdout, &envelope);
            return EXIT_VERIFY_FAILED;
        }
    };
    match save_cell_format_edits_as_new(
        Path::new(input),
        Path::new(output),
        &request,
        WriteOptions::default(),
    ) {
        Ok(result) => {
            let envelope = success_envelope("save-cell-formats-as-new", result);
            if write_envelope(stdout, &envelope).is_err() {
                return EXIT_VERIFY_FAILED;
            }
            EXIT_OK
        }
        Err(error) => {
            let envelope: CommandEnvelope<CellFormatEditSaveResult> =
                error_envelope("save-cell-formats-as-new", error);
            let _ = write_envelope(stdout, &envelope);
            EXIT_VERIFY_FAILED
        }
    }
}

fn run_variable_edit_plan(args: &[String], stdout: &mut impl Write) -> u8 {
    let [command, input, operations_flag, operations_path] = args else {
        return variable_edit_plan_usage(stdout);
    };
    debug_assert_eq!(command, "edit-plan-variable");
    if operations_flag != "--operations" {
        return variable_edit_plan_usage(stdout);
    }
    let request = match load_operations(Path::new(operations_path)) {
        Ok(request) => request,
        Err(error) => {
            let envelope: CommandEnvelope<EditPlan> = error_envelope("edit-plan-variable", *error);
            let _ = write_envelope(stdout, &envelope);
            return EXIT_VERIFY_FAILED;
        }
    };
    match plan_variable_text_edits(Path::new(input), &request) {
        Ok(result) => {
            let envelope = success_envelope("edit-plan-variable", result);
            if write_envelope(stdout, &envelope).is_err() {
                return EXIT_VERIFY_FAILED;
            }
            EXIT_OK
        }
        Err(error) => {
            let envelope: CommandEnvelope<EditPlan> = error_envelope("edit-plan-variable", error);
            let _ = write_envelope(stdout, &envelope);
            EXIT_VERIFY_FAILED
        }
    }
}

fn run_variable_edit_save(args: &[String], stdout: &mut impl Write) -> u8 {
    let [command, input, output, operations_flag, operations_path] = args else {
        return variable_edit_save_usage(stdout);
    };
    debug_assert_eq!(command, "save-variable-as-new");
    if operations_flag != "--operations" {
        return variable_edit_save_usage(stdout);
    }
    let request = match load_operations(Path::new(operations_path)) {
        Ok(request) => request,
        Err(error) => {
            let envelope: CommandEnvelope<VariableEditSaveResult> =
                error_envelope("save-variable-as-new", *error);
            let _ = write_envelope(stdout, &envelope);
            return EXIT_VERIFY_FAILED;
        }
    };
    match save_variable_text_as_new(
        Path::new(input),
        Path::new(output),
        &request,
        WriteOptions::default(),
    ) {
        Ok(result) => {
            let envelope = success_envelope("save-variable-as-new", result);
            if write_envelope(stdout, &envelope).is_err() {
                return EXIT_VERIFY_FAILED;
            }
            EXIT_OK
        }
        Err(error) => {
            let envelope: CommandEnvelope<VariableEditSaveResult> =
                error_envelope("save-variable-as-new", error);
            let _ = write_envelope(stdout, &envelope);
            EXIT_VERIFY_FAILED
        }
    }
}

fn load_operations(path: &Path) -> Result<ExactTextEditRequest, Box<CoreError>> {
    let source = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("operations.json")
        .to_string();
    let mut file = File::open(path).map_err(|error| operations_io_error(&error, &source))?;
    let metadata = file
        .metadata()
        .map_err(|error| operations_io_error(&error, &source))?;
    if metadata.len() > MAX_OPERATIONS_FILE_BYTES {
        return Err(operations_too_large(&source));
    }
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    Read::by_ref(&mut file)
        .take(MAX_OPERATIONS_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| operations_io_error(&error, &source))?;
    if bytes.len() as u64 > MAX_OPERATIONS_FILE_BYTES {
        return Err(operations_too_large(&source));
    }
    let request: ExactTextEditRequest = serde_json::from_slice(&bytes)
        .map_err(|_| Box::new(operations_error(ErrorCode::ConversionFailed, &source)))?;
    let replacement_bytes = request
        .operations
        .iter()
        .try_fold(0_usize, |total, operation| {
            total.checked_add(operation.replacement.len())
        });
    if request.operations.len() > MAX_EDIT_OPERATIONS
        || replacement_bytes.is_none_or(|value| value > MAX_REPLACEMENT_UTF8_BYTES)
    {
        return Err(operations_too_large(&source));
    }
    Ok(request)
}

fn load_format_operations(path: &Path) -> Result<FormatEditRequest, Box<CoreError>> {
    let source = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("operations.json")
        .to_string();
    let mut file = File::open(path).map_err(|error| operations_io_error(&error, &source))?;
    let metadata = file
        .metadata()
        .map_err(|error| operations_io_error(&error, &source))?;
    if metadata.len() > MAX_OPERATIONS_FILE_BYTES {
        return Err(format_operations_too_large(&source));
    }
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    Read::by_ref(&mut file)
        .take(MAX_OPERATIONS_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| operations_io_error(&error, &source))?;
    if bytes.len() as u64 > MAX_OPERATIONS_FILE_BYTES {
        return Err(format_operations_too_large(&source));
    }
    let request: FormatEditRequest = serde_json::from_slice(&bytes)
        .map_err(|_| Box::new(operations_error(ErrorCode::ConversionFailed, &source)))?;
    let total_runs = request
        .operations
        .iter()
        .try_fold(0_usize, |total, operation| {
            total.checked_add(operation.runs.len())
        });
    if request.operations.len() > MAX_EDIT_OPERATIONS
        || total_runs.is_none_or(|value| value > MAX_FORMAT_RUNS)
    {
        return Err(format_operations_too_large(&source));
    }
    Ok(request)
}

fn load_cell_format_operations(path: &Path) -> Result<CellFormatEditRequest, Box<CoreError>> {
    let source = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("operations.json")
        .to_string();
    let mut file = File::open(path).map_err(|error| operations_io_error(&error, &source))?;
    let metadata = file
        .metadata()
        .map_err(|error| operations_io_error(&error, &source))?;
    if metadata.len() > MAX_OPERATIONS_FILE_BYTES {
        return Err(format_operations_too_large(&source));
    }
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    Read::by_ref(&mut file)
        .take(MAX_OPERATIONS_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| operations_io_error(&error, &source))?;
    if bytes.len() as u64 > MAX_OPERATIONS_FILE_BYTES {
        return Err(format_operations_too_large(&source));
    }
    let request: CellFormatEditRequest = serde_json::from_slice(&bytes)
        .map_err(|_| Box::new(operations_error(ErrorCode::ConversionFailed, &source)))?;
    let total_runs = request
        .operations
        .iter()
        .try_fold(0_usize, |total, operation| {
            total.checked_add(operation.runs.len())
        });
    if request.operations.len() > MAX_EDIT_OPERATIONS
        || total_runs.is_none_or(|value| value > MAX_FORMAT_RUNS)
    {
        return Err(format_operations_too_large(&source));
    }
    Ok(request)
}

fn format_operations_too_large(source: &str) -> Box<CoreError> {
    let mut error = operations_error(ErrorCode::ResourceTooLarge, source);
    error.expected = Some(format!(
        "file_bytes<={MAX_OPERATIONS_FILE_BYTES},operations<={MAX_EDIT_OPERATIONS},runs<={MAX_FORMAT_RUNS}"
    ));
    Box::new(error)
}

fn operations_too_large(source: &str) -> Box<CoreError> {
    let mut error = operations_error(ErrorCode::ResourceTooLarge, source);
    error.expected = Some(format!(
        "file_bytes<={MAX_OPERATIONS_FILE_BYTES},operations<={MAX_EDIT_OPERATIONS},replacement_utf8_bytes<={MAX_REPLACEMENT_UTF8_BYTES}"
    ));
    Box::new(error)
}

fn operations_io_error(error: &io::Error, source: &str) -> Box<CoreError> {
    let code = if error.kind() == io::ErrorKind::PermissionDenied {
        ErrorCode::PermissionDenied
    } else {
        ErrorCode::IoError
    };
    Box::new(operations_error(code, source))
}

fn operations_error(code: ErrorCode, source: &str) -> CoreError {
    let mut error = CoreError::new(code, "operations", false);
    error.source = Some(source.to_string());
    error
}

fn run_repack(args: &[String], stdout: &mut impl Write) -> u8 {
    let [command, input, output] = args else {
        return repack_usage(stdout);
    };
    debug_assert_eq!(command, "repack-as-new");
    match repack_as_new(Path::new(input), Path::new(output), WriteOptions::default()) {
        Ok(result) => {
            let envelope = success_envelope("repack-as-new", result);
            if write_envelope(stdout, &envelope).is_err() {
                return EXIT_VERIFY_FAILED;
            }
            EXIT_OK
        }
        Err(error) => {
            let envelope: CommandEnvelope<SaveAsNewResult> = error_envelope("repack-as-new", error);
            let _ = write_envelope(stdout, &envelope);
            EXIT_VERIFY_FAILED
        }
    }
}

/// `<명령> <input> <absent-output>` 꼴: 출력이 있으면 거부하고 `work` 결과를 봉투에 싣는다.
/// `export-docx <in.HLT> <out.docx>` · `open-package <in.hlz|in.fin> <out.HLT>`.
fn run_file_command(
    args: &[String],
    stdout: &mut impl Write,
    work: impl FnOnce(&Path, &Path) -> Result<serde_json::Value, CoreError>,
) -> u8 {
    run_file_command_with_warnings(args, stdout, |input, output, _| work(input, output))
}

/// [`run_file_command`] + `work` 가 채우는 경고.
fn run_file_command_with_warnings(
    args: &[String],
    stdout: &mut impl Write,
    work: impl FnOnce(&Path, &Path, &mut Vec<String>) -> Result<serde_json::Value, CoreError>,
) -> u8 {
    let command = args[0].as_str();
    let [_, input, output] = args else {
        let error = CoreError::new(ErrorCode::VerificationFailed, "usage", false);
        let _ = write_envelope(stdout, &error_envelope::<serde_json::Value>(command, error));
        return EXIT_USAGE;
    };
    let mut warnings = Vec::new();
    let result = if Path::new(output).exists() {
        Err(CoreError::new(ErrorCode::OutputExists, "output", false))
    } else {
        work(Path::new(input), Path::new(output), &mut warnings)
    };
    finish_value_with_warnings(command, result, warnings, stdout)
}

/// 새 의견서: `new-opinion <absent-output.HLT> [--body <body.txt>]` — 본문 줄 하나 = 문단 하나.
fn run_new_opinion(args: &[String], stdout: &mut impl Write) -> u8 {
    let (output, body) = match args {
        [_, output] => (output, None),
        [_, output, flag, body] if flag == "--body" => (output, Some(body)),
        _ => {
            let error = CoreError::new(ErrorCode::VerificationFailed, "usage", false);
            let _ = write_envelope(
                stdout,
                &error_envelope::<serde_json::Value>("new-opinion", error),
            );
            return EXIT_USAGE;
        }
    };
    let result = (|| {
        if Path::new(output).exists() {
            return Err(CoreError::new(ErrorCode::OutputExists, "output", false));
        }
        let text = match body {
            Some(body) => std::fs::read_to_string(body)
                .map_err(|_| CoreError::new(ErrorCode::IoError, "body", false))?,
            None => String::new(),
        };
        hlt_core::opinion_hlt_from_text(&text, Path::new(output))?;
        Ok(serde_json::json!({ "paragraphs": text.lines().count() }))
    })();
    finish_value("new-opinion", result, stdout)
}

/// 새 명세서(앱 「새 명세서…」와 같은 빈 서식):
/// `new-spec <absent-output.HLT> [--kind patent|utility|pct] [--drawings] [--deferred] [--industrial]`.
/// 실용신안은 도면이 늘 있고 PCT 는 제출유예가 없다 — 결과에 실제로 적용한 선택사항을 적는다.
fn run_new_spec(args: &[String], stdout: &mut impl Write) -> u8 {
    fn usage(stdout: &mut impl Write) -> u8 {
        let error = CoreError::new(ErrorCode::VerificationFailed, "usage", false);
        let _ = write_envelope(
            stdout,
            &error_envelope::<serde_json::Value>("new-spec", error),
        );
        EXIT_USAGE
    }
    let Some(output) = args.get(1).filter(|value| !value.starts_with("--")) else {
        return usage(stdout);
    };
    let mut kind = hlt_core::SpecKind::Patent;
    let mut options = hlt_core::SpecOptions::default();
    let mut rest = args[2..].iter();
    while let Some(flag) = rest.next() {
        match flag.as_str() {
            "--drawings" => options.drawings = true,
            "--deferred" => options.deferred = true,
            "--industrial" => options.industrial = true,
            "--kind" => {
                kind = match rest.next().map(String::as_str) {
                    Some("patent") => hlt_core::SpecKind::Patent,
                    Some("utility") => hlt_core::SpecKind::Utility,
                    Some("pct") => hlt_core::SpecKind::Pct,
                    _ => return usage(stdout),
                }
            }
            _ => return usage(stdout),
        }
    }
    let result = (|| {
        if Path::new(output).exists() {
            return Err(CoreError::new(ErrorCode::OutputExists, "output", false));
        }
        hlt_core::save_new_specification(Path::new(output), kind, options)?;
        let name = match kind {
            hlt_core::SpecKind::Patent => "patent",
            hlt_core::SpecKind::Utility => "utility",
            hlt_core::SpecKind::Pct => "pct",
        };
        Ok(serde_json::json!({
            "kind": name,
            "drawings": options.drawings || kind == hlt_core::SpecKind::Utility,
            "deferred": options.deferred && kind != hlt_core::SpecKind::Pct,
            "industrial": options.industrial,
        }))
    })();
    finish_value("new-spec", result, stdout)
}

fn finish_value(
    command: &str,
    result: Result<serde_json::Value, CoreError>,
    stdout: &mut impl Write,
) -> u8 {
    finish_value_with_warnings(command, result, Vec::new(), stdout)
}

fn finish_value_with_warnings(
    command: &str,
    result: Result<serde_json::Value, CoreError>,
    warnings: Vec<String>,
    stdout: &mut impl Write,
) -> u8 {
    let failed = result.is_err();
    let mut envelope = match result {
        Ok(result) => success_envelope(command, result),
        Err(error) => error_envelope(command, error),
    };
    envelope.warnings = warnings;
    if write_envelope(stdout, &envelope).is_err() || failed {
        return EXIT_VERIFY_FAILED;
    }
    EXIT_OK
}

/// 인쇄: `print-pdf <in.HLT> <out.pdf> --font <ttf/ttc> [--font-index N] [--no-page-numbers]`.
/// 글꼴은 사용자 시스템의 것을 쓴다(바탕체 재배포 금지 · 맥 `~/Library/Fonts/batang.ttc` 1번 = BatangChe).
fn run_print_pdf(args: &[String], stdout: &mut impl Write) -> u8 {
    fn usage(stdout: &mut impl Write) -> u8 {
        let error = CoreError::new(ErrorCode::VerificationFailed, "usage", false);
        let envelope: CommandEnvelope<serde_json::Value> = error_envelope("print-pdf", error);
        let _ = write_envelope(stdout, &envelope);
        EXIT_USAGE
    }
    let (Some(input), Some(output)) = (args.get(1), args.get(2)) else {
        return usage(stdout);
    };
    let (mut font, mut index) = (None, 0_u32);
    let mut options = hlt_core::PrintOptions::default();
    let mut rest = args[3..].iter();
    while let Some(flag) = rest.next() {
        if flag == "--no-page-numbers" {
            options.page_numbers = false;
            continue;
        }
        match (flag.as_str(), rest.next()) {
            ("--font", Some(path)) => font = Some(path.clone()),
            ("--font-index", Some(value)) => match value.parse() {
                Ok(value) => index = value,
                Err(_) => return usage(stdout),
            },
            _ => return usage(stdout),
        }
    }
    let Some(font) = font else {
        return usage(stdout);
    };
    let result = (|| -> Result<serde_json::Value, CoreError> {
        if Path::new(output).exists() {
            return Err(CoreError::new(ErrorCode::OutputExists, "output", false));
        }
        let (pages, pdf) = pdf_of(input, &font, index, options)?;
        std::fs::write(output, &pdf)
            .map_err(|_| CoreError::new(ErrorCode::IoError, "write", false))?;
        Ok(serde_json::json!({ "pages": pages, "bytes": pdf.len() }))
    })();
    finish_value("print-pdf", result, stdout)
}

/// 수 대조: `check-numbers <in.HLT> <원문 .docx|.pdf|XLIFF>` — 원문과 짝지은 문장(짝이 문단뿐이면 문단)마다 수를 견준다.
/// 짝이 없는 문단은 보지 않는다. 대조한 범위는 `pairs` 다(0 이면 본 것이 없다 — 경고를 단다).
fn run_check_numbers(args: &[String], stdout: &mut impl Write) -> u8 {
    const COMMAND: &str = "check-numbers";
    let [_, input, source] = args else {
        return usage_error(COMMAND, stdout);
    };
    let result = (|| -> Result<(serde_json::Value, Vec<String>), CoreError> {
        let source = Path::new(source);
        let extension = source
            .extension()
            .map(|extension| extension.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        let target = hlt_core::EditorSession::open(Path::new(input))?.paragraphs();
        let (kind, alignment) = match extension.as_str() {
            "xlf" | "xliff" | "txlf" | "mxliff" => (
                "xliff",
                hlt_core::align_xliff(&target, &hlt_core::read_xliff(source)?, &[]),
            ),
            "docx" => (
                "docx",
                hlt_core::align_inferred(&target, &hlt_core::docx_paragraph_texts(source)?, &[]),
            ),
            "pdf" => (
                "pdf",
                hlt_core::align_inferred(&target, &hlt_core::pdf_text(source)?.paragraphs, &[]),
            ),
            _ => {
                return Err(CoreError::new(
                    ErrorCode::UnsupportedFormat,
                    "source_kind",
                    false,
                ));
            }
        };
        let mismatches = hlt_core::number_mismatches(&alignment, &target);
        let sentence_pairs = alignment
            .pairs
            .iter()
            .filter(|pair| pair.grade == hlt_core::Grade::Sentence)
            .count();
        // 대조하지 못한 문단(글은 있는데 짝이 없다) — 어긋남 0 을 「다 봤다」로 읽지 않게 같이 낸다.
        let paired: std::collections::BTreeSet<&str> = alignment
            .pairs
            .iter()
            .map(|pair| pair.target_id.as_str())
            .collect();
        let with_text: Vec<&str> = alignment
            .target_sentences
            .iter()
            .filter(|(_, ranges)| !ranges.is_empty())
            .map(|(id, _)| id.as_str())
            .collect();
        let unpaired: Vec<&str> = with_text
            .iter()
            .filter(|id| !paired.contains(**id))
            .copied()
            .collect();
        let warnings = if alignment.pairs.is_empty() {
            vec![
                "짝지은 문장이 없어 대조한 것이 없습니다(원문이 이 문서의 것인지 확인하세요)."
                    .to_string(),
            ]
        } else {
            Vec::new()
        };
        Ok((
            serde_json::json!({
                "source_kind": kind,
                "pairs": alignment.pairs.len(),
                "sentence_pairs": sentence_pairs,
                "paragraph_pairs": alignment.pairs.len() - sentence_pairs,
                "target_paragraphs": with_text.len(),
                "unpaired": unpaired,
                "mismatches": mismatches,
            }),
            warnings,
        ))
    })();
    match result {
        Ok((result, warnings)) => {
            let mut envelope = success_envelope(COMMAND, result);
            envelope.warnings = warnings;
            if write_envelope(stdout, &envelope).is_err() {
                return EXIT_VERIFY_FAILED;
            }
            EXIT_OK
        }
        Err(error) => finish_value(COMMAND, Err(error), stdout),
    }
}

/// 문서를 조판해 PDF 바이트로(`print-pdf` · `render` 가 같이 쓴다). 돌려주는 값 = 쪽 수 · PDF.
fn pdf_of(
    input: &str,
    font: &str,
    font_index: u32,
    options: hlt_core::PrintOptions,
) -> Result<(usize, Vec<u8>), CoreError> {
    let document = hlt_core::inspect_path(
        Path::new(input),
        hlt_core::InspectOptions {
            include_image_payloads: true,
            ..hlt_core::InspectOptions::default()
        },
    )?;
    let (_, inflated) = hlt_core::inflate_hlt(Path::new(input))?;
    let plan = hlt_core::page_plan(&document, &inflated, options);
    let font =
        std::fs::read(font).map_err(|_| CoreError::new(ErrorCode::IoError, "font", false))?;
    let pdf = hlt_core::write_pdf(&plan, &document.image_payloads, font, font_index)?;
    Ok((plan.pages.len(), pdf))
}

/// 문단번호 넣기: 본문 문단에 식별번호를 1부터 매긴 새 파일.
fn run_number_paragraphs(args: &[String], stdout: &mut impl Write) -> u8 {
    let [_, input, output] = args else {
        let error = CoreError::new(ErrorCode::VerificationFailed, "usage", false);
        let envelope: CommandEnvelope<SaveAsNewResult> = error_envelope("number-paragraphs", error);
        let _ = write_envelope(stdout, &envelope);
        return EXIT_USAGE;
    };
    let result = hlt_core::number_paragraphs_as_new(
        Path::new(input),
        Path::new(output),
        WriteOptions::default(),
    );
    let failed = result.is_err();
    let envelope = match result {
        Ok(result) => success_envelope("number-paragraphs", result),
        Err(error) => error_envelope("number-paragraphs", error),
    };
    if write_envelope(stdout, &envelope).is_err() || failed {
        return EXIT_VERIFY_FAILED;
    }
    EXIT_OK
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
struct ParagraphShapeRequest {
    operations: Vec<ParagraphShapeOperation>,
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
struct ParagraphShapeOperation {
    paragraph_id: String,
    align: String,
    indent_raw: i32,
}

fn file_name(path: &str) -> String {
    Path::new(path)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

#[derive(Serialize)]
struct ParagraphShapeResult {
    input_source: String,
    output_source: String,
    operation_count: usize,
    /// 저장본을 다시 열어 문단마다 (정렬, 들여쓰기)가 요청과 같은지 본 결과.
    readback_equal: bool,
}

/// 문단 정렬 · 들여쓰기를 바꿔 새 `.HLT` 로(오프라인 정렬 · 화학식 · 표 제목). 편집기 세션으로 다시 굽고
/// 저장본을 다시 열어 요청한 모양이 그대로인지 본다. 다르면 실패(출력 파일은 남긴다 — 판정은 봉투가 한다).
fn run_set_paragraph_shapes(args: &[String], stdout: &mut impl Write) -> u8 {
    const COMMAND: &str = "set-paragraph-shapes-as-new";
    let [_, input, output, flag, operations] = args else {
        let error = CoreError::new(ErrorCode::VerificationFailed, "usage", false);
        let envelope: CommandEnvelope<ParagraphShapeResult> = error_envelope(COMMAND, error);
        let _ = write_envelope(stdout, &envelope);
        return EXIT_USAGE;
    };
    let result = (|| {
        if flag != "--operations" {
            return Err(CoreError::new(
                ErrorCode::VerificationFailed,
                "usage",
                false,
            ));
        }
        let request: ParagraphShapeRequest = std::fs::read(operations)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .ok_or_else(|| CoreError::new(ErrorCode::VerificationFailed, "operations", false))?;
        let shapes: Vec<(String, String, i32)> = request
            .operations
            .into_iter()
            .map(|op| (op.paragraph_id, op.align, op.indent_raw))
            .collect();
        let mut session = hlt_core::EditorSession::open(Path::new(input))?;
        session.set_paragraph_shapes(&shapes)?;
        session.save_as(Path::new(output))?;
        let reopened = hlt_core::EditorSession::open(Path::new(output))?;
        let readback_equal = shapes.iter().all(|(id, align, indent)| {
            reopened.document.paragraphs.iter().any(|p| {
                &p.id == id && &p.align == align && i64::from(p.indent_raw) == i64::from(*indent)
            })
        });
        Ok(ParagraphShapeResult {
            input_source: file_name(input),
            output_source: file_name(output),
            operation_count: shapes.len(),
            readback_equal,
        })
    })();
    let failed = !matches!(&result, Ok(r) if r.readback_equal);
    let envelope = match result {
        Ok(result) => success_envelope(COMMAND, result),
        Err(error) => error_envelope(COMMAND, error),
    };
    if write_envelope(stdout, &envelope).is_err() || failed {
        return EXIT_VERIFY_FAILED;
    }
    EXIT_OK
}

/// OA 검토보고서(docx)에서 읽은 보정안(청구항 보정 전 · 후) · 상세설명 오기 후보 · 도면 할 일.
fn run_review_report(args: &[String], stdout: &mut impl Write) -> u8 {
    const COMMAND: &str = "review-report";
    let [_, input] = args else {
        let error = CoreError::new(ErrorCode::VerificationFailed, "usage", false);
        let envelope: CommandEnvelope<hlt_core::ReviewReport> = error_envelope(COMMAND, error);
        let _ = write_envelope(stdout, &envelope);
        return EXIT_USAGE;
    };
    let result = hlt_core::read_review_report(Path::new(input));
    let failed = result.is_err();
    let envelope = match result {
        Ok(report) => success_envelope(COMMAND, report),
        Err(error) => error_envelope(COMMAND, error),
    };
    if write_envelope(stdout, &envelope).is_err() || failed {
        return EXIT_VERIFY_FAILED;
    }
    EXIT_OK
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
struct EditRequest {
    operations: Vec<EditOperation>,
}

/// 편집기 고침 한 가지: 문단 글(`\n` = 줄 나누기 · 청구항 줄 수가 바뀌는 보정) · 앞 문단에 붙이기(줄 줄이기) · 표 칸 글 ·
/// 그림 바꾸기(도면 보정) · 그림 넣기(문단 뒤 · 종이보다 크면 줄인다).
#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(untagged, deny_unknown_fields)]
enum EditOperation {
    Text {
        paragraph_id: String,
        text: String,
    },
    Merge {
        merge: String,
    },
    Cell {
        cell_id: String,
        text: String,
    },
    InsertPicture {
        insert_picture_after: String,
        image: String,
    },
    Picture {
        image_id: String,
        image: String,
    },
    /// OA 검토보고서의 보정안(1부터) · 걸 오기 후보 차례(없으면 바른 말이 있는 것 전부).
    Review {
        review: String,
        proposal: usize,
        #[serde(default)]
        notes: Option<Vec<usize>>,
    },
}

#[derive(Serialize)]
struct EditResult {
    input_source: String,
    output_source: String,
    operation_count: usize,
    /// 통특기에 없는 글자를 바꾼 것(`generate-hlt` 와 같은 꼴 · 없으면 빈 목록).
    cp949_substitutions: Vec<hlt_core::Cp949Substitution>,
    /// `--amendment` 를 줬으면 보정서 항목 수.
    #[serde(skip_serializing_if = "Option::is_none")]
    amendment_items: Option<usize>,
    /// 보정안을 걸었으면 그 결과(바뀐 · 지운 · 새 · 못 건 항 · 오기 정정 수).
    #[serde(skip_serializing_if = "Option::is_none")]
    review: Option<hlt_core::ReviewOutcome>,
    /// `--amendment` 를 줬으면 청구항 인용 문제(경고 — 보정서는 낸다).
    #[serde(skip_serializing_if = "Option::is_none")]
    claim_issues: Option<Vec<hlt_core::CitationIssue>>,
    /// `--amendment` 를 줬으면 보정 표시의 요소 이름(바뀐 · 새 · 지운 — 문단 좌표는 뺀다).
    #[serde(skip_serializing_if = "Option::is_none")]
    marks: Option<hlt_core::AmendmentMarks>,
    /// `--amendment` 를 줬으면 보정 근거 초안(바뀐 청구항의 새 말 → 보정 전 명세서 식별번호 문단 후보).
    #[serde(skip_serializing_if = "Option::is_none")]
    basis: Option<Vec<hlt_core::ClaimBasis>>,
}

fn request_error(reason: &str, operations: &[usize]) -> CoreError {
    let mut error = CoreError::new(ErrorCode::VerificationFailed, "operations", false);
    error.details.insert("reason".into(), reason.into());
    let places: Vec<String> = operations.iter().map(|at| (at + 1).to_string()).collect();
    // 요청에 적은 차례(1부터).
    error.details.insert("operation".into(), places.join(", "));
    error
}

/// 요청 읽기 — 틀린 고침이 있으면 몇째인지 알린다(모르는 이름의 칸이 있으면 무시하지 않고 거절한다).
fn read_operations(path: &Path) -> Result<Vec<EditOperation>, CoreError> {
    let unread = || CoreError::new(ErrorCode::VerificationFailed, "operations", false);
    let bytes = std::fs::read(path).map_err(|_| unread())?;
    if let Ok(request) = serde_json::from_slice::<EditRequest>(&bytes) {
        return Ok(request.operations);
    }
    let value: serde_json::Value = serde_json::from_slice(&bytes).map_err(|_| unread())?;
    let wrong = value["operations"].as_array().and_then(|operations| {
        operations
            .iter()
            .position(|each| serde_json::from_value::<EditOperation>(each.clone()).is_err())
    });
    Err(wrong.map_or_else(unread, |at| request_error("operation_unknown", &[at])))
}

fn paragraph_index(id: &str) -> Option<usize> {
    id.strip_prefix("paragraph:")?.parse().ok()
}

/// 거는 차례. id 는 모두 입력 파일 것인데 문단 id 는 차례라, 문단이 늘고 주는 고침은 뒤 문단부터 건다. 붙이기는 글을 다 고친 뒤에
/// 건다 — 먼저 붙이면 앞 문단의 새 글이 붙인 글까지 덮는다. 서로 덮는 고침(같은 문단에 글 둘 · 붙일 자리에 넣는 그림)은 거절한다.
fn ordered(operations: &[EditOperation]) -> Result<Vec<&EditOperation>, CoreError> {
    let mut targets = std::collections::BTreeMap::new();
    let mut pictures = std::collections::BTreeMap::new();
    for (at, operation) in operations.iter().enumerate() {
        let target = match operation {
            EditOperation::Text { paragraph_id, .. } => ("text", paragraph_id),
            EditOperation::Merge { merge } => ("merge", merge),
            EditOperation::Cell { cell_id, .. } => ("cell", cell_id),
            EditOperation::Picture { image_id, .. } => ("picture", image_id),
            EditOperation::InsertPicture {
                insert_picture_after,
                ..
            } => {
                pictures.insert(paragraph_index(insert_picture_after), at);
                continue;
            }
            EditOperation::Review { .. } => continue,
        };
        if let Some(first) = targets.insert(target, at) {
            return Err(request_error("operations_conflict", &[first, at]));
        }
    }
    for (at, operation) in operations.iter().enumerate() {
        if let EditOperation::Merge { merge } = operation
            && let Some(before) = paragraph_index(merge).and_then(|index| index.checked_sub(1))
            && let Some(&picture) = pictures.get(&Some(before))
        {
            return Err(request_error("operations_conflict", &[picture, at]));
        }
    }
    let back = |id: &str| std::cmp::Reverse(paragraph_index(id).unwrap_or(0));
    let mut order: Vec<(usize, &EditOperation)> = operations.iter().enumerate().collect();
    order.sort_by_key(|(at, operation)| match operation {
        // 그림 바꾸기가 맨 먼저 — 칸 글을 고치며 `_` 를 빼면 그림이 줄어 뒤 그림의 id 가 당겨진다.
        EditOperation::Picture { .. } => (0, back(""), 0, 0),
        EditOperation::Cell { .. } => (0, back(""), 1, 0),
        // 같은 문단이면 그 뒤에 넣는 그림이 먼저(글을 나눠도 마지막 조각 뒤에 남는다) · 그림이 여럿이면 뒤에 적은 것부터.
        EditOperation::InsertPicture {
            insert_picture_after: id,
            ..
        } => (1, back(id), 0, operations.len() - at),
        EditOperation::Text {
            paragraph_id: id, ..
        } => (1, back(id), 1, 0),
        EditOperation::Merge { merge: id } => (2, back(id), 0, 0),
        // 보정안은 문단 차례를 바꾸니 맨 나중에(다른 고침의 id 는 입력 파일 기준).
        EditOperation::Review { .. } => (3, back(""), 0, 0),
    });
    Ok(order.into_iter().map(|(_, operation)| operation).collect())
}

/// 편집기 고침을 걸고 새 이름으로 저장한다(보정서생성 앞 단계: `edit-as-new` → `export-amendment <fin> <after.HLT> <out.fin>`).
/// id 는 입력 파일의 `inspect` 문단 · 칸 · 그림 id 다(거는 차례 = `ordered`).
fn run_edit_as_new(args: &[String], stdout: &mut impl Write) -> u8 {
    const COMMAND: &str = "edit-as-new";
    // 보정서까지(선택): `--amendment <새.fin> --dta-name <이름.dta> --date <YYYY-MM-DD>` — 같은 세션에서 낸다.
    // 서안이 구운 HLT 에는 식별번호가 없어서 `export-amendment` 를 따로 부르면 문단을 나눈 보정이 거절된다.
    let (input, output, flag, operations, amendment) = match args {
        [_, input, output, flag, operations] => (input, output, flag, operations, None),
        [_, input, output, flag, operations, a, fin, d, dta, t, date]
            if a == "--amendment" && d == "--dta-name" && t == "--date" =>
        {
            (input, output, flag, operations, Some((fin, dta, date)))
        }
        _ => {
            let error = CoreError::new(ErrorCode::VerificationFailed, "usage", false);
            let envelope: CommandEnvelope<EditResult> = error_envelope(COMMAND, error);
            let _ = write_envelope(stdout, &envelope);
            return EXIT_USAGE;
        }
    };
    let mut warnings = Vec::new();
    let result = (|| {
        if flag != "--operations" {
            return Err(CoreError::new(
                ErrorCode::VerificationFailed,
                "usage",
                false,
            ));
        }
        let operations = read_operations(Path::new(operations))?;
        let order = ordered(&operations)?;
        if Path::new(output).exists() || amendment.is_some_and(|(fin, ..)| Path::new(fin).exists())
        {
            return Err(CoreError::new(ErrorCode::OutputExists, COMMAND, false));
        }
        let mut session = hlt_core::EditorSession::open(Path::new(input))?;
        let mut review_outcome = None;
        let mut cp949_substitutions = Vec::new();
        // 문단마다 그 고침으로 는 문단 수 — 뒤에 거는 붙이기의 id 를 그만큼 민다.
        let mut grown = std::collections::BTreeMap::new();
        let read_picture = |path: &str| {
            std::fs::read(path).map_err(|_| CoreError::new(ErrorCode::IoError, COMMAND, false))
        };
        for operation in order {
            let paragraphs = session.document.paragraphs.len();
            let pictures = session.document.images.len();
            match operation {
                EditOperation::Text { paragraph_id, text } => {
                    session.replace_text(paragraph_id, text)?;
                }
                EditOperation::Merge { merge } => match paragraph_index(merge) {
                    Some(index) => {
                        let shift: usize = grown.range(..index).map(|(_, more)| more).sum();
                        session.merge_with_previous(&format!("paragraph:{}", index + shift))?;
                    }
                    None => session.merge_with_previous(merge)?,
                },
                EditOperation::Cell { cell_id, text } => {
                    session.replace_cell_text(cell_id, text)?
                }
                EditOperation::InsertPicture {
                    insert_picture_after,
                    image,
                } => session.insert_picture(insert_picture_after, &read_picture(image)?)?,
                EditOperation::Picture { image_id, image } => {
                    session.replace_picture(image_id, &read_picture(image)?)?;
                }
                EditOperation::Review {
                    review,
                    proposal,
                    notes,
                } => {
                    let report = hlt_core::read_review_report(Path::new(review))?;
                    let chosen = proposal
                        .checked_sub(1)
                        .and_then(|index| report.proposals.get(index))
                        .ok_or_else(|| {
                            CoreError::new(ErrorCode::VerificationFailed, "proposal", false)
                        })?;
                    let picked: Vec<hlt_core::DescriptionNote> = report
                        .notes
                        .iter()
                        .enumerate()
                        .filter(|(index, note)| {
                            note.right.is_some()
                                && match notes {
                                    Some(wanted) => wanted.contains(index),
                                    // 목록이 없으면 한 자리 정정(「뒤의 …」)은 빼고 — 바꾸기는 모든 자리를 바꾼다.
                                    None => !note.positional,
                                }
                        })
                        .map(|(_, note)| note.clone())
                        .collect();
                    review_outcome =
                        Some(session.apply_review(&chosen.claims, chosen.tracked, &picked)?);
                }
            }
            cp949_substitutions.append(&mut session.cp949_substitutions);
            let (EditOperation::Text {
                paragraph_id: id, ..
            }
            | EditOperation::InsertPicture {
                insert_picture_after: id,
                ..
            }
            | EditOperation::Cell { cell_id: id, .. }) = operation
            else {
                continue;
            };
            if let Some(index) = paragraph_index(id) {
                *grown.entry(index).or_insert(0) +=
                    session.document.paragraphs.len().saturating_sub(paragraphs);
            }
            let lost = pictures.saturating_sub(session.document.images.len());
            if lost > 0 {
                warnings.push(format!(
                    "{id}: 새 글에 그림 자리(`_`)가 모자라 그림 {lost}개가 빠졌습니다. 그림을 남기려면 글에 `_` 를 그대로 두세요."
                ));
            }
        }
        let (mut amendment_items, mut claim_issues, mut marks, mut basis) =
            (None, None, None, None);
        // 보정서를 먼저 만든다 — 거절되면 고친 HLT 도 쓰지 않는다.
        let mut amended_fin = None;
        if let Some((fin, dta, date)) = amendment {
            claim_issues = Some(session.claim_citation_issues());
            basis = session.amendment_basis();
            marks = session.amendment_marks().map(|mut marks| {
                marks.paragraphs.clear();
                marks
            });
            let after = session.materialize()?;
            let export = hlt_core::export_amendment_from_fin(
                Path::new(input),
                &after,
                dta,
                date,
                &hlt_core::KipoExportOptions {
                    paragraph_numbers: session.paragraph_numbers(),
                    ..Default::default()
                },
                &hlt_core::AmendmentOptions {
                    dta_version: String::new(),
                    ..Default::default()
                },
            )?;
            amendment_items = Some(export.amended + export.deleted);
            warnings.extend(not_included_warnings(&export.not_included));
            amended_fin = Some((fin, export.fin));
        }
        session.save_as(Path::new(output))?;
        if let Some((fin, bytes)) = amended_fin {
            std::fs::write(fin, &bytes)
                .map_err(|_| CoreError::new(ErrorCode::IoError, COMMAND, false))?;
        }
        Ok(EditResult {
            input_source: file_name(input),
            output_source: file_name(output),
            operation_count: operations.len(),
            cp949_substitutions,
            amendment_items,
            review: review_outcome,
            claim_issues,
            marks,
            basis,
        })
    })();
    let failed = result.is_err();
    let envelope = match result {
        Ok(result) => {
            let mut envelope = success_envelope(COMMAND, result);
            envelope.warnings = warnings;
            envelope
        }
        Err(error) => error_envelope(COMMAND, error),
    };
    if write_envelope(stdout, &envelope).is_err() || failed {
        return EXIT_VERIFY_FAILED;
    }
    EXIT_OK
}

/// 통특기 서식(`Epasl/FRM/*.frm`) → 「새 문서」 `.HLT`. 통특기가 서식을 열고 새 이름으로 저장한 것과
/// 같은 바이트를 목표로 한다.
fn run_new_from_template(args: &[String], stdout: &mut impl Write) -> u8 {
    let [command, template, output] = args else {
        let error = CoreError::new(ErrorCode::VerificationFailed, "usage", false);
        let envelope: CommandEnvelope<GeneratedHltSaveResult> =
            error_envelope("new-from-template", error);
        let _ = write_envelope(stdout, &envelope);
        return EXIT_USAGE;
    };
    debug_assert_eq!(command, "new-from-template");
    match save_new_document_as_new(
        Path::new(template),
        Path::new(output),
        WriteOptions::default(),
    ) {
        Ok(result) => {
            let envelope = success_envelope("new-from-template", result);
            if write_envelope(stdout, &envelope).is_err() {
                return EXIT_VERIFY_FAILED;
            }
            EXIT_OK
        }
        Err(error) => {
            let envelope: CommandEnvelope<GeneratedHltSaveResult> =
                error_envelope("new-from-template", error);
            let _ = write_envelope(stdout, &envelope);
            EXIT_VERIFY_FAILED
        }
    }
}

fn run_generate_hlt(args: &[String], stdout: &mut impl Write) -> u8 {
    // 선택: `--substitutions map.json`(CP949 밖 글자 → 바꿀 글 · 확인 표에서 고른 것). 없으면 대응표로 자동.
    let (args, choices_path) = match args {
        [head @ .., flag, path] if args.len() == 7 && flag == "--substitutions" => {
            (head, Some(path))
        }
        _ => (args, None),
    };
    let [command, input, output, dialect_flag, dialect_value] = args else {
        return generate_hlt_usage(stdout);
    };
    debug_assert_eq!(command, "generate-hlt");
    if dialect_flag != "--dialect" {
        return generate_hlt_usage(stdout);
    }
    let dialect = match dialect_value.as_str() {
        "patent-specification-ko" => GenerationDialect::PatentSpecificationKo,
        "pct-patent" => GenerationDialect::PctPatent,
        _ => return generate_hlt_usage(stdout),
    };
    let input_path = Path::new(input);
    let loaded = load_generation_with_notes(input_path, choices_path.map(Path::new));
    let (document, payloads, substitutions, notes) = match loaded {
        Ok(value) => value,
        Err(error) => {
            let envelope: CommandEnvelope<GenerateHltOutput> =
                error_envelope("generate-hlt", *error);
            let _ = write_envelope(stdout, &envelope);
            return EXIT_VERIFY_FAILED;
        }
    };
    match save_generated_hlt_as_new(
        input_path,
        &document,
        dialect,
        &payloads,
        Path::new(output),
        WriteOptions::default(),
    ) {
        Ok(saved) => {
            let output = GenerateHltOutput {
                saved,
                cp949_substitutions: substitutions,
            };
            let mut envelope = success_envelope("generate-hlt", output);
            envelope.warnings = import_warnings(&notes);
            if write_envelope(stdout, &envelope).is_err() {
                return EXIT_VERIFY_FAILED;
            }
            EXIT_OK
        }
        Err(error) => {
            let envelope: CommandEnvelope<GenerateHltOutput> =
                error_envelope("generate-hlt", error);
            let _ = write_envelope(stdout, &envelope);
            EXIT_VERIFY_FAILED
        }
    }
}

// 표 구조 편집은 원본(.HLT · .docx · .hml · .xml …)의 의미 모델을 고친 뒤 HLT 를 다시 굽는다.
fn run_table_edit_plan(args: &[String], stdout: &mut impl Write) -> u8 {
    let [command, input, operations_flag, operations_path] = args else {
        return table_edit_plan_usage(stdout);
    };
    debug_assert_eq!(command, "table-plan");
    if operations_flag != "--operations" {
        return table_edit_plan_usage(stdout);
    }
    let request = match load_table_operations(Path::new(operations_path)) {
        Ok(request) => request,
        Err(error) => {
            let envelope: CommandEnvelope<TableEditPlan> = error_envelope("table-plan", *error);
            let _ = write_envelope(stdout, &envelope);
            return EXIT_VERIFY_FAILED;
        }
    };
    let document = match load_generation_document(Path::new(input)) {
        Ok(value) => value.0,
        Err(error) => {
            let envelope: CommandEnvelope<TableEditPlan> = error_envelope("table-plan", *error);
            let _ = write_envelope(stdout, &envelope);
            return EXIT_VERIFY_FAILED;
        }
    };
    match plan_table_edits(&document, &request.operations) {
        Ok(result) => {
            let envelope = success_envelope("table-plan", result);
            if write_envelope(stdout, &envelope).is_err() {
                return EXIT_VERIFY_FAILED;
            }
            EXIT_OK
        }
        Err(error) => {
            let envelope: CommandEnvelope<TableEditPlan> = error_envelope("table-plan", error);
            let _ = write_envelope(stdout, &envelope);
            EXIT_VERIFY_FAILED
        }
    }
}

fn run_table_edit_save(args: &[String], stdout: &mut impl Write) -> u8 {
    let [
        command,
        input,
        output,
        dialect_flag,
        dialect_value,
        operations_flag,
        operations_path,
    ] = args
    else {
        return table_edit_save_usage(stdout);
    };
    debug_assert_eq!(command, "save-table-as-new");
    if dialect_flag != "--dialect" || operations_flag != "--operations" {
        return table_edit_save_usage(stdout);
    }
    let dialect = match dialect_value.as_str() {
        "patent-specification-ko" => GenerationDialect::PatentSpecificationKo,
        "pct-patent" => GenerationDialect::PctPatent,
        _ => return table_edit_save_usage(stdout),
    };
    let request = match load_table_operations(Path::new(operations_path)) {
        Ok(request) => request,
        Err(error) => {
            let envelope: CommandEnvelope<TableEditSaveResult> =
                error_envelope("save-table-as-new", *error);
            let _ = write_envelope(stdout, &envelope);
            return EXIT_VERIFY_FAILED;
        }
    };
    let input_path = Path::new(input);
    let (mut document, payloads) = match load_generation_document(input_path) {
        Ok(value) => value,
        Err(error) => {
            let envelope: CommandEnvelope<TableEditSaveResult> =
                error_envelope("save-table-as-new", *error);
            let _ = write_envelope(stdout, &envelope);
            return EXIT_VERIFY_FAILED;
        }
    };
    let edit_plan = match apply_table_edits(&mut document, &request.operations) {
        Ok(plan) => plan,
        Err(error) => {
            let envelope: CommandEnvelope<TableEditSaveResult> =
                error_envelope("save-table-as-new", error);
            let _ = write_envelope(stdout, &envelope);
            return EXIT_VERIFY_FAILED;
        }
    };
    match save_generated_hlt_as_new(
        input_path,
        &document,
        dialect,
        &payloads,
        Path::new(output),
        WriteOptions::default(),
    ) {
        Ok(generated) => {
            let envelope = success_envelope(
                "save-table-as-new",
                TableEditSaveResult {
                    generated,
                    edit_plan,
                },
            );
            if write_envelope(stdout, &envelope).is_err() {
                return EXIT_VERIFY_FAILED;
            }
            EXIT_OK
        }
        Err(error) => {
            let envelope: CommandEnvelope<TableEditSaveResult> =
                error_envelope("save-table-as-new", error);
            let _ = write_envelope(stdout, &envelope);
            EXIT_VERIFY_FAILED
        }
    }
}

fn load_table_operations(path: &Path) -> Result<TableEditRequest, Box<CoreError>> {
    let source = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("operations.json")
        .to_string();
    let mut file = File::open(path).map_err(|error| operations_io_error(&error, &source))?;
    let metadata = file
        .metadata()
        .map_err(|error| operations_io_error(&error, &source))?;
    if metadata.len() > MAX_OPERATIONS_FILE_BYTES {
        return Err(Box::new(operations_error(
            ErrorCode::SizeLimitExceeded,
            &source,
        )));
    }
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    Read::by_ref(&mut file)
        .take(MAX_OPERATIONS_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| operations_io_error(&error, &source))?;
    if bytes.len() as u64 > MAX_OPERATIONS_FILE_BYTES {
        return Err(Box::new(operations_error(
            ErrorCode::SizeLimitExceeded,
            &source,
        )));
    }
    let request: TableEditRequest = serde_json::from_slice(&bytes)
        .map_err(|_| Box::new(operations_error(ErrorCode::ConversionFailed, &source)))?;
    if request.operations.len() > MAX_EDIT_OPERATIONS {
        return Err(Box::new(operations_error(
            ErrorCode::SizeLimitExceeded,
            &source,
        )));
    }
    Ok(request)
}

fn load_generation_document(
    input: &Path,
) -> Result<(HmlDocument, Vec<GeneratedImagePayload>), Box<CoreError>> {
    hlt_core::load_generation_input(input)
        .map(|(document, payloads, _)| (document, payloads))
        .map_err(Box::new)
}

/// 원본에서 옮기지 못한 것 → `warnings`(종류마다 한 줄 · 처음 나온 자리).
fn import_warnings(notes: &[hlt_core::ImportNote]) -> Vec<String> {
    notes.iter().map(hlt_core::ImportNote::line).collect()
}

/// 불러오기 + CP949 바꾸기(`choices_path` = 고른 대응 · 없으면 대응표로 자동) + 옮기지 못한 것.
#[allow(clippy::type_complexity)]
fn load_generation_with_notes(
    input: &Path,
    choices_path: Option<&Path>,
) -> Result<
    (
        HmlDocument,
        Vec<GeneratedImagePayload>,
        Vec<hlt_core::Cp949Substitution>,
        Vec<hlt_core::ImportNote>,
    ),
    Box<CoreError>,
> {
    let choices = choices_path.map(read_cp949_choices).transpose()?;
    let (mut document, payloads, notes) =
        hlt_core::load_generation_source_with_notes(input).map_err(Box::new)?;
    let substitutions = match choices {
        Some(choices) => hlt_core::apply_cp949(&mut document, &choices),
        None => hlt_core::make_cp949_safe(&mut document),
    }
    .map_err(Box::new)?;
    Ok((document, payloads, substitutions, notes))
}

/// 고른 대응(`{"−": "-"}` · 열쇠는 글자 하나).
fn read_cp949_choices(choices_path: &Path) -> Result<hlt_core::Cp949Choices, Box<CoreError>> {
    let usage = || {
        Box::new(CoreError::new(
            ErrorCode::VerificationFailed,
            "usage",
            false,
        ))
    };
    let text = std::fs::read_to_string(choices_path).map_err(|_| usage())?;
    let map: std::collections::BTreeMap<String, String> =
        serde_json::from_str(&text).map_err(|_| usage())?;
    let mut choices = hlt_core::Cp949Choices::new();
    for (from, to) in map {
        let mut chars = from.chars();
        let (Some(ch), None) = (chars.next(), chars.next()) else {
            return Err(usage());
        };
        choices.insert(ch, to);
    }
    Ok(choices)
}

/// `generate-hlt` 결과 = 저장 결과 + CP949 로 바꾼 글자들.
#[derive(serde::Serialize)]
struct GenerateHltOutput {
    #[serde(flatten)]
    saved: GeneratedHltSaveResult,
    cp949_substitutions: Vec<hlt_core::Cp949Substitution>,
}

fn table_edit_plan_usage(writer: &mut impl Write) -> u8 {
    let error = CoreError::new(ErrorCode::VerificationFailed, "usage", false);
    let envelope: CommandEnvelope<TableEditPlan> = error_envelope("table-plan", error);
    let _ = write_envelope(writer, &envelope);
    EXIT_USAGE
}

fn table_edit_save_usage(writer: &mut impl Write) -> u8 {
    let error = CoreError::new(ErrorCode::VerificationFailed, "usage", false);
    let envelope: CommandEnvelope<TableEditSaveResult> = error_envelope("save-table-as-new", error);
    let _ = write_envelope(writer, &envelope);
    EXIT_USAGE
}

fn run_inspect<O: Write, E: Write>(args: &[String], stdout: &mut O, stderr: &mut E) -> u8 {
    let Some(input) = args.get(1) else {
        return inspect_usage(stdout);
    };
    let mut kind = "summary".to_string();
    let mut cursor = 0_u64;
    let mut limit = 100_u16;
    let mut human = false;
    let mut index = 2_usize;
    while index < args.len() {
        match args[index].as_str() {
            "--human" => {
                human = true;
                index += 1;
            }
            "--kind" | "--cursor" | "--limit" => {
                let flag = args[index].as_str();
                let Some(value) = args.get(index + 1) else {
                    return inspect_usage(stdout);
                };
                match flag {
                    "--kind"
                        if matches!(
                            value.as_str(),
                            "summary" | "sections" | "paragraphs" | "tables" | "cells" | "images"
                        ) =>
                    {
                        kind = value.clone()
                    }
                    "--cursor" => match value.parse::<u64>() {
                        Ok(parsed) => cursor = parsed,
                        Err(_) => return inspect_usage(stdout),
                    },
                    "--limit" => match value.parse::<u16>() {
                        Ok(parsed) if (1..=500).contains(&parsed) => limit = parsed,
                        _ => return inspect_usage(stdout),
                    },
                    _ => return inspect_usage(stdout),
                }
                index += 2;
            }
            _ => return inspect_usage(stdout),
        }
    }

    match inspect_path(
        Path::new(input),
        InspectOptions {
            include_image_identities: kind == "images",
            ..InspectOptions::default()
        },
    ) {
        Ok(document) => {
            let source = Path::new(input)
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("input.HLT")
                .to_string();
            let (items, next_cursor, has_more) = match kind.as_str() {
                "summary" => (Vec::new(), None, false),
                "sections" => paginate(&document.sections, cursor, limit),
                "paragraphs" => paginate(&document.paragraphs, cursor, limit),
                "tables" => paginate(&document.tables, cursor, limit),
                "cells" => paginate(&document.cells, cursor, limit),
                "images" => paginate(&document.images, cursor, limit),
                _ => unreachable!("kind validated above"),
            };
            let page = InspectPage {
                source: source.clone(),
                summary: document.summary.clone(),
                kind,
                cursor,
                limit,
                next_cursor,
                has_more,
                items,
            };
            let envelope = success_envelope("inspect", page);
            if write_envelope(stdout, &envelope).is_err() {
                return EXIT_VERIFY_FAILED;
            }
            if human {
                let _ = writeln!(stderr, "HLT 구조 검사 성공: {source}");
            }
            EXIT_OK
        }
        Err(error) => {
            let code = error.code;
            let envelope: CommandEnvelope<InspectPage> = error_envelope("inspect", error);
            let _ = write_envelope(stdout, &envelope);
            if human {
                let _ = writeln!(stderr, "HLT 구조 검사 실패: {code}");
            }
            EXIT_VERIFY_FAILED
        }
    }
}

fn paginate<T: Serialize>(
    values: &[T],
    cursor: u64,
    limit: u16,
) -> (Vec<serde_json::Value>, Option<u64>, bool) {
    let start = usize::try_from(cursor)
        .unwrap_or(usize::MAX)
        .min(values.len());
    let end = start.saturating_add(usize::from(limit)).min(values.len());
    let items = values[start..end]
        .iter()
        .map(|value| serde_json::to_value(value).expect("serializable inspect item"))
        .collect();
    let has_more = end < values.len();
    let next_cursor = has_more.then_some(end as u64);
    (items, next_cursor, has_more)
}

fn inspect_usage(writer: &mut impl Write) -> u8 {
    let error = CoreError::new(ErrorCode::VerificationFailed, "usage", false);
    let envelope: CommandEnvelope<InspectPage> = error_envelope("inspect", error);
    let _ = write_envelope(writer, &envelope);
    EXIT_USAGE
}

fn inspect_hml_usage(writer: &mut impl Write) -> u8 {
    let error = CoreError::new(ErrorCode::VerificationFailed, "usage", false);
    let envelope: CommandEnvelope<HmlInspectPage> = error_envelope("inspect-hml", error);
    let _ = write_envelope(writer, &envelope);
    EXIT_USAGE
}

fn inspect_kipo_xml_usage(writer: &mut impl Write) -> u8 {
    let error = CoreError::new(ErrorCode::VerificationFailed, "usage", false);
    let envelope: CommandEnvelope<KipoXmlInspectPage> = error_envelope("inspect-kipo-xml", error);
    let _ = write_envelope(writer, &envelope);
    EXIT_USAGE
}

fn inspect_docx_usage(writer: &mut impl Write) -> u8 {
    let error = CoreError::new(ErrorCode::VerificationFailed, "usage", false);
    let envelope: CommandEnvelope<DocxInspectPage> = error_envelope("inspect-docx", error);
    let _ = write_envelope(writer, &envelope);
    EXIT_USAGE
}

fn inspect_formats_usage(writer: &mut impl Write) -> u8 {
    let error = CoreError::new(ErrorCode::VerificationFailed, "usage", false);
    let envelope: CommandEnvelope<FormatInventoryPage> = error_envelope("inspect-formats", error);
    let _ = write_envelope(writer, &envelope);
    EXIT_USAGE
}

fn inspect_cell_formats_usage(writer: &mut impl Write) -> u8 {
    let error = CoreError::new(ErrorCode::VerificationFailed, "usage", false);
    let envelope: CommandEnvelope<CellFormatInventoryPage> =
        error_envelope("inspect-cell-formats", error);
    let _ = write_envelope(writer, &envelope);
    EXIT_USAGE
}

fn repack_usage(writer: &mut impl Write) -> u8 {
    let error = CoreError::new(ErrorCode::VerificationFailed, "usage", false);
    let envelope: CommandEnvelope<SaveAsNewResult> = error_envelope("repack-as-new", error);
    let _ = write_envelope(writer, &envelope);
    EXIT_USAGE
}

fn generate_hlt_usage(writer: &mut impl Write) -> u8 {
    let error = CoreError::new(ErrorCode::VerificationFailed, "usage", false);
    let envelope: CommandEnvelope<GeneratedHltSaveResult> = error_envelope("generate-hlt", error);
    let _ = write_envelope(writer, &envelope);
    EXIT_USAGE
}

fn variable_edit_plan_usage(writer: &mut impl Write) -> u8 {
    let error = CoreError::new(ErrorCode::VerificationFailed, "usage", false);
    let envelope: CommandEnvelope<EditPlan> = error_envelope("edit-plan-variable", error);
    let _ = write_envelope(writer, &envelope);
    EXIT_USAGE
}

fn variable_edit_save_usage(writer: &mut impl Write) -> u8 {
    let error = CoreError::new(ErrorCode::VerificationFailed, "usage", false);
    let envelope: CommandEnvelope<VariableEditSaveResult> =
        error_envelope("save-variable-as-new", error);
    let _ = write_envelope(writer, &envelope);
    EXIT_USAGE
}

fn format_edit_plan_usage(writer: &mut impl Write) -> u8 {
    let error = CoreError::new(ErrorCode::VerificationFailed, "usage", false);
    let envelope: CommandEnvelope<FormatEditPlan> = error_envelope("format-plan", error);
    let _ = write_envelope(writer, &envelope);
    EXIT_USAGE
}

fn format_edit_save_usage(writer: &mut impl Write) -> u8 {
    let error = CoreError::new(ErrorCode::VerificationFailed, "usage", false);
    let envelope: CommandEnvelope<FormatEditSaveResult> =
        error_envelope("save-formats-as-new", error);
    let _ = write_envelope(writer, &envelope);
    EXIT_USAGE
}

fn cell_format_edit_plan_usage(writer: &mut impl Write) -> u8 {
    let error = CoreError::new(ErrorCode::VerificationFailed, "usage", false);
    let envelope: CommandEnvelope<CellFormatEditPlan> = error_envelope("cell-format-plan", error);
    let _ = write_envelope(writer, &envelope);
    EXIT_USAGE
}

fn cell_format_edit_save_usage(writer: &mut impl Write) -> u8 {
    let error = CoreError::new(ErrorCode::VerificationFailed, "usage", false);
    let envelope: CommandEnvelope<CellFormatEditSaveResult> =
        error_envelope("save-cell-formats-as-new", error);
    let _ = write_envelope(writer, &envelope);
    EXIT_USAGE
}

/// The source this binary was built from (see `build.rs`).
#[derive(Serialize)]
struct VersionResult {
    package_version: &'static str,
    git_tag: &'static str,
    git_commit: &'static str,
    dirty: bool,
}

fn run_version(args: &[String], stdout: &mut impl Write) -> u8 {
    if args.len() != 1 {
        return usage_error("version", stdout);
    }
    let result = VersionResult {
        package_version: env!("CARGO_PKG_VERSION"),
        git_tag: env!("HLT_GIT_TAG"),
        git_commit: env!("HLT_GIT_COMMIT"),
        dirty: env!("HLT_GIT_DIRTY") != "false",
    };
    let _ = write_envelope(stdout, &success_envelope("version", result));
    EXIT_OK
}

fn success_envelope<T>(command: &str, result: T) -> CommandEnvelope<T> {
    CommandEnvelope {
        contract_version: CONTRACT_VERSION,
        request_id: uuid::Uuid::new_v4().to_string(),
        command: command.to_string(),
        ok: true,
        document_id: None,
        revision: None,
        result: Some(result),
        warnings: Vec::new(),
        error: None,
    }
}

fn error_envelope<T>(command: &str, mut error: CoreError) -> CommandEnvelope<T> {
    // 사용법 오류는 어디서 났든 그 명령의 사용법 한 줄을 싣는다(명령 표가 원천).
    if error.phase == "usage"
        && let Some(def) = commands::find(command)
    {
        error
            .details
            .entry("usage".into())
            .or_insert_with(|| format!("hlt-cli {}", def.usage));
    }
    CommandEnvelope {
        contract_version: CONTRACT_VERSION,
        request_id: uuid::Uuid::new_v4().to_string(),
        command: command.to_string(),
        ok: false,
        document_id: None,
        revision: None,
        result: None,
        warnings: Vec::new(),
        error: Some(error),
    }
}

fn write_envelope<T: Serialize>(
    writer: &mut impl Write,
    envelope: &CommandEnvelope<T>,
) -> io::Result<()> {
    serde_json::to_writer(&mut *writer, envelope)?;
    writer.write_all(b"\n")
}

mod option_u64_string {
    use serde::Serializer;

    pub fn serialize<S>(value: &Option<u64>, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match value {
            Some(value) => serializer.serialize_some(&value.to_string()),
            None => serializer.serialize_none(),
        }
    }
}

mod u64_string {
    use serde::Serializer;

    pub fn serialize<S>(value: &u64, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(&value.to_string())
    }
}

#[derive(Debug, Serialize)]
struct KipoXmlExportResult {
    input_source: String,
    output_source: String,
    output_sha256: String,
    output_bytes: String,
    paragraph_count: String,
    claim_count: String,
    figure_count: String,
    image_count: String,
}

fn export_kipo_xml_usage<O: Write>(stdout: &mut O) -> u8 {
    usage_error("export-kipo-xml", stdout)
}

fn run_export_kipo_xml<O: Write, E: Write>(args: &[String], stdout: &mut O, _stderr: &mut E) -> u8 {
    let (Some(input), Some(output)) = (args.get(1), args.get(2)) else {
        return export_kipo_xml_usage(stdout);
    };
    let mut options = hlt_core::KipoExportOptions::default();
    let mut schema_dir: Option<String> = None;
    let mut index = 3_usize;
    while index < args.len() {
        let Some(value) = args.get(index + 1) else {
            return export_kipo_xml_usage(stdout);
        };
        match args[index].as_str() {
            "--document-id" => options.document_id = value.clone(),
            "--keaps-version" => options.keaps_version = value.clone(),
            "--image-stem" => options.image_stem = value.clone(),
            "--page-count" => match value.parse::<u32>() {
                Ok(parsed) if parsed >= 1 => options.page_count = Some(parsed),
                _ => return export_kipo_xml_usage(stdout),
            },
            "--schema-dir" => schema_dir = Some(value.clone()),
            _ => return export_kipo_xml_usage(stdout),
        }
        index += 2;
    }
    let input_path = Path::new(input);
    let output_path = Path::new(output);
    if output_path.exists() {
        let mut error = CoreError::new(ErrorCode::OutputExists, "export_kipo", false);
        error.source = output_path
            .file_name()
            .map(|value| value.to_string_lossy().to_string());
        let envelope: CommandEnvelope<KipoXmlExportResult> =
            error_envelope("export-kipo-xml", error);
        let _ = write_envelope(stdout, &envelope);
        return EXIT_VERIFY_FAILED;
    }
    let export = match hlt_core::export_kipo_xml_path(input_path, &options) {
        Ok(value) => value,
        Err(error) => {
            let envelope: CommandEnvelope<KipoXmlExportResult> =
                error_envelope("export-kipo-xml", error);
            let _ = write_envelope(stdout, &envelope);
            return EXIT_VERIFY_FAILED;
        }
    };
    let bytes = export.xml.as_bytes();
    if let Err(error) = schema_gate("export.xml", bytes, schema_dir.as_deref()) {
        let envelope: CommandEnvelope<KipoXmlExportResult> =
            error_envelope("export-kipo-xml", error);
        let _ = write_envelope(stdout, &envelope);
        return EXIT_VERIFY_FAILED;
    }
    let mut file = match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(output_path)
    {
        Ok(file) => file,
        Err(error) => {
            let mut failure = CoreError::new(ErrorCode::IoError, "export_kipo", false);
            failure
                .details
                .insert("io".into(), error.kind().to_string());
            let envelope: CommandEnvelope<KipoXmlExportResult> =
                error_envelope("export-kipo-xml", failure);
            let _ = write_envelope(stdout, &envelope);
            return EXIT_VERIFY_FAILED;
        }
    };
    if file.write_all(bytes).is_err() || file.sync_all().is_err() {
        return EXIT_VERIFY_FAILED;
    }
    let result = KipoXmlExportResult {
        input_source: file_label(input_path),
        output_source: file_label(output_path),
        output_sha256: export.xml_sha256.clone(),
        output_bytes: bytes.len().to_string(),
        paragraph_count: export.paragraph_count.to_string(),
        claim_count: export.claim_count.to_string(),
        figure_count: export.figure_count.to_string(),
        image_count: export.images.len().to_string(),
    };
    let mut envelope = success_envelope("export-kipo-xml", result);
    // 경고를 못 얻는 문서(편집 세션으로 안 열리는 것)여도 XML 은 이미 나갔다.
    envelope.warnings = hlt_core::EditorSession::open(input_path)
        .map(|mut session| remaining_errors(&mut session))
        .unwrap_or_default();
    if write_envelope(stdout, &envelope).is_err() {
        return EXIT_VERIFY_FAILED;
    }
    EXIT_OK
}

fn file_label(path: &Path) -> String {
    path.file_name()
        .map(|value| value.to_string_lossy().to_string())
        .unwrap_or_default()
}

#[derive(Debug, Serialize)]
struct FinExportResult {
    input_source: String,
    output_source: String,
    output_sha256: String,
    output_bytes: String,
    hlz_bytes: String,
    xml_bytes: String,
    paragraph_count: String,
    claim_count: String,
    figure_count: String,
    image_count: String,
    amendment_count: String,
    /// `--allow-missing-heading` 로 사유를 받고 지나간 필수 표제.
    allowed_missing: Vec<AllowedMissing>,
}

#[derive(Debug, Serialize, Clone)]
struct AllowedMissing {
    heading: String,
    reason: String,
}

/// 제출파일 관문: 빠진 필수 표제(E-245)가 사유와 함께 허용되지 않았으면 거부한다. 통과하면 (허용한 것, E-249 경고).
/// 사고(2026-11-09): 【발명의 내용】 36문단이 상류에서 조용히 빠진 HLT 로 제출파일이 그대로 만들어졌다.
fn required_heading_gate(
    input: &Path,
    allow: &[AllowedMissing],
) -> Result<(Vec<AllowedMissing>, Vec<String>), CoreError> {
    let mut session = hlt_core::EditorSession::open(input)?;
    let missing = hlt_core::missing_required_headings(&session.paragraphs());
    let refused: Vec<&str> = missing
        .iter()
        .copied()
        .filter(|name| !allow.iter().any(|a| a.heading == *name))
        .collect();
    if !refused.is_empty() {
        let mut error = CoreError::new(ErrorCode::StructureInvalid, "export_fin", false);
        error
            .details
            .insert("reason".into(), "required_heading_missing".into());
        error.details.insert("missing".into(), refused.join(","));
        return Err(error);
    }
    let allowed: Vec<AllowedMissing> = allow
        .iter()
        .filter(|a| missing.contains(&a.heading.as_str()))
        .cloned()
        .collect();
    let mut warnings = remaining_errors(&mut session);
    // 사유를 받고 지나간 표제는 `allowed_missing` 에 있다. 【청구범위】 아래 청구항이 없다는 E-245 는 남긴다.
    warnings.retain(|warning| {
        !allowed
            .iter()
            .any(|a| *warning == format!("E-245 【{}】이 없습니다", a.heading))
    });
    Ok((allowed, warnings))
}

/// 제출파일은 만들어지지만 남아 있는 점검 오류 — 접수에서 걸리거나 내용이 빠지거나 앞 항목에 섞인다. 점검을 따로 돌리지 않았어도
/// 알게 한다(문장은 `check-submission` 과 같다). 필수 표제의 빈 내용(E-249) · 빠지는 표제 글자는 경고 등급이지만 함께 알린다.
fn remaining_errors(session: &mut hlt_core::EditorSession) -> Vec<String> {
    session.wait_ready().ok();
    session
        .submission_checks()
        .into_iter()
        .filter(|issue| {
            hlt_core::severity(issue) == hlt_core::Severity::Error
                || issue.kind == hlt_core::SubmitKind::HeadingDropped
                || issue.code == Some("E-249")
        })
        .map(|issue| match issue.code {
            Some(code) => format!("{code} {}", issue.detail),
            None => issue.detail,
        })
        .collect()
}

/// 제출 직전 KIPO 스키마 문(P4-1). `schema_dir` 가 없으면 열어 둔다 — KIPO 스키마는 저장소 밖 자산이라 경로로 받는다.
fn schema_gate(name: &str, bytes: &[u8], schema_dir: Option<&str>) -> Result<(), CoreError> {
    let Some(dir) = schema_dir else {
        return Ok(());
    };
    let report = hlt_core::validate_kipo_package(name, bytes, Path::new(dir))?;
    if report.valid() {
        return Ok(());
    }
    let mut error = CoreError::new(ErrorCode::VerificationFailed, "kipo_schema", false);
    if let Some((document, result)) = report.documents.iter().find(|(_, result)| !result.valid) {
        error.source = Some(document.clone());
        error
            .details
            .insert("errors".into(), result.errors.join("\n"));
    }
    Err(error)
}

#[derive(Debug, Serialize)]
struct SchemaDocumentResult {
    name: String,
    valid: bool,
    errors: Vec<String>,
}

#[derive(Debug, Serialize)]
struct SchemaValidationResult {
    input_source: String,
    valid: bool,
    documents: Vec<SchemaDocumentResult>,
    skipped: Vec<String>,
}

fn validate_kipo_xml_usage<O: Write>(stdout: &mut O) -> u8 {
    usage_error("validate-kipo-xml", stdout)
}

/// KIPO 스키마 검증(통특기 제출파일 생성의 「XML 파일 검증」). 통과하지 않으면 결과를 실은 채 종료 코드로 알린다.
fn run_validate_kipo_xml<O: Write>(args: &[String], stdout: &mut O) -> u8 {
    let (Some(input), Some("--schema-dir"), Some(dir), None) = (
        args.get(1),
        args.get(2).map(String::as_str),
        args.get(3),
        args.get(4),
    ) else {
        return validate_kipo_xml_usage(stdout);
    };
    let input_path = Path::new(input);
    let report = std::fs::read(input_path)
        .map_err(|error| {
            let mut failure = CoreError::new(ErrorCode::IoError, "kipo_schema", false);
            failure
                .details
                .insert("io".into(), error.kind().to_string());
            failure
        })
        .and_then(|bytes| {
            hlt_core::validate_kipo_package(&file_label(input_path), &bytes, Path::new(dir))
        });
    let report = match report {
        Ok(report) => report,
        Err(error) => {
            let envelope: CommandEnvelope<SchemaValidationResult> =
                error_envelope("validate-kipo-xml", error);
            let _ = write_envelope(stdout, &envelope);
            return EXIT_VERIFY_FAILED;
        }
    };
    let valid = report.valid();
    let result = SchemaValidationResult {
        input_source: file_label(input_path),
        valid,
        documents: report
            .documents
            .into_iter()
            .map(|(name, result)| SchemaDocumentResult {
                name,
                valid: result.valid,
                errors: result.errors,
            })
            .collect(),
        skipped: report.skipped,
    };
    let envelope = success_envelope("validate-kipo-xml", result);
    if write_envelope(stdout, &envelope).is_err() {
        return EXIT_VERIFY_FAILED;
    }
    if valid { EXIT_OK } else { EXIT_VERIFY_FAILED }
}

#[derive(Debug, Serialize)]
struct ClaimCheckResult {
    input_source: String,
    claim_count: usize,
    error_count: usize,
    /// 빈 번호에 채운 「삭제」 항(보정 명세서).
    filled: Vec<String>,
    claims: Vec<hlt_core::ClaimVerdict>,
}

fn check_claims_usage<O: Write>(stdout: &mut O) -> u8 {
    usage_error("check-claims", stdout)
}

/// 청구항 오류점검(특허로 점검 페이지 JS). 판정이 나면 오류가 있어도 0 — 페이지처럼 알려 주기만 한다.
fn run_check_claims<O: Write>(args: &[String], stdout: &mut O) -> u8 {
    let (Some(input), Some("--checker-dir"), Some(dir), None) = (
        args.get(1),
        args.get(2).map(String::as_str),
        args.get(3),
        args.get(4),
    ) else {
        return check_claims_usage(stdout);
    };
    let input_path = Path::new(input);
    let report = claim_check_xml(input_path).and_then(|xml| {
        let claims = hlt_core::claim_list_from_xml(&xml);
        hlt_core::check_claims(&claims, Path::new(dir)).map(|report| (claims.len(), report))
    });
    let (claim_count, report) = match report {
        Ok(value) => value,
        Err(error) => {
            let envelope: CommandEnvelope<ClaimCheckResult> = error_envelope("check-claims", error);
            let _ = write_envelope(stdout, &envelope);
            return EXIT_VERIFY_FAILED;
        }
    };
    let result = ClaimCheckResult {
        input_source: file_label(input_path),
        claim_count,
        error_count: report.error_count(),
        filled: report.filled,
        claims: report.claims,
    };
    if write_envelope(stdout, &success_envelope("check-claims", result)).is_err() {
        return EXIT_VERIFY_FAILED;
    }
    EXIT_OK
}

/// 점검할 KIPO XML: `.HLT` 는 제출 XML 내보내기, `.xml` 은 그대로.
fn claim_check_xml(path: &Path) -> Result<String, CoreError> {
    let io = |kind: std::io::ErrorKind| {
        let mut failure = CoreError::new(ErrorCode::IoError, "claim_check", false);
        failure.details.insert("io".into(), kind.to_string());
        failure
    };
    let lower = path.to_string_lossy().to_ascii_lowercase();
    if lower.ends_with(".hlt") {
        return hlt_core::export_kipo_xml_path(path, &hlt_core::KipoExportOptions::default())
            .map(|export| export.xml);
    }
    let bytes = std::fs::read(path).map_err(|error| io(error.kind()))?;
    String::from_utf8(bytes)
        .map_err(|_| CoreError::new(ErrorCode::UnsupportedFormat, "claim_check", false))
}

/// `--overwrite`(값 없는 선택 인자)를 떼어 낸다 — 있으면 출력 파일이 있어도 덮는다.
fn take_overwrite(args: &[String]) -> (Vec<String>, bool) {
    let overwrite = args.iter().any(|value| value == "--overwrite");
    let rest = args
        .iter()
        .filter(|value| *value != "--overwrite")
        .cloned()
        .collect();
    (rest, overwrite)
}

/// 출력 쓰기. 덮지 않으면 없는 파일만 만든다. 덮으면 옆 임시 파일에 다 쓴 뒤 바꿔 끼운다
/// (실패해도 옛 파일이 남는다 · 출력이 입력 `.fin` 자리여도 입력은 이미 다 읽었다).
fn write_output(path: &Path, bytes: &[u8], overwrite: bool) -> std::io::Result<()> {
    if !overwrite {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)?;
        file.write_all(bytes)?;
        return file.sync_all();
    }
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(".tmp");
    let written = std::fs::File::create(&temporary)
        .and_then(|mut file| file.write_all(bytes).and_then(|()| file.sync_all()))
        .and_then(|()| std::fs::rename(&temporary, path));
    if written.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    written
}

fn export_fin_usage<O: Write>(stdout: &mut O) -> u8 {
    usage_error("export-fin", stdout)
}

fn run_export_fin<O: Write, E: Write>(args: &[String], stdout: &mut O, _stderr: &mut E) -> u8 {
    let (args, overwrite) = take_overwrite(args);
    let args = args.as_slice();
    let (Some(input), Some(output)) = (args.get(1), args.get(2)) else {
        return export_fin_usage(stdout);
    };
    let mut kipo = hlt_core::KipoExportOptions::default();
    let mut fin = hlt_core::FinExportOptions {
        hlz_name: String::new(),
        app_date: String::new(),
        app_time: String::new(),
        image_time: String::new(),
        amendments: Vec::new(),
    };
    let mut schema_dir: Option<String> = None;
    let mut allow: Vec<AllowedMissing> = Vec::new();
    let mut index = 3_usize;
    while index < args.len() {
        let Some(value) = args.get(index + 1) else {
            return export_fin_usage(stdout);
        };
        match args[index].as_str() {
            "--hlz-name" => fin.hlz_name = value.clone(),
            "--app-date" => fin.app_date = value.clone(),
            "--app-time" => fin.app_time = value.clone(),
            "--image-time" => fin.image_time = value.clone(),
            "--document-id" => kipo.document_id = value.clone(),
            "--keaps-version" => kipo.keaps_version = value.clone(),
            "--image-stem" => kipo.image_stem = value.clone(),
            "--page-count" => match value.parse::<u32>() {
                Ok(parsed) if parsed >= 1 => kipo.page_count = Some(parsed),
                _ => return export_fin_usage(stdout),
            },
            "--amendment" => {
                let parts: Vec<&str> = value.split('=').collect();
                let [name, xml_path, date] = parts.as_slice() else {
                    return export_fin_usage(stdout);
                };
                let Ok(xml) = std::fs::read_to_string(xml_path) else {
                    return export_fin_usage(stdout);
                };
                let Ok(bytes) = hlt_core::build_amendment_dta(name, &xml) else {
                    return export_fin_usage(stdout);
                };
                fin.amendments.push(hlt_core::FinAmendment {
                    file_name: (*name).to_string(),
                    date: (*date).to_string(),
                    bytes,
                });
            }
            "--schema-dir" => schema_dir = Some(value.clone()),
            "--allow-missing-heading" => match value.split_once('=') {
                Some((heading, reason))
                    if !heading.trim().is_empty() && !reason.trim().is_empty() =>
                {
                    allow.push(AllowedMissing {
                        heading: heading.trim().to_string(),
                        reason: reason.trim().to_string(),
                    })
                }
                _ => return export_fin_usage(stdout),
            },
            _ => return export_fin_usage(stdout),
        }
        index += 2;
    }
    if fin.hlz_name.is_empty() || fin.app_date.is_empty() || fin.app_time.is_empty() {
        return export_fin_usage(stdout);
    }
    let input_path = Path::new(input);
    let output_path = Path::new(output);
    if output_path.exists() && !overwrite {
        let mut error = CoreError::new(ErrorCode::OutputExists, "export_fin", false);
        error.source = output_path
            .file_name()
            .map(|value| value.to_string_lossy().to_string());
        let envelope: CommandEnvelope<FinExportResult> = error_envelope("export-fin", error);
        let _ = write_envelope(stdout, &envelope);
        return EXIT_VERIFY_FAILED;
    }
    let (allowed_missing, gate_warnings) = match required_heading_gate(input_path, &allow) {
        Ok(value) => value,
        Err(error) => {
            let envelope: CommandEnvelope<FinExportResult> = error_envelope("export-fin", error);
            let _ = write_envelope(stdout, &envelope);
            return EXIT_VERIFY_FAILED;
        }
    };
    let export = match hlt_core::export_fin_path(input_path, &kipo, &fin) {
        Ok(value) => value,
        Err(error) => {
            let envelope: CommandEnvelope<FinExportResult> = error_envelope("export-fin", error);
            let _ = write_envelope(stdout, &envelope);
            return EXIT_VERIFY_FAILED;
        }
    };
    if let Err(error) = schema_gate(&file_label(output_path), &export.fin, schema_dir.as_deref()) {
        let envelope: CommandEnvelope<FinExportResult> = error_envelope("export-fin", error);
        let _ = write_envelope(stdout, &envelope);
        return EXIT_VERIFY_FAILED;
    }
    if let Err(error) = write_output(output_path, &export.fin, overwrite) {
        let mut failure = CoreError::new(ErrorCode::IoError, "export_fin", false);
        failure
            .details
            .insert("io".into(), error.kind().to_string());
        let envelope: CommandEnvelope<FinExportResult> = error_envelope("export-fin", failure);
        let _ = write_envelope(stdout, &envelope);
        return EXIT_VERIFY_FAILED;
    }
    let result = FinExportResult {
        input_source: file_label(input_path),
        output_source: file_label(output_path),
        output_sha256: hlt_core::sha256_hex(&export.fin),
        output_bytes: export.fin.len().to_string(),
        hlz_bytes: export.hlz_bytes.to_string(),
        xml_bytes: export.xml_bytes.to_string(),
        paragraph_count: export.paragraph_count.to_string(),
        claim_count: export.claim_count.to_string(),
        figure_count: export.figure_count.to_string(),
        image_count: export.image_count.to_string(),
        amendment_count: fin.amendments.len().to_string(),
        allowed_missing,
    };
    let mut envelope = success_envelope("export-fin", result);
    envelope.warnings = gate_warnings;
    if write_envelope(stdout, &envelope).is_err() {
        return EXIT_VERIFY_FAILED;
    }
    EXIT_OK
}

#[derive(Debug, Serialize)]
struct AmendmentExportResult {
    before_source: String,
    after_source: String,
    output_source: String,
    output_sha256: String,
    output_bytes: String,
    /// 바뀐 요소 전부(청구항 · 문단 · 도면 · 명칭 · 요약).
    amended_claims: String,
    /// 지운 청구항.
    deleted_claims: String,
    /// 청구항이 아닌 지운 요소(문단 · 도면).
    deleted_items: String,
    /// 새로 넣은 요소.
    inserted_items: String,
}

/// 보정서에 담기지 않은 변경 안내.
fn not_included_warnings(names: &[String]) -> Vec<String> {
    names
        .iter()
        .map(|name| format!("{name} 변경은 보정서에 담기지 않았습니다 — 통특기에서 보정하세요"))
        .collect()
}

fn export_amendment_usage<O: Write>(stdout: &mut O) -> u8 {
    usage_error("export-amendment", stdout)
}

fn run_export_amendment<O: Write, E: Write>(
    args: &[String],
    stdout: &mut O,
    _stderr: &mut E,
) -> u8 {
    let (args, overwrite) = take_overwrite(args);
    let args = args.as_slice();
    let (Some(before), Some(after), Some(output)) = (args.get(1), args.get(2), args.get(3)) else {
        return export_amendment_usage(stdout);
    };
    let kipo = hlt_core::KipoExportOptions::default();
    let mut options = hlt_core::AmendmentOptions::default();
    // 보정 전이 최종본 `.fin` 이면 통특기 보정서생성처럼 새 `.fin`(dta 를 더한 것)을 쓴다.
    let fin_mode = before.to_ascii_lowercase().ends_with(".fin");
    if fin_mode {
        options.dta_version = String::new();
    }
    let (mut dta_name, mut date) = (String::new(), String::new());
    let mut index = 4_usize;
    while index < args.len() {
        let Some(value) = args.get(index + 1) else {
            return export_amendment_usage(stdout);
        };
        match args[index].as_str() {
            "--document-id" => options.document_id = value.clone(),
            "--dta-version" => options.dta_version = value.clone(),
            "--keaps-version" => options.keaps_version = value.clone(),
            "--doc-type" => options.doc_type = value.clone(),
            "--en-title" => options.invention_en_title = value.clone(),
            "--image-time" => options.image_time = value.clone(),
            "--ko-title" => options.invention_ko_title = value.clone(),
            "--dta-name" if fin_mode => dta_name = value.clone(),
            "--date" if fin_mode => date = value.clone(),
            _ => return export_amendment_usage(stdout),
        }
        index += 2;
    }
    let output_path = Path::new(output);
    if output_path.exists() && !overwrite {
        let mut error = CoreError::new(ErrorCode::OutputExists, "export_amendment", false);
        error.source = output_path
            .file_name()
            .map(|value| value.to_string_lossy().to_string());
        let envelope: CommandEnvelope<AmendmentExportResult> =
            error_envelope("export-amendment", error);
        let _ = write_envelope(stdout, &envelope);
        return EXIT_VERIFY_FAILED;
    }
    if fin_mode && (dta_name.is_empty() || date.is_empty()) {
        return export_amendment_usage(stdout);
    }
    let name = file_label(output_path);
    let exported = if fin_mode {
        hlt_core::export_amendment_from_fin(
            Path::new(before),
            Path::new(after),
            &dta_name,
            &date,
            &kipo,
            &options,
        )
        .map(|export| (export.fin, export.xml, export.not_included))
    } else {
        hlt_core::export_amendment_path(Path::new(before), Path::new(after), &name, &kipo, &options)
            .map(|export| (export.dta, export.xml, export.not_included))
    };
    let (bytes, xml, not_included) = match exported {
        Ok(value) => value,
        Err(error) => {
            let envelope: CommandEnvelope<AmendmentExportResult> =
                error_envelope("export-amendment", error);
            let _ = write_envelope(stdout, &envelope);
            return EXIT_VERIFY_FAILED;
        }
    };
    if let Err(error) = write_output(output_path, &bytes, overwrite) {
        let mut failure = CoreError::new(ErrorCode::IoError, "export_amendment", false);
        failure
            .details
            .insert("io".into(), error.kind().to_string());
        let envelope: CommandEnvelope<AmendmentExportResult> =
            error_envelope("export-amendment", failure);
        let _ = write_envelope(stdout, &envelope);
        return EXIT_VERIFY_FAILED;
    }
    let items = hlt_core::amendment_items(&xml);
    let count = |method: &str, claim: Option<bool>| {
        items
            .iter()
            .filter(|item| {
                item.method == method
                    && claim.is_none_or(|claim| item.target.starts_with("청구항 ") == claim)
            })
            .count()
            .to_string()
    };
    let result = AmendmentExportResult {
        before_source: file_label(Path::new(before)),
        after_source: file_label(Path::new(after)),
        output_source: name,
        output_sha256: hlt_core::sha256_hex(&bytes),
        output_bytes: bytes.len().to_string(),
        amended_claims: count("정정", None),
        deleted_claims: count("삭제", Some(true)),
        deleted_items: count("삭제", Some(false)),
        inserted_items: count("추가", None),
    };
    let mut envelope = success_envelope("export-amendment", result);
    envelope.warnings = not_included_warnings(&not_included);
    if write_envelope(stdout, &envelope).is_err() {
        return EXIT_VERIFY_FAILED;
    }
    EXIT_OK
}
