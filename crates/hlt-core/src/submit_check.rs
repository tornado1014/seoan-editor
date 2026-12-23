//! 제출 전 점검: 제출파일을 만들기 전에 사람이 눈으로 볼 것 — 빈 식별번호 · 도면 언급과 【도 N】 대응 ·
//! 【부호의 설명】에만 있는 부호 · 청구항 인용. 문단은 큰 절 표제로 나눈다(화면 `sectionOf` 와 같은 규칙).

use serde::Serialize;

use crate::kipo_rules::{normalize, split_table_tails};
use crate::{CitationIssue, CitationKind, EditorParagraph};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SubmitKind {
    /// 번호를 받아야 할 상세설명 단락에 식별번호가 없다.
    Unnumbered,
    /// 본문이 「도 N」을 말하는데 【도 N】 도면이 없다.
    FigureMissing,
    /// 【도 N】 도면이 있는데 본문이 한 번도 말하지 않는다.
    FigureUnmentioned,
    /// 본문이 말하는 【도 N】 도면이 (글이 있는) 【도면의 간단한 설명】에는 없다(확인용).
    FigureUnlisted,
    /// 【부호의 설명】에 있는데 상세설명 본문에 한 번도 안 나온다.
    SignUnused,
    /// 【부호의 설명】에 글이 있는데 「10: 이름」 꼴이 하나도 없어 부호 점검을 못 했다(확인용).
    SignsUnread,
    /// 같은 부호가 서로 다른 이름으로 쓰인다(「몸체(10)」 · 「본체(10)」 · 【부호의 설명】 「10: 몸체」).
    SignNames,
    /// 같은 이름이 서로 다른 부호로 쓰인다(「몸체(10)」 · 「몸체(20)」 — 「10」 · 「10a」는 같은 요소의 부분).
    SignShared,
    /// 청구항 인용 문제(`claim_citation_issues`).
    Citation,
    /// 다중 인용 항을 다시 다중 인용(점검 페이지가 못 읽는 범위 · 「또는」 · 「선행 청구항들」 꼴) — 앱만 보는 규칙이라 확인용.
    MultipleCitation,
    /// 【요약】 글이 권장 400자(공백 빼고)를 넘는다 — 실물 국내 최종본 224건 중 48건이 넘고도 접수됐다(확인용).
    AbstractLong,
    /// 【대표도】가 「도 N」이 아니거나 없는 도면을 가리킨다.
    Representative,
    /// 도면이 있는데 【대표도】가 없다 — 없는 출원도 있으니 막지 않고 알림만.
    RepresentativeMissing,
    /// 본문 없이 곧바로 다음 표제가 오는 표제(묶음 표제는 뺀다).
    EmptyHeading,
    /// 같은 【청구항 N】 · 【도 N】이 두 번(같은 표제가 연달아 오면 앞 것이 빈 표제로 걸린다).
    DuplicateHeading,
    /// 청구항 글이 「.」로 끝나지 않는다.
    ClaimEnding,
    /// 띄어쓰기: 공백 두 칸 · 문장부호 앞 공백 · 글자 뒤 문단 끝 공백 · 전각 공백(확인용).
    Spacing,
    /// 【서열목록】 아래 첨부 줄이 없거나 · 그 파일이 없거나 · ST.26(XML)이 아니다(제출파일을 못 만든다).
    SequenceFile,
    /// 【발명의 명칭】 꼴(한 문단 · 한글{English} · 540바이트 — E-262~270 · E-300 · E-247).
    TitleFormat,
    /// 식별항목 짝 · 자리 · 번호 · 순서 · 필수 · 모르는 표제(E-2xx · S-010).
    Structure,
    /// 표제 · 명칭 · 색인어 · 대표도에 글자 속성(E-260 · E-261).
    HeadingStyle,
    /// 그림 크기 · 【도 N】 · 【대표도】 내용(E-218 · E-240 · E-242).
    Image,
    /// 청구범위 안 공통 표제 · 번호 차례 · 「삭제」(E-310 · E-252 · E-307).
    ClaimBody,
    /// 표 칸 안 【】 · 표 제목 · 그림 표(E-203 · E-215 · E-271).
    Table,
    /// 【표 N】 아래에 진짜 표가 없다 — 바로 아래가 글 · 그림이면 제출파일 만들기가 거절하고(`table_without_table`),
    /// 빈 줄이면 표제 글자만 빠진다.
    TableWithoutTable,
    /// 표를 실을 수 없는 항목(청구항 · 요약 등) 안의 표 — 제출파일 만들기가 거절한다(`table_in_section`).
    TableInSection,
    /// 의견서의 그림 · 표 — 제출파일 만들기가 거절한다(`opinion_image` · `opinion_table`).
    OpinionObject,
    /// 제출파일에 제 항목이 없어 내용이 앞 항목에 붙는 표제(산업상 이용가능성 · 수탁번호 · 색인어 · 참고도 · PCT 꼴 표제).
    HeadingFolded,
    /// 표제 글자만 빠지고 내용은 제자리에 남는 표제(반응식).
    HeadingDropped,
    /// 표준서식과 다른 본문 줄 간격(280% 아님) · 글자 크기(12pt 아님) — 「표준서식으로 고침」이 고친다.
    Format,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SubmitIssue {
    pub kind: SubmitKind,
    /// 통특기 매뉴얼 오류코드(E-266 등) — 같은 규칙이 있으면.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<&'static str>,
    /// 가 볼 문단(없으면 문서 전체의 일).
    pub paragraph_id: Option<String>,
    pub detail: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Section {
    Description,
    Claims,
    Drawings,
    Other,
}

pub(crate) fn heading(text: &str) -> Option<&str> {
    let text = text.trim();
    text.strip_prefix('【')?
        .strip_suffix('】')
        .filter(|inner| !inner.contains('】'))
}

fn sections(paragraphs: &[EditorParagraph]) -> Vec<Section> {
    let mut section = Section::Other;
    paragraphs
        .iter()
        .map(|paragraph| {
            // 실용신안의 【고안의 설명】도 상세설명이다.
            match heading(&paragraph.text).map(normalize).as_deref() {
                Some("발명의 설명") => section = Section::Description,
                Some("청구범위") => section = Section::Claims,
                Some("도면") => section = Section::Drawings,
                Some("요약서") => section = Section::Other,
                _ => {}
            }
            section
        })
        .collect()
}

/// 제출 전 점검(문서 차례대로 · 종류별).
pub fn submission_checks(
    whole: &[EditorParagraph],
    citations: &[CitationIssue],
) -> Vec<SubmitIssue> {
    // 표 바로 뒤 표제는 표 문단의 꼬리다 — 제출파일처럼 따로 세워 본다.
    let paragraphs = &split_table_tails(whole);
    let sections = sections(paragraphs);
    let description: Vec<&EditorParagraph> = paragraphs
        .iter()
        .zip(&sections)
        .filter(|(_, section)| **section == Section::Description)
        .map(|(paragraph, _)| paragraph)
        .collect();
    let mut out = unnumbered(&description);
    out.extend(figure_issues(paragraphs, &sections, &description));
    out.extend(unused_signs(&description));
    out.extend(unread_signs(&description));
    out.extend(sign_names(&description));
    out.extend(structure_issues(paragraphs));
    out.extend(spacing(whole));
    out.extend(sequence_file(paragraphs));
    out.extend(citations.iter().map(|issue| {
        let id = paragraphs
            .iter()
            .find(|p| heading(&p.text) == Some(format!("청구항 {}", issue.claim).as_str()))
            .map(|p| p.id.clone());
        SubmitIssue {
            code: None,
            kind: if issue.kind == CitationKind::RangeDuplicateMultiple {
                SubmitKind::MultipleCitation
            } else {
                SubmitKind::Citation
            },
            paragraph_id: id,
            detail: citation_detail(issue),
        }
    }));
    // 통특기 매뉴얼에 같은 규칙이 있는 종류는 그 오류코드를 단다.
    for issue in &mut out {
        issue.code = issue.code.or(match issue.kind {
            SubmitKind::EmptyHeading => Some("E-248"),
            SubmitKind::DuplicateHeading => Some("E-243"),
            SubmitKind::Representative => Some("E-250"),
            _ => None,
        });
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Error,
    Warning,
}

/// 오류 = 매뉴얼 오류코드가 붙었고 「확인용」 넷이 아닌 것 · 청구항 인용 문제 · 제출파일에서 내용이 빠지거나 자리를 잃는 것.
/// 나머지는 경고.
pub fn severity(issue: &SubmitIssue) -> Severity {
    // 앱만 보는 새 규칙은 실물 최종본으로 다시 재기 전까지 경고다.
    if matches!(
        issue.kind,
        SubmitKind::MultipleCitation | SubmitKind::FigureUnlisted | SubmitKind::SignsUnread
    ) {
        return Severity::Warning;
    }
    let coded = issue
        .code
        .is_some_and(|code| !crate::kipo_rules::CONFIRM_ONLY.contains(&code));
    let blocking = matches!(
        issue.kind,
        SubmitKind::Citation
            | SubmitKind::TableWithoutTable
            | SubmitKind::TableInSection
            | SubmitKind::OpinionObject
            | SubmitKind::HeadingFolded
    );
    if coded || blocking {
        Severity::Error
    } else {
        Severity::Warning
    }
}

/// 상시 점검 한 건(편집하는 동안 화면에 켜 두는 점검).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LiveIssue {
    pub severity: Severity,
    pub code: Option<&'static str>,
    pub paragraph_id: Option<String>,
    pub detail: String,
}

impl From<SubmitIssue> for LiveIssue {
    fn from(issue: SubmitIssue) -> Self {
        Self {
            severity: severity(&issue),
            code: issue.code,
            paragraph_id: issue.paragraph_id,
            detail: issue.detail,
        }
    }
}

/// 요약 글자 한도(공백 빼고).
const ABSTRACT_LIMIT: usize = 400;
/// 아래 표제를 묶기만 하는 표제(바로 다음이 표제여도 된다) — `normalize` 한 이름.
const CONTAINERS: [&str; 6] = [
    "발명의 설명",
    "발명의 내용",
    "청구범위",
    "요약서",
    "도면",
    "선행기술문헌",
];

/// 모양 점검: 요약 길이 · 대표도 · 빈 표제 · 겹친 표제 · 청구항 끝 마침표.
fn structure_issues(paragraphs: &[EditorParagraph]) -> Vec<SubmitIssue> {
    let issue = |kind, paragraph: Option<&EditorParagraph>, detail: String| SubmitIssue {
        code: None,
        kind,
        paragraph_id: paragraph.map(|p| p.id.clone()),
        detail,
    };
    let filled = |p: &EditorParagraph| p.has_objects || !p.text.trim().is_empty();
    let mut out = Vec::new();
    // 표제마다 본문(다음 표제 앞까지의 채운 문단).
    let headings: Vec<(usize, &str)> = paragraphs
        .iter()
        .enumerate()
        .filter_map(|(at, p)| heading(&p.text).map(|name| (at, name)))
        .collect();
    let body = |at: usize| -> Vec<&EditorParagraph> {
        paragraphs[at + 1..]
            .iter()
            .take_while(|p| heading(&p.text).is_none())
            .filter(|p| filled(p))
            .collect()
    };
    let figures: std::collections::BTreeSet<&str> = headings
        .iter()
        .filter_map(|(_, name)| name.strip_prefix("도 "))
        .collect();
    let mut seen = std::collections::BTreeSet::new();
    for &(at, name) in &headings {
        let paragraph = &paragraphs[at];
        let lines = body(at);
        if !CONTAINERS.contains(&normalize(name).as_str()) && lines.is_empty() {
            out.push(issue(
                SubmitKind::EmptyHeading,
                Some(paragraph),
                format!("【{name}】"),
            ));
        }
        let numbered = name.starts_with("청구항 ") || name.starts_with("도 ");
        if numbered && !seen.insert(name) {
            out.push(issue(
                SubmitKind::DuplicateHeading,
                Some(paragraph),
                format!("【{name}】"),
            ));
        }
        if name == "요약" {
            let count: usize = lines
                .iter()
                .map(|p| p.text.chars().filter(|ch| !ch.is_whitespace()).count())
                .sum();
            if count > ABSTRACT_LIMIT {
                out.push(issue(
                    SubmitKind::AbstractLong,
                    Some(paragraph),
                    format!("{count}자(공백 빼고) — 권장 {ABSTRACT_LIMIT}자를 넘습니다(넘어도 접수는 됩니다)"),
                ));
            }
        }
        if name.starts_with("청구항 ") {
            let text: String = lines.iter().map(|p| p.text.trim()).collect();
            if !text.is_empty() && text != "삭제" && !text.ends_with('.') {
                let tail: String = text
                    .chars()
                    .rev()
                    .take(12)
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .collect();
                out.push(issue(
                    SubmitKind::ClaimEnding,
                    Some(paragraph),
                    format!("【{name}】 …{tail}"),
                ));
            }
        }
    }
    if !figures.is_empty() {
        match headings.iter().find(|(_, name)| *name == "대표도") {
            None => out.push(issue(
                SubmitKind::RepresentativeMissing,
                None,
                "【대표도】가 없습니다".into(),
            )),
            Some(&(at, _)) => {
                let text = body(at)
                    .first()
                    .map(|p| p.text.trim().to_string())
                    .unwrap_or_default();
                let named = text
                    .strip_prefix("도 ")
                    .filter(|n| !n.is_empty() && n.chars().all(|ch| ch.is_ascii_alphanumeric()));
                let detail = match named {
                    _ if text == "없음" => None,
                    Some(number) if figures.contains(number) => None,
                    Some(number) => Some(format!("「도 {number}」 — 그런 도면이 없습니다")),
                    None => Some(format!("「{text}」 — 「도 N」이 아닙니다")),
                };
                if let Some(detail) = detail {
                    out.push(issue(
                        SubmitKind::Representative,
                        Some(&paragraphs[at]),
                        detail,
                    ));
                }
            }
        }
    }
    out
}

/// 서열목록: 【서열목록】 표제 다음 문단이 「서열목록 전자파일 첨부(경로)」이고 그 파일이 ST.26 인가(파일 이름만 보인다).
fn sequence_file(paragraphs: &[EditorParagraph]) -> Vec<SubmitIssue> {
    use crate::sequence_listing::{HEADING, link_path, read_st26};
    let Some(at) = paragraphs
        .iter()
        .position(|p| p.text.trim().trim_start_matches('\u{c}') == HEADING)
    else {
        return Vec::new();
    };
    let issue = |paragraph: &EditorParagraph, detail: String| SubmitIssue {
        code: None,
        kind: SubmitKind::SequenceFile,
        paragraph_id: Some(paragraph.id.clone()),
        detail,
    };
    let Some((line, path)) = paragraphs
        .get(at + 1)
        .and_then(|p| link_path(&p.text).map(|path| (p, path)))
    else {
        return vec![issue(
            &paragraphs[at],
            "【서열목록】 아래 첨부 줄이 없습니다 — 「서열목록 넣기…」로 파일을 고르세요".into(),
        )];
    };
    let name = std::path::Path::new(path)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    match read_st26(std::path::Path::new(path)) {
        Ok(_) => Vec::new(),
        Err(error)
            if error.details.get("reason").map(String::as_str) == Some("sequence_not_st26") =>
        {
            vec![issue(
                line,
                format!("「{name}」 — ST.26(XML) 서열목록이 아닙니다"),
            )]
        }
        Err(_) => vec![issue(
            line,
            format!("「{name}」 — 파일이 없습니다(옮겼거나 지웠습니다)"),
        )],
    }
}

/// 글 사이 공백 두 칸 이상(자리 · 칸 수). 앞 들여쓰기 · 끝 공백 · 서지 줄 「(특허문헌 1)  KR…」의 괄호 뒤는 뺀다.
fn double_space_runs(chars: &[char]) -> Vec<(usize, usize)> {
    let start = chars
        .iter()
        .position(|&ch| !matches!(ch, ' ' | '\u{3000}' | '\u{c}'))
        .unwrap_or(chars.len());
    let end = chars
        .iter()
        .rposition(|&ch| ch != ' ')
        .map_or(start, |at| at + 1);
    let text: String = chars[start..].iter().collect();
    let bibliography = ["(특허문헌", "(비특허문헌"]
        .iter()
        .any(|prefix| text.starts_with(prefix))
        .then(|| chars.iter().position(|&ch| ch == ')'))
        .flatten();
    let mut runs = Vec::new();
    let mut at = start;
    while at < end {
        let run = chars[at..].iter().take_while(|&&ch| ch == ' ').count();
        if run >= 2 && bibliography != Some(at.wrapping_sub(1)) {
            runs.push((at, run));
        }
        at += run.max(1);
    }
    runs
}

/// 「한 칸으로 모두 고치기」: 공백 두 칸 이상이 있는 문단 → 한 칸으로 줄인 글(점검과 같은 규칙 · 그림 · 표 문단은 뺀다).
pub fn double_space_fixes(paragraphs: &[EditorParagraph]) -> Vec<(String, String)> {
    paragraphs
        .iter()
        .filter(|p| !p.has_objects)
        .filter_map(|paragraph| {
            let chars: Vec<char> = paragraph.text.chars().collect();
            let runs = double_space_runs(&chars);
            if runs.is_empty() {
                return None;
            }
            let mut drop = vec![false; chars.len()];
            for (at, run) in runs {
                drop[at + 1..at + run].iter_mut().for_each(|d| *d = true);
            }
            let text = chars
                .iter()
                .zip(drop)
                .filter(|(_, d)| !d)
                .map(|(&ch, _)| ch)
                .collect();
            Some((paragraph.id.clone(), text))
        })
        .collect()
}

/// 띄어쓰기: 문단마다 규칙별 한 줄(첫 자리 앞뒤 글 · 공백은 「␣」). 앞 들여쓰기 공백은 보지 않는다.
/// 서지 줄 「(특허문헌 1)  KR…」의 괄호 뒤 두 칸은 실물 꼴이라 뺀다.
fn spacing(paragraphs: &[EditorParagraph]) -> Vec<SubmitIssue> {
    let mut out = Vec::new();
    for paragraph in paragraphs.iter().filter(|p| !p.has_objects) {
        let chars: Vec<char> = paragraph.text.chars().collect();
        let start = chars
            .iter()
            .position(|&ch| !matches!(ch, ' ' | '\u{3000}' | '\u{c}'))
            .unwrap_or(chars.len());
        let mut found: [(&str, Vec<usize>); 4] = [
            (
                "공백 두 칸",
                double_space_runs(&chars)
                    .into_iter()
                    .map(|(at, _)| at)
                    .collect(),
            ),
            ("문장부호 앞 공백", Vec::new()),
            ("문단 끝 공백", Vec::new()),
            ("전각 공백", Vec::new()),
        ];
        let end = chars
            .iter()
            .rposition(|&ch| ch != ' ')
            .map_or(start, |at| at + 1);
        let mut at = start;
        while at < end {
            if chars[at] == ' ' {
                let run = chars[at..].iter().take_while(|&&ch| ch == ' ').count();
                let after = chars.get(at + run).copied();
                // 「있다 .」 · 「A ,B」 — 소수 「 .5」 · 확장자 「 .XML」 · 줄임표 「 ..」는 뺀다.
                let next = chars.get(at + run + 1).copied();
                if matches!(after, Some('.' | ','))
                    && !(after == Some('.')
                        && next.is_some_and(|ch| ch.is_alphanumeric() || ch == '.'))
                {
                    found[1].1.push(at);
                }
                at += run;
                continue;
            }
            if chars[at] == '\u{3000}' {
                found[3].1.push(at);
            }
            at += 1;
        }
        // 「있다. 」처럼 문장부호 뒤 끝 공백은 통특기가 늘 쓰는 꼴(실물 최종본 4,905곳)이라 글자 뒤만 건다.
        if end < chars.len() && end > start && chars[end - 1].is_alphanumeric() {
            found[2].1.push(end);
        }
        for (label, places) in found {
            let Some(&first) = places.first() else {
                continue;
            };
            let context: String = chars[first.saturating_sub(8)..(first + 10).min(chars.len())]
                .iter()
                .map(|&ch| match ch {
                    ' ' => '␣',
                    '\u{3000}' => '□',
                    ch => ch,
                })
                .collect();
            let more = if places.len() > 1 {
                format!(" 외 {}곳", places.len() - 1)
            } else {
                String::new()
            };
            out.push(SubmitIssue {
                code: None,
                kind: SubmitKind::Spacing,
                paragraph_id: Some(paragraph.id.clone()),
                detail: format!("{label}: 「{context}」{more}"),
            });
        }
    }
    out
}

fn citation_detail(issue: &CitationIssue) -> String {
    let cited = issue
        .cited
        .iter()
        .map(|n| format!("제{n}항"))
        .collect::<Vec<_>>()
        .join(", ");
    let what = match issue.kind {
        CitationKind::MisReference => "자기 항 · 뒤 항 · 없는 항을 인용",
        CitationKind::Removed => "지운 · 없는 청구항을 인용",
        CitationKind::DuplicateMultiple => "다중 인용 항을 다시 다중 인용(중복 다중참조)",
        CitationKind::NoAlternative => "「내지」 범위 뒤에 「어느」가 없습니다(택일어 미사용)",
        CitationKind::RangeMisReference => "범위 안에 자기 항 · 뒤 항 · 없는 항",
        CitationKind::AndCitation => "「및 · 과 · 와」로 묶어 인용(택일적이 아닙니다)",
        CitationKind::RangeNoAlternative => "범위 인용 뒤에 「어느」가 없습니다",
        CitationKind::RangeDuplicateMultiple => {
            "다중 인용 항을 다시 다중 인용하는지 보세요(중복 다중참조 · 점검 페이지는 못 잡는 꼴)"
        }
    };
    format!("청구항 {}: {what}({cited})", issue.claim)
}

/// 빈 식별번호: 상세설명의 본문 단락(표제 · 빈 문단 · 【발명의 명칭】 글 · 표 · 그림 문단 · 새 문단 「+」 말고) 가운데 번호가 없는 것.
/// 번호가 하나도 없으면 걸지 않는다(HLT 는 번호 없이 내도 된다 · 제출파일이 차례로 매긴다).
fn unnumbered(description: &[&EditorParagraph]) -> Vec<SubmitIssue> {
    let numbered = |p: &EditorParagraph| {
        p.number.as_deref().is_some_and(|n| !n.is_empty()) || p.wipo_id.is_some_and(|id| id > 0)
    };
    if !description.iter().any(|p| numbered(p)) {
        return Vec::new();
    }
    // 번호 값(최종본 번호 · 문단번호의 wipo_id) — 앞뒤 번호가 건너뛰면(0067 → 0069) 그 사이 문단은 번호를 가졌다
    // (실물: 표 글 문단 — 표 번호는 끝 줄에 있어 문단에 안 붙는다).
    let value = |p: &EditorParagraph| {
        p.number
            .as_deref()
            .and_then(|n| n.parse::<u32>().ok())
            .or(p.wipo_id.filter(|id| *id > 0))
    };
    let values: Vec<Option<u32>> = description.iter().map(|p| value(p)).collect();
    let gap = |at: usize| {
        let before = values[..at].iter().rev().find_map(|v| *v);
        let after = values[at + 1..].iter().find_map(|v| *v);
        matches!((before, after), (Some(a), Some(b)) if b > a.saturating_add(1))
    };
    let mut out = Vec::new();
    let (mut in_title, mut in_citations, mut in_sequence) = (false, false, false);
    for (at, p) in description.iter().enumerate() {
        if let Some(name) = heading(&p.text) {
            in_title = normalize(name) == "발명의 명칭";
            // 【특허문헌】 · 【비특허문헌】 목록은 첫 줄만 번호를 받는다(실물 제출본 그대로).
            in_citations = matches!(name, "특허문헌" | "비특허문헌");
            // 【서열목록】 첨부 줄은 통특기도 번호를 매기지 않는다(제출 XML 에서만 번호를 받는다).
            in_sequence = name == "서열목록";
            continue;
        }
        if in_title
            || in_citations
            || in_sequence
            || gap(at)
            || p.text.trim().is_empty()
            || p.has_objects
            || p.number.as_deref() == Some("+")
            || numbered(p)
        {
            continue;
        }
        out.push(SubmitIssue {
            code: None,
            kind: SubmitKind::Unnumbered,
            paragraph_id: Some(p.id.clone()),
            detail: format!("식별번호 없음: {}", preview(&p.text)),
        });
    }
    out
}

fn preview(text: &str) -> String {
    let text = text.trim();
    let short: String = text.chars().take(30).collect();
    if short.len() < text.len() {
        format!("{short}…")
    } else {
        short
    }
}

/// 도면: 【도면】 절의 【도 N】 ↔ 상세설명의 「도 N」(목록 · 범위 포함). 【도면】 절이 없으면 건너뛴다.
fn figure_issues(
    paragraphs: &[EditorParagraph],
    sections: &[Section],
    description: &[&EditorParagraph],
) -> Vec<SubmitIssue> {
    let drawn: Vec<(String, &EditorParagraph)> = paragraphs
        .iter()
        .zip(sections)
        .filter(|(_, section)| **section == Section::Drawings)
        .filter_map(|(p, _)| {
            let name = heading(&p.text)?.strip_prefix("도 ")?;
            Some((name.trim().to_lowercase(), p))
        })
        .collect();
    if !sections.contains(&Section::Drawings) {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut mentioned: Vec<String> = Vec::new();
    // 「도 3」은 【도 3a】 · 【도 3b】 … 묶음을, 「도 3a」는 한 장 【도 3】의 a 칸을 말한다(실물 둘 다).
    let sub = |long: &str, short: &str| {
        long.strip_prefix(short)
            .is_some_and(|rest| !rest.is_empty() && rest.chars().all(|ch| ch.is_ascii_lowercase()))
    };
    let covers =
        |mention: &str, drawn: &str| mention == drawn || sub(drawn, mention) || sub(mention, drawn);
    for p in description {
        if heading(&p.text).is_some() {
            continue;
        }
        for name in figure_mentions(&p.text) {
            if !drawn.iter().any(|(drawn, _)| covers(&name, drawn))
                && !out.iter().any(|issue: &SubmitIssue| {
                    issue.detail
                        == format!("「도 {name}」을 말하는데 【도 {name}】 도면이 없습니다")
                })
            {
                out.push(SubmitIssue {
                    code: None,
                    kind: SubmitKind::FigureMissing,
                    paragraph_id: Some(p.id.clone()),
                    detail: format!("「도 {name}」을 말하는데 【도 {name}】 도면이 없습니다"),
                });
            }
            mentioned.push(name);
        }
    }
    for (name, p) in &drawn {
        if !mentioned.iter().any(|mention| covers(mention, name)) {
            out.push(SubmitIssue {
                code: None,
                kind: SubmitKind::FigureUnmentioned,
                paragraph_id: Some(p.id.clone()),
                detail: format!("【도 {name}】을 본문에서 한 번도 말하지 않습니다"),
            });
        }
    }
    // 본문은 말하는데 【도면의 간단한 설명】에는 없는 도면. 어디에도 없는 것은 위에서 걸렸고, 빈 절은 빈 표제로 걸린다.
    let Some((at, brief)) = section_of(description, "도면의 간단한 설명") else {
        return out;
    };
    if brief.iter().all(|p| p.text.trim().is_empty()) {
        return out;
    }
    let listed: Vec<String> = brief.iter().flat_map(|p| listed_figures(&p.text)).collect();
    let mut missing: Vec<&String> = Vec::new();
    for (name, _) in &drawn {
        if mentioned.iter().any(|mention| covers(mention, name))
            && !listed.iter().any(|known| covers(known, name))
            && !missing.contains(&name)
        {
            missing.push(name);
        }
    }
    let unlisted = |detail: String| SubmitIssue {
        code: None,
        kind: SubmitKind::FigureUnlisted,
        paragraph_id: Some(at.id.clone()),
        detail,
    };
    if listed.is_empty() && !missing.is_empty() {
        out.push(unlisted(
            "【도면의 간단한 설명】에서 「도 N」을 하나도 읽지 못했습니다".into(),
        ));
    } else {
        out.extend(missing.into_iter().map(|name| {
            unlisted(format!(
                "【도 {name}】 — 【도면의 간단한 설명】에 없습니다(본문에는 나옵니다)"
            ))
        }));
    }
    out
}

/// 상세설명 안 `name` 절: (표제 문단, 다음 표제 앞까지의 문단). 절 안의 【표 N】 · 【수학식 N】 등은 절을 끝내지 않는다.
fn section_of<'a>(
    description: &[&'a EditorParagraph],
    name: &str,
) -> Option<(&'a EditorParagraph, Vec<&'a EditorParagraph>)> {
    let at = description
        .iter()
        .position(|p| heading(&p.text).is_some_and(|known| normalize(known) == name))?;
    let inside = |p: &EditorParagraph| {
        heading(&p.text).is_none_or(|name| {
            ["표 ", "수학식 ", "화학식 ", "반응식 "]
                .iter()
                .any(|kind| name.starts_with(kind))
        })
    };
    let body = description[at + 1..]
        .iter()
        .take_while(|p| inside(p))
        .copied()
        .collect();
    Some((description[at], body))
}

/// 【도면의 간단한 설명】 한 줄이 말하는 도면 — 본문보다 넓게 읽는다(「도 1-3」 · 「도 1부터 도 3까지」 · 「도 1, 2, 및 3」 ·
/// 「도 1a~c」 · 「도면 1」 · 「제1도」): 못 읽은 꼴을 빠진 도면이라 하지 않게.
fn listed_figures(text: &str) -> Vec<String> {
    let mut text = text.replace("도면", "도").replace("부터", "~");
    if text.contains("까지") {
        text = text.replace("에서 도", "~ 도");
    }
    for word in ["내지", "-", "–", "—", "∼", "～"] {
        text = text.replace(word, "~");
    }
    for word in ["및/또는", "및", "또는", "/"] {
        text = text.replace(word, ",");
    }
    let text = spelled_figures(&text);
    let mut out = figure_mentions(&text);
    for (at, _) in text.match_indices('제') {
        let rest = text[at + '제'.len_utf8()..].trim_start();
        let name: String = rest
            .chars()
            .take_while(char::is_ascii_alphanumeric)
            .collect();
        if name.starts_with(|ch: char| ch.is_ascii_digit())
            && rest[name.len()..].trim_start().starts_with('도')
        {
            out.push(name.to_lowercase());
        }
    }
    out
}

/// 겹친 쉼표는 하나로 · 앞 번호를 줄여 쓴 글자(「1a, b」 · 「1a~c」)는 번호를 붙여(「1a, 1b」).
fn spelled_figures(text: &str) -> String {
    let mut out = String::new();
    let mut number = String::new();
    let mut comma = false;
    let mut rest = text;
    while let Some(ch) = rest.chars().next() {
        let token: String = rest
            .chars()
            .take_while(char::is_ascii_alphanumeric)
            .collect();
        if token.is_empty() {
            if !(ch == ',' && comma) {
                out.push(ch);
            }
            if !ch.is_whitespace() {
                comma = ch == ',';
            }
            if !ch.is_whitespace() && !matches!(ch, ',' | '~') {
                number.clear();
            }
            rest = &rest[ch.len_utf8()..];
            continue;
        }
        let digits: String = token.chars().take_while(char::is_ascii_digit).collect();
        if digits.is_empty() && token.len() == 1 {
            out.push_str(&number);
        } else if !digits.is_empty() && token.len() == digits.len() + 1 {
            number = digits;
        } else {
            number.clear();
        }
        out.push_str(&token);
        comma = false;
        rest = &rest[token.len()..];
    }
    out
}

/// 「도 N」 언급(앞이 한글이 아닌 「도」 · 소문자) — 뒤따르는 목록 · 범위도: 「도 3a 및 3b」 · 「도 3 내지 5」 · 「도 1~3」 · 「도 2와 도 4」.
fn figure_mentions(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let token = |at: usize| -> (String, usize) {
        let name: String = chars[at.min(chars.len())..]
            .iter()
            .take_while(|ch| ch.is_ascii_alphanumeric())
            .collect();
        let len = name.chars().count();
        (name.to_lowercase(), at + len)
    };
    let skip_spaces = |mut at: usize| {
        while chars.get(at).is_some_and(|ch| ch.is_whitespace()) {
            at += 1;
        }
        at
    };
    let starts = |at: usize, word: &str| {
        word.chars()
            .enumerate()
            .all(|(k, ch)| chars.get(at + k) == Some(&ch))
    };
    let mut out = Vec::new();
    let mut at = 0;
    while at < chars.len() {
        if chars[at] != '도' || at.checked_sub(1).is_some_and(|prev| is_hangul(chars[prev])) {
            at += 1;
            continue;
        }
        let (first, mut end) = token(skip_spaces(at + 1));
        if !first.starts_with(|ch: char| ch.is_ascii_digit()) {
            at += 1;
            continue;
        }
        out.push(first.clone());
        let mut last = first;
        // 목록 · 범위: 구분 말 + (「도」) + 번호.
        loop {
            let next = skip_spaces(end);
            let (range, sep_len) = if starts(next, "내지") {
                (true, 2)
            } else if matches!(chars.get(next), Some('~')) {
                (true, 1)
            } else if matches!(chars.get(next), Some(',' | '·' | '및' | '와' | '과')) {
                (false, 1)
            } else if starts(next, "또는") {
                (false, 2)
            } else {
                break;
            };
            let mut after = skip_spaces(next + sep_len);
            if chars.get(after) == Some(&'도') {
                after = skip_spaces(after + 1);
            }
            let (name, name_end) = token(after);
            if !name.starts_with(|ch: char| ch.is_ascii_digit()) {
                break;
            }
            if range {
                out.extend(expand(&last, &name));
            }
            out.push(name.clone());
            last = name;
            end = name_end;
        }
        at = end.max(at + 1);
    }
    out
}

/// 범위 사이 이름들(양 끝 말고): 「3 내지 5」 → 4 · 「3a 내지 3c」 → 3b · 번호가 다른 「1a 내지 3b」 → 1 · 2 · 3(글자 없이 —
/// 그 번호의 낱낱을 다 말한다). 모르는 꼴이면 없음.
fn expand(from: &str, to: &str) -> Vec<String> {
    if let (Ok(a), Ok(b)) = (from.parse::<u32>(), to.parse::<u32>()) {
        return (a + 1..b).take(200).map(|n| n.to_string()).collect();
    }
    let split = |s: &str| {
        let digits: String = s.chars().take_while(char::is_ascii_digit).collect();
        let rest: String = s.chars().skip(digits.len()).collect();
        (digits, rest)
    };
    let ((da, ra), (db, rb)) = (split(from), split(to));
    let (ra, rb): (Vec<char>, Vec<char>) = (ra.chars().collect(), rb.chars().collect());
    match (ra.as_slice(), rb.as_slice()) {
        (&[a], &[b]) if da == db && a.is_ascii_lowercase() && a < b => (a as u8 + 1..b as u8)
            .map(|c| format!("{da}{}", c as char))
            .collect(),
        _ => match (da.parse::<u32>(), db.parse::<u32>()) {
            (Ok(a), Ok(b)) if a < b => (a..=b).take(200).map(|n| n.to_string()).collect(),
            _ => Vec::new(),
        },
    }
}

fn is_hangul(ch: char) -> bool {
    ('가'..='힣').contains(&ch)
}

/// 【부호의 설명】 아래 「10: 몸체」 꼴의 부호 가운데 상세설명의 다른 본문에 안 나오는 것.
fn unused_signs(description: &[&EditorParagraph]) -> Vec<SubmitIssue> {
    let mut signs: Vec<(String, &EditorParagraph)> = Vec::new();
    let mut body: Vec<&str> = Vec::new();
    let mut in_signs = false;
    for p in description {
        if let Some(name) = heading(&p.text) {
            in_signs = name == "부호의 설명";
            continue;
        }
        if in_signs {
            for sign in sign_labels(&p.text) {
                if !signs.iter().any(|(known, _)| *known == sign) {
                    signs.push((sign, p));
                }
            }
        } else {
            body.push(&p.text);
        }
    }
    signs
        .into_iter()
        .filter(|(sign, _)| !body.iter().any(|text| contains_sign(text, sign)))
        .map(|(sign, p)| SubmitIssue {
            code: None,
            kind: SubmitKind::SignUnused,
            paragraph_id: Some(p.id.clone()),
            detail: format!("부호 {sign}: 본문에 한 번도 나오지 않습니다"),
        })
        .collect()
}

/// 【부호의 설명】에 글은 있는데 「10: 이름」 꼴이 하나도 없다 — 부호 점검이 말없이 비지 않게 알린다.
/// 표 · 그림으로 적은 목록은 여기서 말하지 않는다(그 절의 표는 따로 걸린다) · 「해당 없음」도.
fn unread_signs(description: &[&EditorParagraph]) -> Option<SubmitIssue> {
    let (at, list) = section_of(description, "부호의 설명")?;
    if at.has_objects
        || list
            .iter()
            .any(|p| p.has_objects || p.text.contains('\u{12}') || !sign_labels(&p.text).is_empty())
    {
        return None;
    }
    let text: String = list
        .iter()
        .flat_map(|p| p.text.chars())
        .filter(|ch| ch.is_alphanumeric())
        .collect();
    if text.is_empty()
        || ["없음", "없다", "없습니다", "생략", "생략한다"]
            .iter()
            .any(|word| text.ends_with(word))
    {
        return None;
    }
    Some(SubmitIssue {
        code: None,
        kind: SubmitKind::SignsUnread,
        paragraph_id: Some(at.id.clone()),
        detail: "【부호의 설명】에서 「10: 이름」 꼴을 하나도 읽지 못해 부호를 점검하지 못했습니다"
            .into(),
    })
}

/// 이름 · 처음 나온 문단 · 쓰인 수.
type NameUse<'a> = (String, &'a EditorParagraph, usize);

/// 부호 목록 한 줄: 부호 · 본문 이름들(쓰인 수) · 【부호의 설명】 이름 · 본문에 쓰인 수 · 처음 나온 문단.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SignRow {
    pub sign: String,
    pub names: Vec<(String, usize)>,
    pub listed: Option<String>,
    pub count: usize,
    pub first: Option<String>,
}

/// 부호 목록(상세설명 「이름(부호)」 · 【부호의 설명】) — 부호 숫자 차례(10 · 10a · 12 · 100).
pub fn sign_table(paragraphs: &[EditorParagraph]) -> Vec<SignRow> {
    let paragraphs = &split_table_tails(paragraphs);
    let sections = sections(paragraphs);
    let mut body: Vec<(String, Vec<NameUse>)> = Vec::new();
    let mut listed: Vec<(String, Vec<NameUse>)> = Vec::new();
    let mut in_signs = false;
    for (p, section) in paragraphs.iter().zip(&sections) {
        if *section != Section::Description {
            continue;
        }
        if let Some(name) = heading(&p.text) {
            in_signs = name == "부호의 설명";
            continue;
        }
        if in_signs {
            for (sign, name) in sign_list(&p.text) {
                record(&mut listed, &sign, &name, p);
            }
        } else {
            for (sign, name) in named_signs(&p.text) {
                record(&mut body, &sign, &name, p);
            }
        }
    }
    let mut signs: Vec<&String> = body.iter().chain(&listed).map(|(sign, _)| sign).collect();
    signs.sort_by_key(|sign| {
        let digits: String = sign.chars().take_while(char::is_ascii_digit).collect();
        (digits.parse::<u64>().unwrap_or(u64::MAX), sign.to_string())
    });
    signs.dedup();
    signs
        .into_iter()
        .map(|sign| {
            let uses = body
                .iter()
                .find(|(known, _)| known == sign)
                .map(|(_, uses)| uses.as_slice())
                .unwrap_or(&[]);
            let list = listed
                .iter()
                .find(|(known, _)| known == sign)
                .and_then(|(_, uses)| uses.first());
            let first = uses
                .iter()
                .map(|(_, p, _)| *p)
                .chain(list.map(|(_, p, _)| *p))
                .min_by_key(|p| {
                    paragraphs
                        .iter()
                        .position(|q| q.id == p.id)
                        .unwrap_or(usize::MAX)
                });
            SignRow {
                sign: sign.clone(),
                names: uses
                    .iter()
                    .map(|(name, _, count)| (name.clone(), *count))
                    .collect(),
                listed: list.map(|(name, _, _)| name.clone()),
                count: uses.iter().map(|(_, _, count)| count).sum(),
                first: first.map(|p| p.id.clone()),
            }
        })
        .collect()
}

/// 부호별 이름 쓰임에 하나 더한다(처음이면 그 문단을 적는다).
fn record<'a>(
    into: &mut Vec<(String, Vec<NameUse<'a>>)>,
    sign: &str,
    name: &str,
    p: &'a EditorParagraph,
) {
    let at = match into.iter().position(|(known, _)| known == sign) {
        Some(at) => at,
        None => {
            into.push((sign.to_string(), Vec::new()));
            into.len() - 1
        }
    };
    let names = &mut into[at].1;
    match names.iter_mut().find(|(known, _, _)| known == name) {
        Some(entry) => entry.2 += 1,
        None => names.push((name.to_string(), p, 1)),
    }
}

/// 부호 일관성: 부호마다 본문 「이름(부호)」 · 【부호의 설명】 「부호: 이름」을 모아, 한쪽이 다른 쪽을 품지 않는
/// 이름이 둘 이상이면(「몸체」 · 「본체」) 건다 — 「상부 몸체」 ⊃ 「몸체」 는 줄여 부른 것.
fn sign_names(description: &[&EditorParagraph]) -> Vec<SubmitIssue> {
    // 부호 → (이름, 처음 나온 문단, 쓰인 수) — 처음 나온 차례.
    let mut seen: Vec<(String, Vec<NameUse>)> = Vec::new();
    // 같은 이름 · 다른 부호 쪽은 꾸밈말까지 든 이름으로 센다(「사용자 단말」 · 「관리자 단말」이 한 「단말」로 뭉치지 않게).
    let mut full: Vec<(String, Vec<NameUse>)> = Vec::new();
    let mut in_signs = false;
    for p in description {
        if let Some(name) = heading(&p.text) {
            in_signs = name == "부호의 설명";
            continue;
        }
        if in_signs {
            for (sign, name) in sign_list(&p.text) {
                record(&mut seen, &sign, &name, p);
                record(&mut full, &sign, &name, p);
            }
        } else {
            for (sign, name) in named_signs(&p.text) {
                // 같은 부호 · 다른 이름은 꾸밈말을 뗀 낱말로 견준다(차례말 「제1」은 남긴다).
                let bare = match name.split_once(' ') {
                    Some((first, rest)) if !first.starts_with('제') => rest,
                    _ => name.as_str(),
                };
                record(&mut seen, &sign, bare, p);
                record(&mut full, &sign, &name, p);
            }
        }
    }
    // 띄어쓰기 · 끝 조사 하나(「모듈의(25)」 — 실물)를 떼고 견준다.
    let compact = |name: &str| {
        let name: String = name.split_whitespace().collect();
        match name.char_indices().last() {
            Some((at, ch)) if name.chars().count() >= 3 && "의가이을를은는와과에".contains(ch) => {
                name[..at].to_string()
            }
            _ => name,
        }
    };
    let mut out = Vec::new();
    // 같은 이름 · 다른 부호: 이름(띄어쓰기 · 끝 조사 뗌) → (부호, 쓰인 수, 처음 문단). 「10」 · 「10a」 · 「10'」는 한 요소.
    // (견줄 이름, 보일 이름, [(부호, 쓰인 수, 처음 문단)])
    type ByName<'a> = (String, String, Vec<(String, usize, &'a EditorParagraph)>);
    let mut by_name: Vec<ByName> = Vec::new();
    for (sign, names) in &full {
        for (name, p, count) in names {
            let key = compact(name);
            let at = match by_name.iter().position(|(known, _, _)| *known == key) {
                Some(at) => at,
                None => {
                    by_name.push((key, name.clone(), Vec::new()));
                    by_name.len() - 1
                }
            };
            by_name[at].2.push((sign.clone(), *count, p));
        }
    }
    let root = |sign: &str| {
        sign.trim_end_matches(|ch: char| ch.is_ascii_lowercase() || ch == '\'')
            .to_string()
    };
    // 실물: 이름은 괄호 앞 한 낱말이라 「사용자 단말(100)」 · 「관리자 단말(400)」이 둘 다 「단말」 — 그런 쓰임은 수가 고르다.
    // 잘못 쓴 부호는 한 부호가 거의 다(4번 넘게)이고 다른 부호가 한두 번이다(「판매희망자」 10 × 158 · 20 × 1).
    for (_, name, mut signs) in by_name {
        if name.ends_with('다') {
            continue; // 「판단한다(300)」 — 이름이 아니라 풀이말
        }
        // 한 요소(「10」 · 「10a」)는 수를 합친다.
        let mut totals: Vec<(String, usize)> = Vec::new();
        for (sign, count, _) in &signs {
            let key = root(sign);
            match totals.iter_mut().find(|(known, _)| *known == key) {
                Some(entry) => entry.1 += count,
                None => totals.push((key, *count)),
            }
        }
        totals.sort_by_key(|entry| std::cmp::Reverse(entry.1));
        let Some(((main, most), rest)) = totals
            .split_first()
            .map(|(head, rest)| (head.clone(), rest))
        else {
            continue;
        };
        let odd: Vec<&String> = rest
            .iter()
            .filter(|(_, count)| *count <= 2)
            // 실시예마다 백 단위로 매긴 같은 요소(「111」 · 「211」 · 「411」)는 넘긴다.
            .filter(|(sign, _)| !embodiment(&main, sign))
            .map(|(sign, _)| sign)
            .collect();
        if most < 4 || odd.is_empty() {
            continue;
        }
        signs.retain(|(sign, _, _)| root(sign) == main || odd.contains(&&root(sign)));
        // 같은 부호를 여러 꼴(「구매희망자」 · 「구매희망자가」)로 쓴 수는 합친다.
        let mut merged: Vec<(String, usize, &EditorParagraph)> = Vec::new();
        for (sign, count, p) in signs {
            match merged.iter_mut().find(|(known, _, _)| *known == sign) {
                Some(entry) => entry.1 += count,
                None => merged.push((sign, count, p)),
            }
        }
        let mut signs = merged;
        signs.sort_by_key(|entry| std::cmp::Reverse(entry.1));
        let rare = signs.last().map(|(_, _, p)| p.id.clone());
        let list = signs
            .iter()
            .map(|(sign, count, _)| format!("{sign}({count})"))
            .collect::<Vec<_>>()
            .join(" · ");
        out.push(SubmitIssue {
            code: None,
            kind: SubmitKind::SignShared,
            paragraph_id: rare,
            detail: format!("「{name}」: 부호 {list}"),
        });
    }
    for (sign, mut names) in seen {
        // 다른 이름을 품는 이름만 남긴다(「상부 몸체」가 「몸체」를 품는다).
        // 차례말만 다른 이름(「제1 단말」 · 「제2 단말」)은 맨 이름(「단말」)도 쓰였으면 그 낱낱이다(실물).
        let base = |name: &str| {
            let name = compact(name);
            name.strip_prefix('제')
                .map(|rest| {
                    rest.trim_start_matches(|ch: char| ch.is_ascii_digit())
                        .to_string()
                })
                .filter(|rest| rest.len() < name.len() - '제'.len_utf8())
                .unwrap_or(name)
        };
        let has = |name: &str| names.iter().any(|(known, _, _)| compact(known) == name);
        let clash = names.iter().any(|(a, _, _)| {
            names.iter().any(|(b, _, _)| {
                let (ca, cb) = (compact(a), compact(b));
                let instances = base(a) == base(b) && has(&base(a));
                !ca.contains(&cb) && !cb.contains(&ca) && !instances
            })
        });
        if !clash {
            continue;
        }
        names.sort_by_key(|entry| std::cmp::Reverse(entry.2));
        let rare = names.last().map(|(_, p, _)| p.id.clone());
        let list = names
            .iter()
            .map(|(name, _, count)| format!("{name}({count})"))
            .collect::<Vec<_>>()
            .join(" · ");
        out.push(SubmitIssue {
            code: None,
            kind: SubmitKind::SignNames,
            paragraph_id: rare,
            detail: format!("부호 {sign}: {list}"),
        });
    }
    out
}

/// 부호 꼴: 숫자 1~4자리 + 소문자 · 「'」(「10」 · 「10a」 · 「10'」). 단계 「S110」 · 다섯 자리 이상 · 묶음 「10, 20」은 아니다.
/// 실시예 번호 매김: 끝 두 자리가 같고 앞자리만 다르다(「111」 · 「211」 · 「104」 · 「1304」 · 「32」 · 「432」).
fn embodiment(a: &str, b: &str) -> bool {
    a != b
        && a.len() >= 2
        && b.len() >= 2
        && a.len().max(b.len()) >= 3
        && a[a.len() - 2..] == b[b.len() - 2..]
}

fn is_sign(text: &str) -> bool {
    let digits = text.chars().take_while(char::is_ascii_digit).count();
    (1..=4).contains(&digits)
        && text
            .chars()
            .skip(digits)
            .all(|ch| ch.is_ascii_lowercase() || ch == '\'')
}

/// 본문의 「이름(부호)」: 괄호 바로 앞 낱말(한글이 든 것) · 앞이 「제1」 같은 차례말이면 함께.
fn named_signs(text: &str) -> Vec<(String, String)> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    for (open, _) in chars.iter().enumerate().filter(|(_, ch)| **ch == '(') {
        let Some(close) = chars[open..].iter().position(|ch| *ch == ')') else {
            continue;
        };
        let inner: String = chars[open + 1..open + close].iter().collect();
        if !is_sign(inner.trim()) {
            continue;
        }
        let word_end = open;
        let mut start = word_end;
        while start > 0 && (is_hangul(chars[start - 1]) || chars[start - 1].is_ascii_alphanumeric())
        {
            start -= 1;
        }
        let word: String = chars[start..word_end].iter().collect();
        // 식 · 표 · 실시예 번호는 부호가 아니다(「식(1)」 · 「화학식(2)」 · 「실시예(3)」).
        if !word.chars().any(is_hangul)
            || word.ends_with('식')
            || word.ends_with("단계")
            || matches!(
                word.as_str(),
                "표" | "도" | "실시예" | "비교예" | "제조예" | "예"
            )
        {
            continue;
        }
        // 차례말: 「제1 몸체」 · 「제 2 몸체」.
        let mut before = start;
        while before > 0 && chars[before - 1] == ' ' {
            before -= 1;
        }
        let mut ord_start = before;
        while ord_start > 0
            && (chars[ord_start - 1].is_ascii_digit()
                || chars[ord_start - 1] == ' '
                || chars[ord_start - 1] == '제')
        {
            ord_start -= 1;
            if chars[ord_start] == '제' {
                break;
            }
        }
        let ordinal: String = chars[ord_start..before]
            .iter()
            .filter(|ch| **ch != ' ')
            .collect();
        let name = if ordinal.starts_with('제')
            && ordinal.len() > '제'.len_utf8()
            && ordinal.chars().skip(1).all(|ch| ch.is_ascii_digit())
            && !ord_start
                .checked_sub(1)
                .is_some_and(|prev| is_hangul(chars[prev]))
        {
            format!("{ordinal} {word}")
        } else {
            // 꾸밈말 한 낱말(「사용자 단말」 · 「회원 관리부」) — 조사 · 풀이말 꼴 · 「상기」 같은 가리킴말이면 안 붙인다.
            let mut q_start = before;
            while q_start > 0
                && (is_hangul(chars[q_start - 1]) || chars[q_start - 1].is_ascii_alphanumeric())
            {
                q_start -= 1;
            }
            let qualifier: String = chars[q_start..before].iter().collect();
            let plain = qualifier.chars().count() >= 2
                && qualifier.chars().any(is_hangul)
                && !qualifier.chars().last().is_some_and(|ch| {
                    "의은는이가을를에와과로도만서및된한할될인던며고".contains(ch)
                })
                && !matches!(
                    qualifier.as_str(),
                    "상기"
                        | "해당"
                        | "전술"
                        | "상술"
                        | "하나"
                        | "복수"
                        | "각각"
                        | "다른"
                        | "또한"
                        | "그리고"
                        | "또는"
                );
            if plain && before < start {
                format!("{qualifier} {word}")
            } else {
                word
            }
        };
        out.push((inner.trim().to_string(), name));
    }
    out
}

/// 【부호의 설명】 「10: 몸체 20 : 덮개」 → (10, 몸체) · (20, 덮개) — 이름은 다음 부호 앞 · 쉼표 · 탭까지.
fn sign_list(text: &str) -> Vec<(String, String)> {
    let chars: Vec<char> = text.chars().collect();
    let mut found: Vec<(usize, usize, String)> = Vec::new(); // (부호 시작, 콜론, 부호)
    for (at, ch) in chars.iter().enumerate() {
        if !matches!(ch, ':' | '：') {
            continue;
        }
        let mut end = at;
        while end > 0 && chars[end - 1].is_whitespace() {
            end -= 1;
        }
        let mut start = end;
        while start > 0 && (chars[start - 1].is_ascii_alphanumeric() || chars[start - 1] == '\'') {
            start -= 1;
        }
        let sign: String = chars[start..end].iter().collect();
        if sign.starts_with(|c: char| c.is_ascii_digit()) {
            found.push((start, at, sign));
        }
    }
    found
        .iter()
        .enumerate()
        .filter_map(|(k, (_, colon, sign))| {
            let stop = found.get(k + 1).map_or(chars.len(), |next| next.0);
            let name: String = chars[colon + 1..stop]
                .iter()
                .collect::<String>()
                .split(['\t', ',', ';', '，', '('])
                .next()
                .unwrap_or_default()
                .trim()
                .to_string();
            (!name.is_empty() && is_sign(sign)).then(|| (sign.clone(), name))
        })
        .collect()
}

/// 「10: 몸체 20 : 덮개 30a: …」 → 10 · 20 · 30a(콜론 앞 번호 · 앞이 숫자 · 영문이 아닌 것).
fn sign_labels(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    for (at, ch) in chars.iter().enumerate() {
        if !matches!(ch, ':' | '：') {
            continue;
        }
        let mut end = at;
        while end > 0 && chars[end - 1].is_whitespace() {
            end -= 1;
        }
        let mut start = end;
        while start > 0 && (chars[start - 1].is_ascii_alphanumeric() || chars[start - 1] == '\'') {
            start -= 1;
        }
        let sign: String = chars[start..end].iter().collect();
        if sign.starts_with(|c: char| c.is_ascii_digit()) {
            out.push(sign);
        }
    }
    out
}

/// 글에 부호가 따로 나오는가(앞뒤가 숫자 · 영문 · 「'」가 아니다 — 「100」 · 「10a」 안의 「10」은 아니다).
fn contains_sign(text: &str, sign: &str) -> bool {
    let boundary =
        |ch: Option<char>| !ch.is_some_and(|ch| ch.is_ascii_alphanumeric() || ch == '\'');
    text.match_indices(sign).any(|(at, _)| {
        boundary(text[..at].chars().next_back()) && boundary(text[at + sign.len()..].chars().next())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sign_table_lists_body_names_and_the_sign_list_in_number_order() {
        let paragraphs = doc(&[
            ("【발명의 설명】", None),
            ("【발명을 실시하기 위한 구체적인 내용】", None),
            ("몸체(100)와 덮개(20)가 있다. 몸체(100)는 단단하다.", None),
            ("본체(100) 옆에 홈(20a)이 있다.", None),
            ("【부호의 설명】", None),
            ("20: 덮개 100: 몸체", None),
            ("30: 남은 부재", None),
            ("【청구범위】", None),
            ("【청구항 1】", None),
            ("손잡이(5)를 포함하는 장치.", None),
        ]);
        let rows = sign_table(&paragraphs);
        let signs: Vec<&str> = rows.iter().map(|row| row.sign.as_str()).collect();
        assert_eq!(
            signs,
            ["20", "20a", "30", "100"],
            "청구항의 부호는 보지 않는다 · 숫자 차례"
        );
        let body = &rows[3];
        assert_eq!(
            body.names,
            [("몸체".to_string(), 2), ("본체".to_string(), 1)]
        );
        assert_eq!(
            (body.count, body.listed.as_deref(), body.first.as_deref()),
            (3, Some("몸체"), Some("p2"))
        );
        let only_listed = &rows[2];
        assert_eq!(
            (
                only_listed.count,
                only_listed.listed.as_deref(),
                only_listed.first.as_deref()
            ),
            (0, Some("남은 부재"), Some("p6"))
        );
    }

    #[test]
    fn structure_checks_abstract_representative_empty_duplicate_and_claim_ending() {
        let long = "가".repeat(401);
        let rows: Vec<(&str, Option<&str>)> = vec![
            ("【발명의 설명】", None),
            ("【발명의 내용】", None),
            ("【해결하고자 하는 과제】", None),
            ("【과제의 해결 수단】", None),
            ("수단.", None),
            ("【청구범위】", None),
            ("【청구항 1】", None),
            ("장치.", None),
            ("【청구항 2】", None),
            ("방법", None),
            ("【청구항 2】", None),
            ("삭제", None),
            ("【요약서】", None),
            ("【요약】", None),
            (long.as_str(), None),
            ("【대표도】", None),
            ("도 7", None),
            ("【도면】", None),
            ("【도 1】", None),
            ("_", None),
        ];
        let issues = structure_issues(&doc(&rows));
        let found: Vec<(SubmitKind, Option<&str>)> = issues
            .iter()
            .map(|issue| (issue.kind, issue.paragraph_id.as_deref()))
            .collect();
        assert_eq!(
            found,
            [
                (SubmitKind::EmptyHeading, Some("p2")),
                (SubmitKind::ClaimEnding, Some("p8")),
                (SubmitKind::DuplicateHeading, Some("p10")),
                (SubmitKind::AbstractLong, Some("p13")),
                (SubmitKind::Representative, Some("p15")),
            ]
        );
        assert!(issues[4].detail.contains("그런 도면이 없습니다"));
        // 대표도가 없으면 문서 전체의 알림(막지 않는다) · 「없음」이나 있는 도면이면 괜찮다 · 400자는 괜찮다.
        let base = |representative: Option<&str>| {
            let mut rows = vec![("【요약】", None), ("가가가", None)];
            if let Some(value) = representative {
                rows.push(("【대표도】", None));
                rows.push((value, None));
            }
            rows.extend([("【도면】", None), ("【도 1a】", None), ("_", None)]);
            structure_issues(&doc(&rows))
        };
        assert_eq!(
            base(None)
                .iter()
                .map(|i| (i.kind, i.paragraph_id.clone()))
                .collect::<Vec<_>>(),
            [(SubmitKind::RepresentativeMissing, None)]
        );
        assert!(base(Some("도 1a")).is_empty());
        assert!(base(Some("없음")).is_empty());
        assert_eq!(
            base(Some("그림 1"))[0].detail,
            "「그림 1」 — 「도 N」이 아닙니다"
        );
        let ok = "가".repeat(400);
        assert!(structure_issues(&doc(&[("【요약】", None), (ok.as_str(), None)])).is_empty());
    }

    fn doc(rows: &[(&str, Option<&str>)]) -> Vec<EditorParagraph> {
        rows.iter()
            .enumerate()
            .map(|(i, (text, number))| EditorParagraph {
                id: format!("p{i}"),
                text: (*text).into(),
                wipo_id: None,
                number: number.map(Into::into),
                has_objects: false,
                spans: Vec::new(),
            })
            .collect()
    }

    fn kinds(issues: &[SubmitIssue], kind: SubmitKind) -> Vec<(&str, &str)> {
        issues
            .iter()
            .filter(|i| i.kind == kind)
            .map(|i| (i.paragraph_id.as_deref().unwrap_or("-"), i.detail.as_str()))
            .collect()
    }

    #[test]
    fn figure_mentions_read_lists_and_ranges_but_not_words_ending_in_do() {
        let all = |text: &str| figure_mentions(text);
        assert_eq!(all("도 3a 및 3b에 보인"), ["3a", "3b"]);
        assert_eq!(all("도 3 내지 5는"), ["3", "4", "5"]);
        assert_eq!(all("도 3a 내지 3c"), ["3a", "3b", "3c"]);
        assert_eq!(all("도 1~3"), ["1", "2", "3"]);
        assert_eq!(all("도2와 도 4, 6을"), ["2", "4", "6"]);
        assert_eq!(all("도 1 또는 도 2"), ["1", "2"]);
        assert_eq!(all("온도 3에서 정도 5만큼"), Vec::<String>::new());
        assert_eq!(all("도 3A의"), ["3a"]);
    }

    #[test]
    fn signs_are_read_after_the_heading_and_matched_as_whole_numbers() {
        assert_eq!(
            sign_labels("10: 몸체 20 : 덮개, 30a：바퀴"),
            ["10", "20", "30a"]
        );
        assert!(contains_sign("몸체(10)는", "10"));
        assert!(contains_sign("몸체 10 은", "10"));
        assert!(!contains_sign("몸체(100)는", "10"));
        assert!(!contains_sign("몸체(10a)는", "10"));
        assert!(!contains_sign("몸체(110)는", "10"));
    }

    #[test]
    fn checks_a_numbered_specification() {
        let paragraphs = doc(&[
            ("【발명의 설명】", None),
            ("【발명의 명칭】", None),
            ("시험 장치", None),
            ("【기술분야】", None),
            ("본 장치는 몸체(10)를 갖는다(도 1 및 2 참조).", Some("0001")),
            ("덮개를 더 갖는다(도 5).", None),
            ("", None),
            ("새로 넣은 문단", Some("+")),
            ("【부호의 설명】", None),
            ("10: 몸체 20: 덮개", Some("0002")),
            ("【청구범위】", None),
            ("【청구항 1】", None),
            ("몸체를 포함하는 장치.", None),
            ("【청구항 2】", None),
            ("제2항에 있어서, 덮개.", None),
            ("【도면】", None),
            ("【도 1】", None),
            ("【도 2】", None),
            ("【도 3】", None),
        ]);
        let citations = crate::claim_citation_issues(&[
            (1, "몸체를 포함하는 장치.".into()),
            (2, "제2항에 있어서, 덮개.".into()),
        ]);
        let issues = submission_checks(&paragraphs, &citations);
        // 명칭 글 · 빈 문단 · 새 문단 「+」 · 표제는 빼고, 번호 없는 본문만.
        assert_eq!(
            kinds(&issues, SubmitKind::Unnumbered),
            [("p5", "식별번호 없음: 덮개를 더 갖는다(도 5).")]
        );
        assert_eq!(
            kinds(&issues, SubmitKind::FigureMissing),
            [("p5", "「도 5」을 말하는데 【도 5】 도면이 없습니다")]
        );
        assert_eq!(
            kinds(&issues, SubmitKind::FigureUnmentioned),
            [("p18", "【도 3】을 본문에서 한 번도 말하지 않습니다")]
        );
        assert_eq!(
            kinds(&issues, SubmitKind::SignUnused),
            [("p9", "부호 20: 본문에 한 번도 나오지 않습니다")]
        );
        assert_eq!(kinds(&issues, SubmitKind::Citation).len(), 1);
        assert_eq!(kinds(&issues, SubmitKind::Citation)[0].0, "p13");
    }

    /// 실용신안(【고안의 …】)도 같은 절로 나눈다 — 걸린 글에는 원래 표제가 보인다.
    #[test]
    fn utility_model_headings_are_the_same_sections() {
        let paragraphs = doc(&[
            ("【고안의 설명】", None),
            ("【고안의 명칭】", None),
            ("시험 장치", None),
            ("【고안의 내용】", None),
            ("【고안의 효과】", None),
            ("【고안을 실시하기 위한 구체적인 내용】", None),
            ("몸체(10)를 갖는다(도 1).", Some("0001")),
            ("덮개를 더 갖는다.", None),
            ("【부호의 설명】", None),
            ("10: 본체", Some("0002")),
            ("【실용신안등록청구범위】", None),
            ("【청구항 1】", None),
            ("장치.", None),
            ("【도면】", None),
            ("【도 1】", None),
            ("_", None),
        ]);
        let found: Vec<(SubmitKind, String)> = submission_checks(&paragraphs, &[])
            .into_iter()
            .filter(|i| i.kind != SubmitKind::RepresentativeMissing)
            .map(|i| (i.kind, i.detail))
            .collect();
        assert_eq!(
            found,
            [
                // 명칭 글은 번호를 받지 않는다 · 묶음 표제(【고안의 설명】 · 【고안의 내용】)는 빈 표제가 아니다.
                (
                    SubmitKind::Unnumbered,
                    "식별번호 없음: 덮개를 더 갖는다.".to_string()
                ),
                (SubmitKind::SignNames, "부호 10: 몸체(1) · 본체(1)".into()),
                (SubmitKind::EmptyHeading, "【고안의 효과】".into()),
            ]
        );
        assert_eq!(sign_table(&paragraphs).len(), 1);
    }

    /// 그려진 도면이 본문에는 나오는데 【도면의 간단한 설명】에 없다 — 범위 · 3 ↔ 3a · 표 안 글은 말한 것으로 본다.
    #[test]
    fn figures_absent_from_the_brief_description_are_listed() {
        let found = |brief: &[&str], drawn: &[&str]| -> Vec<(SubmitKind, Option<String>, String)> {
            let figures: Vec<String> = drawn.iter().map(|n| format!("【도 {n}】")).collect();
            let mut rows = vec![("【발명의 설명】", None), ("【도면의 간단한 설명】", None)];
            rows.extend(brief.iter().map(|text| (*text, None)));
            rows.push(("【발명을 실시하기 위한 구체적인 내용】", None));
            rows.push(("도 1 내지 도 9를 참조한다.", None));
            rows.push(("【청구범위】", None));
            rows.push(("【도면】", None));
            for figure in &figures {
                rows.push((figure, None));
                rows.push(("_", None));
            }
            submission_checks(&doc(&rows), &[])
                .into_iter()
                .filter(|i| {
                    matches!(
                        i.kind,
                        SubmitKind::FigureUnlisted | SubmitKind::FigureUnmentioned
                    )
                })
                .map(|i| {
                    assert_eq!(severity(&i), Severity::Warning);
                    (i.kind, i.paragraph_id, i.detail)
                })
                .collect()
        };
        let missing = |name: &str| {
            (
                SubmitKind::FigureUnlisted,
                Some("p1".to_string()),
                format!("【도 {name}】 — 【도면의 간단한 설명】에 없습니다(본문에는 나옵니다)"),
            )
        };
        assert_eq!(found(&["도 1은 사시도이다."], &["1", "2"]), [missing("2")]);
        assert_eq!(
            found(&["도 3a는 사시도이다."], &["3a", "3b"]),
            [missing("3b")]
        );
        for (brief, drawn) in [
            (&["도 1 내지 도 3은 사시도이다."][..], &["1", "2", "3"][..]),
            (&["도 1-3은 사시도이다."], &["1", "2", "3"]),
            (
                &["도 1a 내지 3b는 사시도이다."],
                &["1a", "1b", "2", "3a", "3b"],
            ),
            (&["도 3은 사시도이다."], &["3a", "3b"]),
            (&["도 3a 및 도 3b는 사시도이다."], &["3"]),
            (&["제1도는 사시도이고, 도면 2는 단면도이다."], &["1", "2"]),
            (&["도 1, 2, 및 3은 사시도이다."], &["1", "2", "3"]),
            (&["도 1/2 및/또는 3은 사시도이다."], &["1", "2", "3"]),
            (&["도 1부터 도 3까지는 사시도이다."], &["1", "2", "3"]),
            (&["도 1에서 도 3까지는 사시도이다."], &["1", "2", "3"]),
            (&["도 1A-C는 사시도이다."], &["1A", "1B", "1C"]),
            (
                &["도 1a 내지 c는 사시도, 도 2a, b는 단면도이다."],
                &["1a", "1b", "1c", "2a", "2b"],
            ),
            // 표로 적은 설명(【표 1】 표제가 있어도).
            (
                &[
                    "【표 1】",
                    "도 1\u{13}사시도\u{13}\u{12}도 2\u{13}단면도\u{13}\u{12}",
                ],
                &["1", "2"],
            ),
            // 빈 절은 빈 표제로 걸린다.
            (&[], &["1"]),
            (&[" "], &["1"]),
        ] {
            assert_eq!(found(brief, drawn), [], "{brief:?}");
        }
        // 「까지」가 없으면 「도 1에서 도 3」은 범위가 아니다 · 「a 부재」의 글자는 도면 글자가 아니다.
        assert_eq!(
            found(&["도 1에서 도 3의 부재를 뗀 모습이다."], &["1", "2", "3"]),
            [missing("2")]
        );
        assert_eq!(
            found(&["도 1a는 사시도, b 부재의 확대도이다."], &["1a", "1b"]),
            [missing("1b")]
        );
        // 하나도 못 읽으면 도면마다가 아니라 한 줄.
        let unread = found(&["사시도 · 단면도이다."], &["1", "2"]);
        assert_eq!(unread.len(), 1);
        assert!(unread[0].2.contains("읽지 못했습니다"), "{unread:?}");
        // 어디에도 없는 도면은 원래 경고 하나만.
        let nowhere = found(&["도 1은 사시도이다."], &["1", "12"]);
        assert_eq!(nowhere.len(), 1);
        assert_eq!(nowhere[0].0, SubmitKind::FigureUnmentioned);
    }

    /// 【부호의 설명】을 하나도 못 읽었으면 알린다 — 표 · 그림 · 「없음」 · 읽은 부호가 있으면 말하지 않는다.
    #[test]
    fn an_unreadable_sign_list_is_noticed() {
        let found = |list: &[&str]| -> Vec<(Option<String>, Severity)> {
            let mut rows = vec![("【발명의 설명】", None), ("【부호의 설명】", None)];
            rows.extend(list.iter().map(|text| (*text, None)));
            rows.push(("【청구범위】", None));
            submission_checks(&doc(&rows), &[])
                .into_iter()
                .filter(|i| i.kind == SubmitKind::SignsUnread)
                .map(|i| (i.paragraph_id.clone(), severity(&i)))
                .collect()
        };
        let notice = [(Some("p1".to_string()), Severity::Warning)];
        assert_eq!(found(&["10 몸체", "99 ... 없는부재"]), notice);
        assert_eq!(found(&["S100: 단계"]), notice);
        for quiet in [
            &["10 몸체", "20: 덮개"][..],
            &["10\u{13}몸체\u{13}\u{12}"],
            &["【표 1】", "10\u{13}몸체\u{13}\u{12}"],
            &["해당 없음."],
            &["(없음)"],
            &[""],
            &[],
        ] {
            assert_eq!(found(quiet), [], "{quiet:?}");
        }
    }

    /// 앱만 읽는 꼴의 중복 다중참조는 따로 된 종류(경고)로, 나머지 인용 문제는 그대로 오류로 낸다.
    #[test]
    fn multiple_on_multiple_the_page_cannot_read_is_a_warning() {
        let paragraphs = doc(&[
            ("【청구범위】", None),
            ("【청구항 4】", None),
            ("장치.", None),
        ]);
        let citation = |kind| CitationIssue {
            claim: 4,
            kind,
            cited: vec![1, 3],
        };
        let found: Vec<(SubmitKind, Severity, Option<String>, bool)> = submission_checks(
            &paragraphs,
            &[
                citation(CitationKind::DuplicateMultiple),
                citation(CitationKind::RangeDuplicateMultiple),
            ],
        )
        .into_iter()
        .map(|i| {
            let named = i.detail.starts_with("청구항 4: ") && i.detail.ends_with("(제1항, 제3항)");
            (i.kind, severity(&i), i.paragraph_id, named)
        })
        .collect();
        let at = Some("p1".to_string());
        assert_eq!(
            found,
            [
                (SubmitKind::Citation, Severity::Error, at.clone(), true),
                (SubmitKind::MultipleCitation, Severity::Warning, at, true),
            ]
        );
    }

    /// 표 바로 뒤에 붙은 【부호의 설명】 · 【청구범위】도 절을 연다(표 문단의 꼬리로 온다).
    #[test]
    fn a_heading_in_a_table_tail_opens_its_section() {
        let paragraphs = doc(&[
            ("【발명의 설명】", None),
            ("【발명을 실시하기 위한 구체적인 내용】", None),
            ("몸체(10)를 갖는다.", Some("0001")),
            ("A\u{13}B\u{13}\u{12}【부호의 설명】", Some("0002")),
            ("10: 본체", Some("0003")),
            ("20: 덮개\u{13}\u{12}【청구범위】", Some("0004")),
            ("【청구항 1】", None),
            ("장치.", None),
        ]);
        let found: Vec<(SubmitKind, Option<String>)> = submission_checks(&paragraphs, &[])
            .into_iter()
            .map(|i| (i.kind, i.paragraph_id))
            .collect();
        assert_eq!(
            found,
            [
                (SubmitKind::SignUnused, Some("p5".to_string())),
                (SubmitKind::SignNames, Some("p4".to_string())),
            ]
        );
        assert_eq!(sign_table(&paragraphs).len(), 2);
    }

    #[test]
    fn an_unnumbered_document_is_fine_and_no_drawings_section_skips_figures() {
        let paragraphs = doc(&[
            ("【발명의 설명】", None),
            ("【기술분야】", None),
            ("가나다(도 1).", None),
            ("라마바", None),
        ]);
        let issues = submission_checks(&paragraphs, &[]);
        assert!(kinds(&issues, SubmitKind::Unnumbered).is_empty());
        assert!(kinds(&issues, SubmitKind::FigureMissing).is_empty());
        // 문단번호 넣기가 매긴 번호(wipo_id)도 번호다.
        let mut numbered = paragraphs.clone();
        numbered[2].wipo_id = Some(1);
        numbered[3].wipo_id = Some(2);
        assert!(submission_checks(&numbered, &[]).is_empty());
    }

    #[test]
    fn rules_learned_from_submitted_finals() {
        let paragraphs = doc(&[
            ("【발명의 설명】", None),
            ("【특허문헌】", None),
            ("(특허문헌 1) 가", Some("0001")),
            ("(특허문헌 2) 나", None),
            ("【발명을 실시하기 위한 구체적인 내용】", None),
            ("표 1 실시예(도 3 및 도 4a, 4b).", Some("0002")),
            ("구분실시예 1", None),
            ("다음 단락", Some("0004")),
            ("【요약서】", None),
            ("【대표도】", None),
            ("도 3a", None),
            ("【도면】", None),
            ("【도 3a】", None),
            ("_", None),
            ("【도 3b】", None),
            ("_", None),
            ("【도 4】", None),
            ("_", None),
        ]);
        // 특허문헌 목록 둘째 줄 · 번호가 건너뛴 자리(표 글)는 빈 식별번호가 아니다.
        // 「도 3」은 【도 3a】 · 【도 3b】를, 「도 4a, 4b」는 한 장 【도 4】를 덮는다.
        assert_eq!(submission_checks(&paragraphs, &[]), []);
    }

    #[test]
    fn same_sign_with_different_names() {
        let names = |text: &str| named_signs(text);
        assert_eq!(
            names("몸체(10)와 덮개(20a)"),
            [
                ("10".to_string(), "몸체".to_string()),
                ("20a".into(), "덮개".into())
            ]
        );
        assert_eq!(
            names("제1 몸체(11) · 제 2 몸체(12)"),
            [
                ("11".to_string(), "제1 몸체".to_string()),
                ("12".into(), "제2 몸체".into())
            ]
        );
        // 숫자 · 기호 뒤 · 단계 · 다섯 자리 · 묶음은 부호가 아니다.
        assert!(names("식(1) 단계(S110) 연도(20201) 장치(10, 20) 1(2)").is_empty());
        assert_eq!(
            sign_list("10: 몸체 20 : 덮개, 30a：바퀴\t40: 축"),
            [
                ("10".to_string(), "몸체".to_string()),
                ("20".into(), "덮개".into()),
                ("30a".into(), "바퀴".into()),
                ("40".into(), "축".into())
            ]
        );
        let paragraphs = doc(&[
            ("【발명의 설명】", None),
            (
                "상부몸체(10)와 몸체(10)는 같다. 제1 축(31)과 제2 축(32).",
                Some("0001"),
            ),
            ("본체(20)는 덮개(20)와 붙는다. 바퀴(40)", Some("0002")),
            (
                "단말(50) · 제1 단말(50) · 제2 단말(50) · 제1 스프링(60) · 제2 스프링(60) · 센서모듈(70) · 모듈의(70)",
                Some("0004"),
            ),
            ("【부호의 설명】", None),
            ("10: 몸체 40: 롤러", Some("0003")),
        ]);
        let issues = submission_checks(&paragraphs, &[]);
        let found: Vec<_> = issues
            .iter()
            .filter(|i| i.kind == SubmitKind::SignNames)
            .map(|i| (i.paragraph_id.as_deref().unwrap_or("-"), i.detail.as_str()))
            .collect();
        // 10 은 「상부몸체」 ⊃ 「몸체」(부호의 설명 포함) · 31/32 는 차례말로 갈린다 · 50 은 「단말」의 낱낱 — 걸지 않는다.
        // 60 은 맨 「스프링」이 없다 — 제1 · 제2 가 한 부호를 나눠 쓴 것.
        assert_eq!(
            found,
            [
                ("p2", "부호 20: 본체(1) · 덮개(1)"),
                ("p5", "부호 40: 바퀴(1) · 롤러(1)"),
                ("p3", "부호 60: 제1 스프링(1) · 제2 스프링(1)")
            ]
        );
    }

    #[test]
    fn spacing_issues() {
        let spacing = |text: &str| -> Vec<String> {
            submission_checks(&doc(&[(text, None)]), &[])
                .into_iter()
                .filter(|i| i.kind == SubmitKind::Spacing)
                .map(|i| i.detail)
                .collect()
        };
        assert_eq!(spacing("가나  다라"), ["공백 두 칸: 「가나␣␣다라」"]);
        assert_eq!(
            spacing("있다 . 없다  ,  끝 "),
            [
                "공백 두 칸: 「있다␣.␣없다␣␣,␣␣끝␣」 외 1곳",
                "문장부호 앞 공백: 「있다␣.␣없다␣␣,␣␣」 외 1곳",
                "문단 끝 공백: 「없다␣␣,␣␣끝␣」"
            ]
        );
        assert_eq!(spacing("가\u{3000}나"), ["전각 공백: 「가□나」"]);
        // 앞 들여쓰기 · 서지 줄 괄호 뒤 두 칸 · 소수 · 줄임표 · 확장자 · 빈 문단은 걸지 않는다.
        for clean in [
            "  \u{3000}들여 쓴 문단.",
            "\u{c}쪽 나눔 뒤.",
            "(특허문헌 1)  KR10-2099-0000001 A",
            "값은 약 .5 이고 그 밖 ...",
            "파일은 .XML 형식이다.",
            "   ",
            "있다. ",
        ] {
            assert!(spacing(clean).is_empty(), "{clean}");
        }
        assert_eq!(
            spacing("(20분) , 25%"),
            ["문장부호 앞 공백: 「(20분)␣,␣25%」"]
        );
        // 서지 줄이어도 괄호 뒤가 아닌 두 칸은 건다.
        assert_eq!(spacing("(특허문헌 1)  KR  A").len(), 1);
    }

    /// 최종본을 연 문서(식별번호가 있다): 【서열목록】 첨부 줄은 통특기도 번호를 안 매기니 빈 식별번호로 걸지 않는다.
    #[test]
    fn sequence_link_line_is_not_an_unnumbered_paragraph() {
        let paragraphs = doc(&[
            ("【발명의 설명】", None),
            ("본문.", Some("0001")),
            ("【서열목록】", None),
            ("서열목록 전자파일 첨부(/없는/seq.xml)", None),
        ]);
        let issues = submission_checks(&paragraphs, &[]);
        assert!(
            !issues.iter().any(|i| i.kind == SubmitKind::Unnumbered),
            "{issues:?}"
        );
        assert_eq!(
            issues
                .iter()
                .filter(|i| i.kind == SubmitKind::SequenceFile)
                .map(|i| i.detail.as_str())
                .collect::<Vec<_>>(),
            ["「seq.xml」 — 파일이 없습니다(옮겼거나 지웠습니다)"]
        );
    }

    #[test]
    fn double_spaces_become_one() {
        let paragraphs = doc(&[
            ("  가나  다라   마. ", None),
            ("(특허문헌 1)  KR  A", None),
            ("고칠 것 없음.", None),
        ]);
        assert_eq!(
            double_space_fixes(&paragraphs),
            [
                ("p0".to_string(), "  가나 다라 마. ".to_string()),
                ("p1".into(), "(특허문헌 1)  KR A".into())
            ]
        );
        // 고친 글에는 공백 두 칸이 더 안 걸린다.
        let fixed: Vec<EditorParagraph> = double_space_fixes(&paragraphs)
            .into_iter()
            .map(|(id, text)| EditorParagraph {
                id,
                text,
                ..paragraphs[0].clone()
            })
            .collect();
        assert!(double_space_fixes(&fixed).is_empty());
    }

    #[test]
    fn same_name_with_a_stray_sign() {
        let body = |text: &str| doc(&[("【발명의 설명】", None), (text, Some("0001"))]);
        let shared = |text: &str| -> Vec<String> {
            submission_checks(&body(text), &[])
                .into_iter()
                .filter(|i| i.kind == SubmitKind::SignShared)
                .map(|i| i.detail)
                .collect()
        };
        // 한 부호가 거의 다 · 다른 부호 한 번 → 건다.
        assert_eq!(
            shared("몸체(10) 몸체(10) 몸체(10) 몸체(10) 몸체(20)"),
            ["「몸체」: 부호 10(4) · 20(1)"]
        );
        // 고르게 나뉜 쓰임(꾸밈말이 갈린 다른 요소) · 한 요소의 부분(10a) · 실시예 번호(111 · 211) · 풀이말은 걸지 않는다.
        assert!(shared("몸체(10) 몸체(10) 몸체(20) 몸체(20)").is_empty());
        assert!(shared("몸체(10) 몸체(10) 몸체(10) 몸체(10) 몸체(10a)").is_empty());
        // 다른 부호도 세 번 넘게 쓰이면 따로 쓴 요소다(잘못 쓴 부호는 한두 번).
        assert!(
            shared("몸체(10) 몸체(10) 몸체(10) 몸체(10) 몸체(20) 몸체(20) 몸체(20)").is_empty()
        );
        assert!(shared("축(111) 축(111) 축(111) 축(111) 축(211)").is_empty());
        assert!(
            shared("판단한다(30) 판단한다(30) 판단한다(30) 판단한다(30) 판단한다(40)").is_empty()
        );
        // 꾸밈말이 다르면 다른 이름이다(「사용자 단말」 · 「관리자 단말」).
        assert!(
            shared(
                "사용자 단말(10) 사용자 단말(10) 사용자 단말(10) 사용자 단말(10) 관리자 단말(20)"
            )
            .is_empty()
        );
        // 꾸밈말은 「상기」 같은 가리킴말 · 조사 붙은 낱말이면 붙지 않는다.
        assert_eq!(
            named_signs("상기 단말(10) · 사용자의 단말(20)"),
            [
                ("10".to_string(), "단말".to_string()),
                ("20".into(), "단말".into())
            ]
        );
    }
}
