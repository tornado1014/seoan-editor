//! 번호 다시 매기기: 청구항(【청구항 N】 · 「제N항」 · 「청구항 N」)과 도면(【도 N】 · 「도 N」)을 나온 차례로 1부터.
//! 바꿀 문단 목록(전 · 후 글)만 낸다 — 미리 보여 준 뒤 [`crate::EditorSession::replace_texts`] 로 한 번에 건다.
//! 저절로 고칠 수 없는 번호(없는 항 · 도면을 가리키는 인용 · 개수로 보아 두고 간 번호)는 따로 알린다.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::kipo_rules::{refuse_table_tail, table_tail_heading};
use crate::{CoreError, EditorParagraph};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RenumberEdit {
    pub id: String,
    pub before: String,
    pub after: String,
}

/// 사람이 봐야 하는 번호 하나.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RenumberCitation {
    pub id: String,
    pub number: u32,
    /// 앞뒤 글 조금.
    pub context: String,
    /// 다시 매긴 뒤 그 번호가 다른 항 · 도면의 것이 된다 — 그대로 걸면 인용이 말없이 딴 곳을 가리킨다.
    pub collides: bool,
}

/// 번호 다시 매기기 계획. 이미 차례면 셋 다 비어 있다.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct RenumberPlan {
    pub edits: Vec<RenumberEdit>,
    /// 지운 항 · 도면(처음부터 없는 번호 포함)을 가리키는 인용. 고치지 않는다.
    pub dangling: Vec<RenumberCitation>,
    /// 개수 · 치수 · 차례말로 보아 고치지 않은 이어진 번호(「제1항과 4개의 볼트」의 4). 인용이면 손으로 고쳐야 한다.
    pub skipped: Vec<RenumberCitation>,
}

/// 번호 뒤에 이어 쓰는 연결어(「제1항 내지 제3항」 · 「도 2a 및 2b」).
const LINKS: [&str; 13] = [
    ",",
    "또는",
    "내지",
    "~",
    "∼",
    "～",
    "및/또는",
    "및",
    "과",
    "와",
    "-",
    "–",
    "·",
];

/// 「항」으로 시작하지만 청구항이 아닌 말(「제2 항체」 · 「제3 항목」)의 「항」 다음.
const NOT_CLAIM: [&str; 28] = [
    "체",
    "원",
    "목",
    "암",
    "균",
    "생",
    "산화",
    "산성",
    "진균",
    "염",
    "혈",
    "바이러스",
    "응고",
    "응집",
    "공기",
    "온",
    "복",
    "로",
    "구토",
    "히스타민",
    "우울",
    "당뇨",
    "비만",
    "노화",
    "종양",
    "경련",
    "미생물",
    "알레르기",
];

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Claim,
    Figure,
}

/// 청구항: 【청구항 N】 표제를 나온 차례로 1..k, 청구항 본문의 인용을 같은 대응으로. 이미 차례면 빈 계획.
/// 대응에 없는 번호(지운 항 · 없는 항)는 그대로 두고 `dangling` 에 싣는다 — 매긴 뒤에는 그 번호가 다른 항의 것일 수 있어
/// 인용 검사가 못 잡는다. 표 꼬리에 붙은 【청구항 N】이 있으면 거절한다(그 항을 빼고 세어 같은 번호가 둘이 된다).
pub fn claim_renumber(paragraphs: &[EditorParagraph]) -> Result<RenumberPlan, CoreError> {
    let texts: Vec<&str> = paragraphs.iter().map(|p| p.text.as_str()).collect();
    refuse_table_tail(texts.iter().copied(), "청구항")?;
    let blocks = crate::editor::claim_blocks(&texts);
    let mut map = BTreeMap::new();
    for (k, (number, ..)) in blocks.iter().enumerate() {
        map.entry(*number).or_insert(k as u32 + 1);
    }
    if blocks
        .iter()
        .enumerate()
        .all(|(k, (number, ..))| *number == k as u32 + 1)
    {
        return Ok(RenumberPlan::default());
    }
    let mut plan = RenumberPlan::default();
    for (k, (_, heading, end)) in blocks.iter().enumerate() {
        let paragraph = &paragraphs[*heading];
        let after = format!("【청구항 {}】", k + 1);
        if paragraph.text.trim() != after {
            plan.edits.push(edit(paragraph, after));
        }
        for paragraph in &paragraphs[heading + 1..*end] {
            plan.add(paragraph, &map, blocks.len(), Kind::Claim);
        }
    }
    Ok(plan)
}

/// 도면: 【도면】 절 【도 N(a)】 표제의 기본 번호를 나온 차례로 1..k(붙은 글자는 그대로 · 도 2a · 2b → 3a · 3b),
/// 문서 전체의 「도 N」 언급을 같은 대응으로. 이미 차례면 빈 계획. 없는 도면을 말하는 곳은 `dangling` 에 싣는다.
/// 표 꼬리에 붙은 【도 N】이 있으면 거절한다.
pub fn figure_renumber(paragraphs: &[EditorParagraph]) -> Result<RenumberPlan, CoreError> {
    refuse_table_tail(paragraphs.iter().map(|p| p.text.as_str()), "도")?;
    // 【도면】 표제는 표 꼬리에 붙어 있어도 된다(고치지 않고 자리만 본다).
    let Some(drawings) = paragraphs.iter().position(|p| {
        let text = table_tail_heading(&p.text).map_or(p.text.as_str(), |(_, tail)| tail);
        text.trim() == "【도면】"
    }) else {
        return Ok(RenumberPlan::default());
    };
    let mut map = BTreeMap::new();
    for paragraph in &paragraphs[drawings + 1..] {
        let Some(name) = paragraph
            .text
            .trim()
            .strip_prefix("【도 ")
            .and_then(|rest| rest.strip_suffix('】'))
        else {
            continue;
        };
        let digits: String = name.chars().take_while(char::is_ascii_digit).collect();
        if let Ok(number) = digits.parse::<u32>() {
            let next = map.len() as u32 + 1;
            map.entry(number).or_insert(next);
        }
    }
    if map.iter().all(|(old, new)| old == new) {
        return Ok(RenumberPlan::default());
    }
    let mut plan = RenumberPlan::default();
    for paragraph in paragraphs {
        plan.add(paragraph, &map, map.len(), Kind::Figure);
    }
    Ok(plan)
}

impl RenumberPlan {
    /// 문단 하나의 고칠 글 · 없는 번호 · 두고 간 번호를 싣는다. `count` = 다시 매긴 뒤의 항 · 도면 수.
    fn add(
        &mut self,
        paragraph: &EditorParagraph,
        map: &BTreeMap<u32, u32>,
        count: usize,
        kind: Kind,
    ) {
        let chars: Vec<char> = paragraph.text.chars().collect();
        let cited = cited(&chars, kind);
        let after = rewrite(&chars, &cited, map);
        if after != paragraph.text {
            self.edits.push(edit(paragraph, after));
        }
        for number in &cited {
            let Some(old) = value(&chars, number.at) else {
                continue;
            };
            let citation = |collides| RenumberCitation {
                id: paragraph.id.clone(),
                number: old,
                context: context(&chars, number.at),
                collides,
            };
            let new = map.get(&old);
            if number.count {
                // 그대로여도 되는 번호는 알리지 않는다.
                if new.is_some_and(|new| *new != old) {
                    self.skipped.push(citation(false));
                }
            } else if new.is_none() {
                let collides = (1..=count).contains(&(old as usize));
                self.dangling.push(citation(collides));
            }
        }
    }
}

fn value(chars: &[char], (start, end): (usize, usize)) -> Option<u32> {
    chars[start..end].iter().collect::<String>().parse().ok()
}

/// 번호 앞뒤 12자(표 칸 문자는 빈칸으로).
fn context(chars: &[char], (start, end): (usize, usize)) -> String {
    const AROUND: usize = 12;
    let (from, to) = (
        start.saturating_sub(AROUND),
        (end + AROUND).min(chars.len()),
    );
    let text: String = chars[from..to]
        .iter()
        .map(|ch| if ch.is_control() { ' ' } else { *ch })
        .collect();
    format!(
        "{}{}{}",
        if from > 0 { "…" } else { "" },
        text.trim(),
        if to < chars.len() { "…" } else { "" }
    )
}

fn edit(paragraph: &EditorParagraph, after: String) -> RenumberEdit {
    RenumberEdit {
        id: paragraph.id.clone(),
        before: paragraph.text.clone(),
        after,
    }
}

fn starts(chars: &[char], at: usize, word: &str) -> bool {
    word.chars()
        .enumerate()
        .all(|(k, ch)| chars.get(at + k) == Some(&ch))
}

fn spaces(chars: &[char], mut at: usize) -> usize {
    while chars.get(at).is_some_and(|ch| *ch == ' ') {
        at += 1;
    }
    at
}

/// 숫자 자리(시작 · 끝) — 숫자가 없으면 `None`.
fn digits(chars: &[char], at: usize) -> Option<(usize, usize)> {
    let end = (at..chars.len())
        .find(|k| !chars[*k].is_ascii_digit())
        .unwrap_or(chars.len());
    (end > at).then_some((at, end))
}

fn hangul(ch: char) -> bool {
    ('가'..='힣').contains(&ch)
}

/// 인용 첫머리: 청구항 = 「제 N 항」(「제 N 내지 제 M 항」의 N 포함) · 「청구항 N」, 도면 = 앞이 한글 음절 · 글자가 아닌
/// 「도 N」. 숫자 자리와 그 뒤 자리.
fn anchor(chars: &[char], at: usize, kind: Kind) -> Option<((usize, usize), usize)> {
    match kind {
        Kind::Claim if starts(chars, at, "청구항") => {
            let number = digits(chars, spaces(chars, at + 3))?;
            Some((number, after_claim(chars, number.1)))
        }
        Kind::Claim if chars[at] == '제' => {
            let number = digits(chars, spaces(chars, at + 1))?;
            let end = after_claim(chars, number.1);
            (end > number.1 || leads_to_claim(chars, number.1)).then_some((number, end))
        }
        Kind::Figure
            if chars[at] == '도'
                && !at
                    .checked_sub(1)
                    .and_then(|before| chars.get(before))
                    .is_some_and(|ch| hangul(*ch) || ch.is_alphanumeric()) =>
        {
            let number = digits(chars, spaces(chars, at + 1))?;
            Some((number, after_figure(chars, number.1)))
        }
        _ => None,
    }
}

/// 청구항 번호 뒤 「항」(있으면). 「제2 항체」 · 「제2 항-CD3 항체」의 「항」은 아니다.
fn after_claim(chars: &[char], end: usize) -> usize {
    let next = spaces(chars, end);
    if chars.get(next) != Some(&'항')
        || NOT_CLAIM.iter().any(|word| starts(chars, next + 1, word))
        || chars.get(next + 1) == Some(&'-')
            && chars.get(next + 2).is_some_and(char::is_ascii_alphabetic)
    {
        end
    } else {
        next + 1
    }
}

/// 「항」 없는 번호 뒤가 연결어 · 번호로 이어져 「항」에 닿는가(「제3 내지 제5항」 · 「제1, 제2 및 제3항」).
fn leads_to_claim(chars: &[char], mut end: usize) -> bool {
    while let Some((_, next)) = link(chars, end) {
        let next = if chars.get(next) == Some(&'제') {
            spaces(chars, next + 1)
        } else {
            next
        };
        let Some(number) = digits(chars, next) else {
            return false;
        };
        if after_claim(chars, number.1) > number.1 {
            return true;
        }
        end = number.1;
    }
    false
}

/// `at` 의 연결어와 그 뒤(빈칸을 건너뛴) 자리. 겹친 연결어(「4, 5, 및 6」)는 마지막 것.
fn link(chars: &[char], at: usize) -> Option<(&'static str, usize)> {
    let (mut found, mut at) = (None, spaces(chars, at));
    while let Some(link) = LINKS.iter().find(|link| starts(chars, at, link)) {
        at = spaces(chars, at + link.chars().count());
        found = Some((*link, at));
    }
    found
}

/// 도면 번호 뒤 붙은 글자(3a · 3A · 3(a)).
fn after_figure(chars: &[char], end: usize) -> usize {
    let end = (end..chars.len())
        .find(|k| !chars[*k].is_ascii_alphabetic())
        .unwrap_or(chars.len());
    let at = spaces(chars, end);
    let part = chars.get(at) == Some(&'(')
        && chars.get(at + 1).is_some_and(char::is_ascii_alphabetic)
        && chars.get(at + 2) == Some(&')');
    if part { at + 3 } else { end }
}

/// 개수를 세는 말 · 단위(번호에 붙거나 한 칸 띄어 온다). 「중」은 넣지 않는다(「3중 어느 한 항」).
const COUNTERS: [&str; 20] = [
    "개",
    "가지",
    "번",
    "층",
    "쌍",
    "곳",
    "종",
    "회",
    "명",
    "장",
    "단계",
    "차",
    "배",
    "초",
    "분",
    "시간",
    "세트",
    "중량",
    "밀리",
    "마이크로",
];

/// 「제」 · 「항」 · 「청구항」 · 「도」 없이 이어진 번호가 인용이 아니라 개수 · 치수인가(「제1항과 4개의 볼트」 · 「도 1, 4 mm」).
/// 개수로 볼 꼴만 막는다 — 조사만 붙은 번호(「도 1 및 3은」)는 인용이다.
fn counts(chars: &[char], end: usize, kind: Kind) -> bool {
    let digit = |at: usize| chars.get(at).is_some_and(char::is_ascii_digit);
    // 소수 · 비 · 분수 · 천 단위(1,000).
    if matches!(chars.get(end), Some('.' | ':' | '/' | '×')) && digit(end + 1) {
        return true;
    }
    if chars.get(end) == Some(&',') && (1..=3).all(|k| digit(end + k)) && !digit(end + 4) {
        return true;
    }
    // 화합물 이름의 자리 번호(「4-메틸벤젠」).
    if chars.get(end) == Some(&'-')
        && chars
            .get(end + 1)
            .is_some_and(|ch| ch.is_alphabetic() && !matches!(ch, '제' | '청' | '도'))
    {
        return true;
    }
    let attached = chars.get(end) != Some(&' ');
    let at = end + usize::from(!attached);
    let Some(first) = chars.get(at) else {
        return false;
    };
    if "%％‰°℃℉Ωµμ".contains(*first) || ('\u{3380}'..='\u{33df}').contains(first) {
        return true;
    }
    // 로마자 단위. 도면은 붙은 한 글자가 도면 글자다(3a) · 띄어 쓴 한 글자는 단위로만 본다(「5 V」).
    match chars[at..]
        .iter()
        .take_while(|ch| ch.is_ascii_alphabetic())
        .count()
    {
        0 => {}
        1 if attached => return kind == Kind::Claim,
        1 => return "VAWKNJLmgsh".contains(*first),
        _ => return true,
    }
    COUNTERS.iter().any(|word| {
        let next = at + word.chars().count();
        starts(chars, at, word)
            && (attached
                || match chars.get(next) {
                    // 낱말 첫 글자가 같을 뿐인 말(「3 회로」 · 「3 차이」 · 「3 장치」)은 개수가 아니다.
                    Some('로') => *word != "회",
                    Some('이') => *word != "차",
                    Some(ch) => !hangul(*ch) || "의를을은는가와과에씩으만도째부".contains(*ch),
                    None => true,
                })
    })
}

/// 인용 검사가 쓴다: `end`(번호 끝) 뒤가 개수 · 치수를 세는 말인가.
pub(crate) fn counts_things(chars: &[char], end: usize) -> bool {
    counts(chars, end, Kind::Claim)
}

/// 「항」 없이 이어진 「제N」이 차례말인가(「제1항과 제3 부재」). 번호로 끝나거나 다른 번호 · 「중」 · 「에」로 이어지면 인용이다.
fn ordinal(chars: &[char], end: usize) -> bool {
    if link(chars, end).is_some_and(|(_, next)| {
        let next = spaces(chars, next + usize::from(chars.get(next) == Some(&'제')));
        digits(chars, next).is_some()
    }) {
        return false;
    }
    chars
        .get(spaces(chars, end))
        .is_some_and(|ch| hangul(*ch) && *ch != '중' && *ch != '에')
}

/// 글 안 번호 하나: 숫자 자리 · 인용이 아니라 개수 · 차례말로 보아 두고 갈 것인가.
struct Cited {
    at: (usize, usize),
    count: bool,
}

/// 글 안 인용 번호(첫머리 + 연결어로 이어진 번호들). 이어진 번호가 개수 · 차례말이면 거기서 끊는다.
fn cited(chars: &[char], kind: Kind) -> Vec<Cited> {
    #[derive(PartialEq)]
    enum Mark {
        /// 「항」 · 「청구항」 · 「도」가 있다 — 틀림없는 번호.
        Named,
        /// 「항」 없는 「제N」.
        Ordinal,
        Bare,
    }
    let mut numbers: Vec<Cited> = Vec::new();
    let mut at = 0;
    while at < chars.len() {
        let Some((number, mut end)) = anchor(chars, at, kind) else {
            at += 1;
            continue;
        };
        numbers.push(Cited {
            at: number,
            count: false,
        });
        // 이어진 번호: 연결어 · (「제」 · 「청구항」 · 「도」) · 번호. `marks` 는 첫머리 다음부터의 (앞 연결어, 꼴).
        let mut marks: Vec<(&str, Mark)> = Vec::new();
        while let Some((word, next)) = link(chars, end) {
            let (next, mark) = match kind {
                Kind::Claim if chars.get(next) == Some(&'제') => {
                    (spaces(chars, next + 1), Mark::Ordinal)
                }
                Kind::Claim if starts(chars, next, "청구항") => {
                    (spaces(chars, next + 3), Mark::Named)
                }
                Kind::Figure if chars.get(next) == Some(&'도') => {
                    (spaces(chars, next + 1), Mark::Named)
                }
                _ => (next, Mark::Bare),
            };
            let Some(more) = digits(chars, next) else {
                break;
            };
            end = match kind {
                Kind::Claim => after_claim(chars, more.1),
                Kind::Figure => after_figure(chars, more.1),
            };
            let mark = if kind == Kind::Claim && end > more.1 {
                Mark::Named
            } else {
                mark
            };
            let count = match mark {
                Mark::Named => false,
                Mark::Ordinal => ordinal(chars, more.1),
                Mark::Bare => counts(chars, more.1, kind),
            };
            numbers.push(Cited { at: more, count });
            marks.push((word, mark));
            if count {
                // 같은 묶음의 앞 번호도 두고 간다(「2 내지 4개의 볼트」 · 「제3 및 제4 부재」).
                let last = numbers.len() - 1;
                for k in (1..marks.len()).rev() {
                    let together = marks[k].1 == Mark::Ordinal
                        || ["내지", "~", "∼", "～", "-", "–", "또는", "및/또는"]
                            .contains(&marks[k].0);
                    if marks[k - 1].1 != marks[k].1 || !together {
                        break;
                    }
                    numbers[last - (marks.len() - k)].count = true;
                }
                end = more.1;
                break;
            }
        }
        at = end.max(at + 1);
    }
    numbers
}

/// 글 안 인용 번호를 대응대로 바꾼다.
fn rewrite(chars: &[char], cited: &[Cited], map: &BTreeMap<u32, u32>) -> String {
    let mut out = String::new();
    let mut last = 0;
    for (start, end) in cited.iter().filter(|c| !c.count).map(|c| c.at) {
        out.extend(&chars[last..start]);
        last = end;
        let Some(new) = value(chars, (start, end)).and_then(|n| map.get(&n)) else {
            out.extend(&chars[start..end]);
            continue;
        };
        out.push_str(&new.to_string());
        // 번호 바로 뒤 조사는 새 번호 끝소리에 맞춘다(「도 3과」 → 「도 2와」).
        if let Some((length, particle)) = particle(chars, end, *new) {
            out.push_str(particle);
            last = end + length;
        }
    }
    out.extend(&chars[last..]);
    out
}

/// 숫자 읽기 끝소리: (받침이 있다, 그 받침이 ㄹ). 일(ㄹ) 이 삼 사 오 육 칠(ㄹ) 팔(ㄹ) 구 · 십 · 백 · 천.
fn final_sound(number: u32) -> (bool, bool) {
    match number % 10 {
        0 => (true, false),
        1 | 7 | 8 => (true, true),
        3 | 6 => (true, false),
        _ => (false, false),
    }
}

/// `at` 의 조사(받침 짝이 있는 것)를 새 번호에 맞춘 꼴로: (옛 조사 글자 수, 새 조사). 「이」 · 「가」는 뒤가 끊길 때만
/// (「도 3이다」의 「이」는 서술격이라 그대로).
fn particle(chars: &[char], at: usize, number: u32) -> Option<(usize, &'static str)> {
    let (batchim, rieul) = final_sound(number);
    let ends = |k: usize| chars.get(k).is_none_or(|ch| !hangul(*ch));
    let pairs: [(&str, &str, &str); 4] = [
        ("으로", "로", if batchim && !rieul { "으로" } else { "로" }),
        ("은", "는", if batchim { "은" } else { "는" }),
        ("을", "를", if batchim { "을" } else { "를" }),
        ("과", "와", if batchim { "과" } else { "와" }),
    ];
    for (with, without, right) in pairs {
        for word in [with, without] {
            if starts(chars, at, word) {
                return Some((word.chars().count(), right));
            }
        }
    }
    for word in ["이", "가"] {
        if starts(chars, at, word) && ends(at + 1) {
            return Some((1, if batchim { "이" } else { "가" }));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(texts: &[&str]) -> Vec<EditorParagraph> {
        texts
            .iter()
            .enumerate()
            .map(|(at, text)| EditorParagraph {
                id: format!("p{at}"),
                text: text.to_string(),
                wipo_id: None,
                number: None,
                has_objects: false,
                spans: Vec::new(),
            })
            .collect()
    }

    fn after(edits: &[RenumberEdit], id: &str) -> Option<String> {
        edits.iter().find(|e| e.id == id).map(|e| e.after.clone())
    }

    #[test]
    fn claims_follow_heading_order_and_rewrite_citations() {
        let paragraphs = doc(&[
            "【청구범위】",
            "【청구항 1】",
            "장치.",
            "【청구항 3】",
            "제1항에 있어서, 부재.",
            "【청구항 4】",
            "제1항 내지 제3항 중 어느 한 항에 있어서, 청구항 3 및 4의 부재.",
            "【청구항 5】",
            "청구항 3 내지 4 중 어느 하나, 또는 제9항에 있어서, 제5단계.",
        ]);
        let edits = claim_renumber(&paragraphs).unwrap().edits;
        assert_eq!(after(&edits, "p3").as_deref(), Some("【청구항 2】"));
        assert_eq!(after(&edits, "p4"), None, "제1항은 그대로");
        assert_eq!(after(&edits, "p5").as_deref(), Some("【청구항 3】"));
        assert_eq!(
            after(&edits, "p6").as_deref(),
            Some("제1항 내지 제2항 중 어느 한 항에 있어서, 청구항 2 및 3의 부재.")
        );
        assert_eq!(
            after(&edits, "p8").as_deref(),
            Some("청구항 2 내지 3 중 어느 하나, 또는 제9항에 있어서, 제5단계."),
            "없는 항(9) · 「항」이 없는 「제5단계」는 그대로"
        );
        assert_eq!(after(&edits, "p7").as_deref(), Some("【청구항 4】"));
        // 이미 차례면 바꿀 것이 없다.
        let ordered = doc(&["【청구항 1】", "장치.", "【청구항 2】", "제1항에 있어서."]);
        assert!(claim_renumber(&ordered).unwrap().edits.is_empty());
    }

    #[test]
    fn figures_keep_letters_skip_words_and_follow_links() {
        let paragraphs = doc(&[
            "도 1 및 3a는 온도 10에서 본 도 3b이다(도 5 참조).",
            "도 1 내지 3과 같이, 도 5는 도 3a이다. 도 5가 보인다. 온도 3에서 도 3이다.",
            "【대표도】",
            "도 3a",
            "【도면】",
            "【도 1】",
            "_",
            "【도 3a】",
            "【도 3b】",
            "【도 5】",
        ]);
        let edits = figure_renumber(&paragraphs).unwrap().edits;
        assert_eq!(
            after(&edits, "p0").as_deref(),
            Some("도 1 및 2a는 온도 10에서 본 도 2b이다(도 3 참조)."),
            "「온도 10」은 낱말"
        );
        assert_eq!(
            after(&edits, "p1").as_deref(),
            Some("도 1 내지 2와 같이, 도 3은 도 2a이다. 도 3이 보인다. 온도 3에서 도 2이다."),
            "조사는 새 번호 끝소리로 · 붙은 글자 뒤 · 서술격 「이다」는 그대로"
        );
        assert_eq!(after(&edits, "p3").as_deref(), Some("도 2a"));
        assert_eq!(after(&edits, "p7").as_deref(), Some("【도 2a】"));
        assert_eq!(after(&edits, "p9").as_deref(), Some("【도 3】"));
        assert_eq!(after(&edits, "p5"), None);
        let ordered = doc(&["도 1", "【도면】", "【도 1】", "【도 2a】", "【도 2b】"]);
        assert!(figure_renumber(&ordered).unwrap().edits.is_empty());
    }

    /// 표 바로 뒤 표제는 표 문단의 꼬리다 — 못 본 채 세면 같은 번호가 둘이 되므로 거절하고 그 표제를 알린다.
    #[test]
    fn a_heading_in_a_table_tail_is_refused() {
        let table = |tail: &str| format!("성분\u{13}함량\u{13}\u{12}A\u{13}10%\u{13}\u{12}{tail}");
        let second = table("【청구항 2】");
        let claims = doc(&[
            "【청구항 1】",
            "조성물:",
            &second,
            "제1항에 있어서, 조성물.",
            "【청구항 3】",
            "제2항에 있어서, 조성물.",
        ]);
        let error = claim_renumber(&claims).unwrap_err();
        assert_eq!(error.details["reason"], "heading_in_table_tail");
        assert_eq!(error.details["heading"], "【청구항 2】");
        // 도면 번호와는 상관없는 표제라 도면은 매긴다 · 【도면】이 표 꼬리여도 그 뒤 도면을 본다.
        let drawings = table("【도면】");
        let figures = doc(&["도 2를 본다.", &second, &drawings, "【도 2】", "_"]);
        let edits = figure_renumber(&figures).unwrap().edits;
        assert_eq!(after(&edits, "p0").as_deref(), Some("도 1을 본다."));
        assert_eq!(after(&edits, "p3").as_deref(), Some("【도 1】"));
        assert_eq!(edits.len(), 2);
        let tail = table("【도 3】");
        let error = figure_renumber(&doc(&["【도면】", &tail, "_"])).unwrap_err();
        assert_eq!(error.details["heading"], "【도 3】");
        assert!(claim_renumber(&figures[..1]).unwrap().edits.is_empty());
    }

    fn numbers(list: &[RenumberCitation]) -> Vec<(&str, u32, bool)> {
        list.iter()
            .map(|c| (c.id.as_str(), c.number, c.collides))
            .collect()
    }

    /// 지운 청구항 3을 가리키던 인용은 매긴 뒤 옛 4항을 가리키게 된다 — 말없이 두지 않고 알린다.
    #[test]
    fn citations_to_a_deleted_claim_are_reported() {
        let paragraphs = doc(&[
            "【청구항 1】",
            "장치.",
            "【청구항 2】",
            "제1항과 4개의 볼트를 포함하는 장치.",
            "【청구항 4】",
            "제1항에 있어서, 장치.",
            "【청구항 5】",
            "제3항에 있어서, 제9항의 장치.",
            "【청구항 6】",
            "제3 내지 제5항 중 어느 한 항에 있어서, 청구항 1, 4 mm 의 장치.",
        ]);
        let plan = claim_renumber(&paragraphs).unwrap();
        assert_eq!(
            numbers(&plan.dangling),
            [("p7", 3, true), ("p7", 9, false), ("p9", 3, true)]
        );
        assert_eq!(plan.dangling[0].context, "제3항에 있어서, 제9항의…");
        assert_eq!(after(&plan.edits, "p3"), None, "「4개」는 개수");
        assert_eq!(
            after(&plan.edits, "p9").as_deref(),
            Some("제3 내지 제4항 중 어느 한 항에 있어서, 청구항 1, 4 mm 의 장치.")
        );
        assert_eq!(numbers(&plan.skipped), [("p3", 4, false), ("p9", 4, false)]);
        assert_eq!(plan.skipped[0].context, "제1항과 4개의 볼트를 포함하는…");
    }

    /// 지운 도 2를 말하던 줄은 매긴 뒤 옛 도 3의 줄과 겹친다 · 개수는 바꾸지 않는다.
    #[test]
    fn mentions_of_a_deleted_figure_are_reported_and_counts_stay() {
        let paragraphs = doc(&[
            "도 1은 사시도이다.",
            "도 2는 단면도이다.",
            "도 3은 평면도이다.",
            "도 1과 3개의 볼트를 본다. 도 1, 4개의 홈.",
            "도 1 및 3은 같다. 도 1 및 3a는 다르다. 도 1, 4 mm 간격.",
            "도 1과 3 내지 4개의 볼트, 도 1, 3 및 4개의 홈.",
            "【도면】",
            "【도 1】",
            "_",
            "【도 3】",
            "_",
            "【도 4】",
            "_",
        ]);
        let plan = figure_renumber(&paragraphs).unwrap();
        assert_eq!(numbers(&plan.dangling), [("p1", 2, true)]);
        assert_eq!(plan.dangling[0].context, "도 2는 단면도이다.");
        assert_eq!(after(&plan.edits, "p1"), None);
        assert_eq!(
            after(&plan.edits, "p2").as_deref(),
            Some("도 2는 평면도이다.")
        );
        assert_eq!(after(&plan.edits, "p3"), None);
        assert_eq!(
            after(&plan.edits, "p4").as_deref(),
            Some("도 1 및 2는 같다. 도 1 및 2a는 다르다. 도 1, 4 mm 간격.")
        );
        assert_eq!(
            after(&plan.edits, "p5").as_deref(),
            Some("도 1과 3 내지 4개의 볼트, 도 1, 2 및 4개의 홈.")
        );
        assert_eq!(
            numbers(&plan.skipped)
                .iter()
                .map(|(id, number, _)| (*id, *number))
                .collect::<Vec<_>>(),
            [
                ("p3", 3),
                ("p3", 4),
                ("p4", 4),
                ("p5", 3),
                ("p5", 4),
                ("p5", 4)
            ]
        );
    }

    /// 이어진 번호가 인용인가 개수 · 차례말인가.
    #[test]
    fn linked_numbers_are_told_from_counts() {
        let claims: BTreeMap<u32, u32> = (1..=9).map(|n| (n, n + 10)).collect();
        let changed = |text: &str, kind| {
            let chars: Vec<char> = text.chars().collect();
            rewrite(&chars, &cited(&chars, kind), &claims)
        };
        for (text, expected) in [
            ("제1항 또는 2", "제11항 또는 12"),
            (
                "청구항 1, 2 및 3중 어느 한 항",
                "청구항 11, 12 및 13중 어느 한 항",
            ),
            ("청구항 1 내지 3에 있어서", "청구항 11 내지 13에 있어서"),
            ("제1, 제2 및 제3항", "제11, 제12 및 제13항"),
            ("제1항 또는 제3 중 어느", "제11항 또는 제13 중 어느"),
            // 차례말 · 개수 · 치수는 그대로.
            ("제1항과 제3 부재", "제11항과 제3 부재"),
            ("제1항과 제2 및 제3 부재", "제11항과 제2 및 제3 부재"),
            ("제1 부재 및 제3항", "제1 부재 및 제13항"),
            ("제1항, 4개의 볼트", "제11항, 4개의 볼트"),
            ("제1항, 4 가지 볼트", "제11항, 4 가지 볼트"),
            ("제1항, 2~4mm", "제11항, 2~4mm"),
            ("제1항 및 5%의", "제11항 및 5%의"),
            ("제1항, 2.5배", "제11항, 2.5배"),
            ("제1항과 1,000개", "제11항과 1,000개"),
            ("제1항과 5㎜", "제11항과 5㎜"),
        ] {
            assert_eq!(changed(text, Kind::Claim), expected, "{text}");
        }
        for (text, expected) in [
            ("도 1 및 3 회로도", "도 11 및 13 회로도"),
            ("도 1, 3 장치", "도 11, 13 장치"),
            ("도 1 및 3을 참조", "도 11 및 13을 참조"),
            ("도 1 및 3a를 참조", "도 11 및 13a를 참조"),
            ("도 1과 3 회의", "도 11과 3 회의"),
            ("도 1과 3단계", "도 11과 3단계"),
            ("도 1과 5 V의 전압", "도 11과 5 V의 전압"),
        ] {
            assert_eq!(changed(text, Kind::Figure), expected, "{text}");
        }
    }

    /// 번역문에 흔한 묶음(「4, 5, 및 6」 · 물결표 여러 꼴 · 「및/또는」)의 뒤 번호도 고친다 — 두고 가면 말없이 딴 항 · 도면이 된다.
    #[test]
    fn numbers_after_doubled_links_and_other_tildes_are_followed() {
        let map: BTreeMap<u32, u32> = (1..=9).map(|n| (n, n + 10)).collect();
        let changed = |text: &str, kind| {
            let chars: Vec<char> = text.chars().collect();
            rewrite(&chars, &cited(&chars, kind), &map)
        };
        for (text, expected) in [
            (
                "청구항 4, 5, 및 6 중 어느 한 항",
                "청구항 14, 15, 및 16 중 어느 한 항",
            ),
            ("청구항 4, 5, 또는 6에", "청구항 14, 15, 또는 16에"),
            ("제4, 제5, 및 제6항 중", "제14, 제15, 및 제16항 중"),
            ("청구항 4∼6 중 어느", "청구항 14∼16 중 어느"),
            ("제1항, 및 4개의 볼트", "제11항, 및 4개의 볼트"),
        ] {
            assert_eq!(changed(text, Kind::Claim), expected, "{text}");
        }
        for (text, expected) in [
            ("도 3, 4, 및 5a를 본다", "도 13, 14, 및 15a를 본다"),
            ("도 3 및/또는 4를 본다", "도 13 및/또는 14를 본다"),
            ("도 3∼5는", "도 13∼15는"),
            ("도 3～5는", "도 13～15는"),
            ("도 3–5는", "도 13–15는"),
            ("도 3(a) 및 4(b)는", "도 13(a) 및 14(b)는"),
            ("도 3 (a)와 4 (b)는", "도 13 (a)와 14 (b)는"),
            ("도 3, 및 4개의 홈", "도 13, 및 4개의 홈"),
            // 화합물 이름의 번호는 도면이 아니다.
            ("도 3, 4-메틸벤젠", "도 13, 4-메틸벤젠"),
        ] {
            assert_eq!(changed(text, Kind::Figure), expected, "{text}");
        }
    }

    /// 「제2 항체」 · 「제2 항목」의 「항」은 청구항이 아니다 — 고치지도, 없는 항이라 알리지도 않는다.
    #[test]
    fn words_that_begin_with_the_claim_word_are_not_citations() {
        let paragraphs = doc(&[
            "【청구항 1】",
            "제1 항체 및 제2 항체를 포함하는 조성물.",
            "【청구항 3】",
            "제1항에 있어서, 제3 항체 및 제3항체, 제3 항-CD3 항체, 제3 항원, 제3 항목을 더 포함하는 조성물.",
            "【청구항 4】",
            "제3항 또는 제 3 항에 있어서, 제2 내지 제4 항체, 제2 항암제를 포함하는 조성물.",
        ]);
        let plan = claim_renumber(&paragraphs).unwrap();
        assert_eq!(plan.dangling, []);
        assert_eq!(plan.skipped, []);
        assert_eq!(after(&plan.edits, "p3"), None);
        assert_eq!(
            after(&plan.edits, "p5").as_deref(),
            Some("제2항 또는 제 2 항에 있어서, 제2 내지 제4 항체, 제2 항암제를 포함하는 조성물.")
        );
    }
}
