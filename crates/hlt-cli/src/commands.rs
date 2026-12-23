//! 명령 표 — 분기 · 도움말 · 사용법 오류 · 「이 명령을 뜻했나요」가 모두 이 표 하나를 읽는다.
//! 명령을 더하면 여기 한 줄을 더한다(`contracts/command-v1.schema.json` 의 명령 목록은 테스트가 이 표와 맞춘다).

use std::io::Write;

use hlt_core::{CoreError, ErrorCode};
use serde::Serialize;

use crate::{EXIT_OK, EXIT_USAGE, error_envelope, success_envelope, write_envelope};

pub(crate) type Run = fn(&[String], &mut dyn Write, &mut dyn Write) -> u8;

pub(crate) struct CommandDef {
    pub name: &'static str,
    /// 한 줄 사용법(`hlt-cli` 뒤에 오는 글).
    pub usage: &'static str,
    pub summary: &'static str,
    pub run: Run,
    /// `--operations` 파일의 JSON 스키마(요청을 읽는 자료형에서 만든다).
    pub request_schema: Option<fn() -> serde_json::Value>,
}

/// stdout 만 쓰는 처리기.
macro_rules! out {
    ($run:path) => {
        |args, mut stdout, _stderr| $run(args, &mut stdout)
    };
}
/// stdout · stderr 를 다 쓰는 처리기.
macro_rules! both {
    ($run:path) => {
        |args, mut stdout, mut stderr| $run(args, &mut stdout, &mut stderr)
    };
}
macro_rules! schema {
    ($request:ty) => {
        Some(|| serde_json::to_value(schemars::schema_for!($request)).unwrap_or_default())
    };
}

pub(crate) const COMMANDS: &[CommandDef] = &[
    CommandDef {
        name: "version",
        usage: "version",
        summary: "이 실행 파일을 빌드한 태그 · 커밋 · 고친 채 빌드했는지",
        run: out!(crate::run_version),
        request_schema: None,
    },
    CommandDef {
        name: "verify",
        usage: "verify <in.HLT> [--human]",
        summary: "HLT 구조 검증(컨테이너 · CRC · 창)",
        run: both!(crate::run_verify),
        request_schema: None,
    },
    CommandDef {
        name: "inspect",
        usage: "inspect <in.HLT> [--kind summary|sections|paragraphs|tables|cells|images] [--cursor <n>] [--limit <1..500>] [--human]",
        summary: "HLT 읽기: 요약 · 절 · 문단 · 표 · 칸 · 그림(쪽 단위)",
        run: both!(crate::run_inspect),
        request_schema: None,
    },
    CommandDef {
        name: "inspect-docx",
        usage: "inspect-docx <in.docx> [--kind summary|sections|paragraphs|tables|cells|images|media] [--cursor <n>] [--limit <1..500>]",
        summary: "Word 문서 읽기",
        run: both!(crate::run_inspect_docx),
        request_schema: None,
    },
    CommandDef {
        name: "inspect-kipo-xml",
        usage: "inspect-kipo-xml <in.xml> [--kind summary|sections|paragraphs|tables|cells|images] [--cursor <n>] [--limit <1..500>] [--human]",
        summary: "KIPO XML 읽기",
        run: both!(crate::run_inspect_kipo_xml),
        request_schema: None,
    },
    CommandDef {
        name: "inspect-hml",
        usage: "inspect-hml <in.hml> [--kind summary|sections|paragraphs|tables|cells|images] [--cursor <n>] [--limit <1..500>] [--human]",
        summary: "HML 읽기",
        run: both!(crate::run_inspect_hml),
        request_schema: None,
    },
    CommandDef {
        name: "inspect-formats",
        usage: "inspect-formats <in.HLT> [--cursor <n>] [--limit <1..500>]",
        summary: "문단 글자서식 목록",
        run: out!(crate::run_inspect_formats),
        request_schema: None,
    },
    CommandDef {
        name: "inspect-cell-formats",
        usage: "inspect-cell-formats <in.HLT> [--cursor <n>] [--limit <1..500>]",
        summary: "표 칸 글자서식 목록",
        run: out!(crate::run_inspect_cell_formats),
        request_schema: None,
    },
    CommandDef {
        name: "edit-plan",
        usage: "edit-plan <in.HLT> --operations <ops.json>",
        summary: "같은 길이 글 고치기 미리 보기(파일을 쓰지 않는다)",
        run: out!(crate::run_edit_plan),
        request_schema: schema!(hlt_core::ExactTextEditRequest),
    },
    CommandDef {
        name: "save-as-new",
        usage: "save-as-new <in.HLT> <absent-out.HLT> --operations <ops.json>",
        summary: "같은 길이 글 고치기를 새 파일로 저장",
        run: out!(crate::run_edit_save),
        request_schema: schema!(hlt_core::ExactTextEditRequest),
    },
    CommandDef {
        name: "edit-plan-variable",
        usage: "edit-plan-variable <in.HLT> --operations <ops.json>",
        summary: "길이가 바뀌는 글 고치기 미리 보기(파일을 쓰지 않는다)",
        run: out!(crate::run_variable_edit_plan),
        request_schema: schema!(hlt_core::ExactTextEditRequest),
    },
    CommandDef {
        name: "save-variable-as-new",
        usage: "save-variable-as-new <in.HLT> <absent-out.HLT> --operations <ops.json>",
        summary: "길이가 바뀌는 글 고치기를 새 파일로 저장",
        run: out!(crate::run_variable_edit_save),
        request_schema: schema!(hlt_core::ExactTextEditRequest),
    },
    CommandDef {
        name: "format-plan",
        usage: "format-plan <in.HLT> --operations <ops.json>",
        summary: "글자서식 · 정렬 고치기 미리 보기",
        run: out!(crate::run_format_edit_plan),
        request_schema: schema!(hlt_core::FormatEditRequest),
    },
    CommandDef {
        name: "save-formats-as-new",
        usage: "save-formats-as-new <in.HLT> <absent-out.HLT> --operations <ops.json>",
        summary: "글자서식 · 정렬 고치기를 새 파일로 저장",
        run: out!(crate::run_format_edit_save),
        request_schema: schema!(hlt_core::FormatEditRequest),
    },
    CommandDef {
        name: "cell-format-plan",
        usage: "cell-format-plan <in.HLT> --operations <ops.json>",
        summary: "표 칸 글자서식 고치기 미리 보기",
        run: out!(crate::run_cell_format_edit_plan),
        request_schema: schema!(hlt_core::CellFormatEditRequest),
    },
    CommandDef {
        name: "save-cell-formats-as-new",
        usage: "save-cell-formats-as-new <in.HLT> <absent-out.HLT> --operations <ops.json>",
        summary: "표 칸 글자서식 고치기를 새 파일로 저장",
        run: out!(crate::run_cell_format_edit_save),
        request_schema: schema!(hlt_core::CellFormatEditRequest),
    },
    CommandDef {
        name: "table-plan",
        usage: "table-plan <in.HLT> --operations <ops.json>",
        summary: "표 구조 고치기 미리 보기(새 표 · 줄 · 칸 · 병합 · 분할)",
        run: out!(crate::run_table_edit_plan),
        request_schema: schema!(hlt_core::TableEditRequest),
    },
    CommandDef {
        name: "save-table-as-new",
        usage: "save-table-as-new <in.HLT> <absent-out.HLT> --dialect patent-specification-ko|pct-patent --operations <ops.json>",
        summary: "표 구조 고치기를 새 파일로 저장",
        run: out!(crate::run_table_edit_save),
        request_schema: schema!(hlt_core::TableEditRequest),
    },
    CommandDef {
        name: "set-paragraph-shapes-as-new",
        usage: "set-paragraph-shapes-as-new <in.HLT> <absent-out.HLT> --operations <ops.json>",
        summary: "문단 정렬 · 들여쓰기를 새 파일로 저장",
        run: out!(crate::run_set_paragraph_shapes),
        request_schema: schema!(crate::ParagraphShapeRequest),
    },
    CommandDef {
        name: "number-paragraphs",
        usage: "number-paragraphs <in.HLT> <absent-out.HLT>",
        summary: "본문 문단에 식별번호를 1부터 매긴 새 파일",
        run: out!(crate::run_number_paragraphs),
        request_schema: None,
    },
    CommandDef {
        name: "edit-as-new",
        usage: "edit-as-new <in.HLT> <absent-out.HLT> --operations <ops.json> [--amendment <absent-out.fin> --dta-name <name.dta> --date <YYYY-MM-DD>]",
        summary: "편집기 세션 고침(문단 글 · 합치기 · 표 칸 글 · 그림 넣기/바꾸기 · 검토보고서 보정안)을 새 파일로, 선택으로 보정서까지",
        run: out!(crate::run_edit_as_new),
        request_schema: schema!(crate::EditRequest),
    },
    CommandDef {
        name: "review-report",
        usage: "review-report <report.docx>",
        summary: "OA 검토보고서 Word 읽기(보정안 · 오기 후보)",
        run: out!(crate::run_review_report),
        request_schema: None,
    },
    CommandDef {
        name: "generate-hlt",
        usage: "generate-hlt <in.docx|in.xml|in.hml|in.hwp|in.hwpx> <absent-out.HLT> --dialect patent-specification-ko|pct-patent [--substitutions <map.json>]",
        summary: "Word · KIPO XML · HML · 한글 문서 → HLT 명세서",
        run: out!(crate::run_generate_hlt),
        request_schema: None,
    },
    CommandDef {
        name: "new-spec",
        usage: "new-spec <absent-out.HLT> [--kind patent|utility|pct] [--drawings] [--deferred] [--industrial]",
        summary: "빈 명세서 서식",
        run: out!(crate::run_new_spec),
        request_schema: None,
    },
    CommandDef {
        name: "new-opinion",
        usage: "new-opinion <absent-out.HLT> [--body <body.txt>]",
        summary: "새 의견서(본문 줄 하나 = 문단 하나)",
        run: out!(crate::run_new_opinion),
        request_schema: None,
    },
    CommandDef {
        name: "new-from-template",
        usage: "new-from-template <template.frm> <absent-out.HLT>",
        summary: "서식 파일(.frm)로 새 문서",
        run: out!(crate::run_new_from_template),
        request_schema: None,
    },
    CommandDef {
        name: "repack-as-new",
        usage: "repack-as-new <in.HLT> <absent-out.HLT>",
        summary: "내용을 바꾸지 않고 새 파일로 다시 묶기",
        run: out!(crate::run_repack),
        request_schema: None,
    },
    CommandDef {
        name: "open-package",
        usage: "open-package <in.hlz|in.fin> <absent-out.HLT>",
        summary: "제출파일(.hlz) · 최종본(.fin) → HLT",
        run: out!(crate::run_open_package),
        request_schema: None,
    },
    CommandDef {
        name: "export-docx",
        usage: "export-docx <in.HLT> <absent-out.docx>",
        summary: "Word 로 저장",
        run: out!(crate::run_export_docx),
        request_schema: None,
    },
    CommandDef {
        name: "export-kipo-xml",
        usage: "export-kipo-xml <in.HLT> <absent-out.xml> [--document-id <id>] [--keaps-version <v>] [--image-stem <stem>] [--page-count <n>] [--schema-dir <Epasl/INCLUDE/Schema>]",
        summary: "제출 KIPO XML 내보내기",
        run: both!(crate::run_export_kipo_xml),
        request_schema: None,
    },
    CommandDef {
        name: "export-fin",
        usage: "export-fin <in.HLT> <absent-out.fin> --hlz-name <name.hlz> --app-date <YYYY-MM-DD> --app-time <stamp> [--image-time <YYYY:MM:DD HH:MM:SS>] [--schema-dir <Epasl/INCLUDE/Schema>] [--document-id <id>] [--page-count <n>] [--amendment <name.dta>=<amendment.xml>=<YYYY-MM-DD>]... [--allow-missing-heading <표제>=<사유>]... [--overwrite]",
        summary: "제출파일(.fin) 만들기",
        run: both!(crate::run_export_fin),
        request_schema: None,
    },
    CommandDef {
        name: "export-amendment",
        usage: "export-amendment <before.HLT> <after.HLT> <absent-out.dta> [--document-id <id>] [--dta-version <v>] [--keaps-version <v>] [--en-title <text>] [--image-time <YYYY:MM:DD HH:MM:SS>] [--overwrite] | export-amendment <final.fin> <after.HLT> <absent-out.fin> --dta-name <name.dta> --date <YYYY-MM-DD> [--overwrite]",
        summary: "보정서(.dta) 또는 보정서가 붙은 새 최종본(.fin)",
        run: both!(crate::run_export_amendment),
        request_schema: None,
    },
    CommandDef {
        name: "print-pdf",
        usage: "print-pdf <in.HLT> <absent-out.pdf> --font <ttf|ttc> [--font-index <n>] [--no-page-numbers]",
        summary: "PDF 로 인쇄",
        run: out!(crate::run_print_pdf),
        request_schema: None,
    },
    CommandDef {
        name: "render",
        usage: "render <in.HLT> <absent-out-dir> --font <ttf|ttc> [--font-index <n>] [--page <n>] [--scale <0.25..8>] [--grid] [--cols <1..20>]",
        summary: "쪽마다 PNG 로(인쇄 PDF 와 같은 그림 · 기본 배율 2 · --grid 는 모든 쪽을 한 장에)",
        run: out!(crate::render::run_render),
        request_schema: None,
    },
    CommandDef {
        name: "check-submission",
        usage: "check-submission <in.HLT|in.hlz|in.fin>",
        summary: "제출 전 점검(앱과 같은 점검 · 읽기만) — 오류 · 경고마다 통특기 오류코드와 문단 id",
        run: out!(crate::check::run_check_submission),
        request_schema: None,
    },
    CommandDef {
        name: "check-numbers",
        usage: "check-numbers <in.HLT> <source.docx|source.pdf|source.xlf|.xliff|.txlf|.mxliff>",
        summary: "원문과 짝지은 문장마다 수를 견준다(번역문에만 있는 수 · 원문에만 있는 수 · 두 자리 이상)",
        run: out!(crate::run_check_numbers),
        request_schema: None,
    },
    CommandDef {
        name: "validate-kipo-xml",
        usage: "validate-kipo-xml <in.xml|in.hlz|in.fin> --schema-dir <Epasl/INCLUDE/Schema>",
        summary: "KIPO XSD 검증",
        run: out!(crate::run_validate_kipo_xml),
        request_schema: None,
    },
    CommandDef {
        name: "check-claims",
        usage: "check-claims <in.HLT|in.xml> --checker-dir <청구항 점검기 폴더>",
        summary: "KIPO 청구항 점검기 실행",
        run: out!(crate::run_check_claims),
        request_schema: None,
    },
];

pub(crate) fn find(name: &str) -> Option<&'static CommandDef> {
    COMMANDS.iter().find(|def| def.name == name)
}

#[derive(Serialize)]
struct CommandHelp {
    name: &'static str,
    usage: String,
    summary: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    request_schema: Option<serde_json::Value>,
}

fn help_of(def: &CommandDef, with_schema: bool) -> CommandHelp {
    CommandHelp {
        name: def.name,
        usage: format!("hlt-cli {}", def.usage),
        summary: def.summary,
        request_schema: with_schema
            .then(|| def.request_schema.map(|schema| schema()))
            .flatten(),
    }
}

/// `help` · `--help` · `-h`: 명령 목록. `help <명령>` · `<명령> --help`: 그 명령과 요청 스키마.
pub(crate) fn run_help(topic: Option<&str>, stdout: &mut dyn Write) -> u8 {
    let result = match topic {
        None => serde_json::json!({
            "commands": COMMANDS.iter().map(|def| help_of(def, false)).collect::<Vec<_>>(),
            "note": "hlt-cli help <command> 가 그 명령의 요청(--operations) 스키마를 보여 준다. 출력은 늘 없는 새 파일이다.",
        }),
        Some(name) => match find(name) {
            Some(def) => serde_json::json!(help_of(def, true)),
            None => return unknown(name, stdout),
        },
    };
    let _ = write_envelope(&mut &mut *stdout, &success_envelope("help", result));
    EXIT_OK
}

/// 모르는 명령(또는 명령 없음): 가까운 명령과 전체 목록을 실은 사용법 오류.
pub(crate) fn unknown(given: &str, stdout: &mut dyn Write) -> u8 {
    let mut error = CoreError::new(ErrorCode::VerificationFailed, "usage", false);
    let names: Vec<&str> = COMMANDS.iter().map(|def| def.name).collect();
    error.details.insert("commands".into(), names.join(" "));
    error.details.insert(
        "usage".into(),
        "hlt-cli <command> … | hlt-cli help [<command>]".into(),
    );
    if !given.is_empty() {
        error.details.insert("given".into(), given.to_string());
        error.message = format!("모르는 명령입니다: {given}");
        if let Some(near) = nearest(given, &names) {
            error
                .details
                .insert("did_you_mean".into(), near.to_string());
            error.message.push_str(&format!(" — {near} 를 뜻했나요?"));
        }
    }
    let envelope = error_envelope::<serde_json::Value>("help", error);
    let _ = write_envelope(&mut &mut *stdout, &envelope);
    EXIT_USAGE
}

/// 가장 가까운 이름 — 거리 `max(2, 길이/3)` 안에서만(먼 것을 권하면 없는 것보다 나쁘다).
pub(crate) fn nearest<'a>(given: &str, names: &[&'a str]) -> Option<&'a str> {
    let given: Vec<char> = given.chars().take(64).collect();
    let limit = (given.len() / 3).max(2);
    names
        .iter()
        .map(|name| (distance(&given, &name.chars().collect::<Vec<_>>()), *name))
        .filter(|(distance, _)| *distance <= limit)
        .min_by_key(|(distance, _)| *distance)
        .map(|(_, name)| name)
}

/// 편집거리(넣기 · 지우기 · 바꾸기 · 이웃한 두 글자 뒤바뀜 = 1).
fn distance(a: &[char], b: &[char]) -> usize {
    let mut table = vec![vec![0_usize; b.len() + 1]; a.len() + 1];
    for (i, row) in table.iter_mut().enumerate() {
        row[0] = i;
    }
    for (j, cell) in table[0].iter_mut().enumerate() {
        *cell = j;
    }
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut best = (table[i - 1][j] + 1)
                .min(table[i][j - 1] + 1)
                .min(table[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                best = best.min(table[i - 2][j - 2] + 1);
            }
            table[i][j] = best;
        }
    }
    table[a.len()][b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(given: &str) -> Option<&'static str> {
        let names: Vec<&str> = COMMANDS.iter().map(|def| def.name).collect();
        nearest(given, &names)
    }

    #[test]
    fn a_typo_finds_the_command_and_a_far_word_finds_nothing() {
        assert_eq!(near("inspct"), Some("inspect"));
        assert_eq!(near("isnpect"), Some("inspect")); // 이웃 두 글자 뒤바뀜
        assert_eq!(near("print-pfd"), Some("print-pdf"));
        assert_eq!(near("frobnicate"), None);
        assert_eq!(near(""), None);
    }

    #[test]
    fn names_are_unique_and_usage_starts_with_the_name() {
        for (index, def) in COMMANDS.iter().enumerate() {
            assert!(
                COMMANDS[..index].iter().all(|other| other.name != def.name),
                "{}",
                def.name
            );
            assert!(def.usage.starts_with(def.name), "{}", def.name);
        }
    }
}
