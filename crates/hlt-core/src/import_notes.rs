//! 불러오기 알림: 워드 · 한글 원고에서 HLT 로 옮기지 못했거나 글만 옮긴 것(각주 · 글상자 · 자동 번호 …).
//! 조용히 빠지지 않게 종류별 수와 처음 나온 자리를 낸다. 알림은 만드는 파일을 바꾸지 않는다.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImportNoteKind {
    Footnote,
    Comment,
    TextBox,
    Shape,
    Chart,
    Picture,
    Equation,
    Caption,
    Numbering,
    NestedTable,
    HeaderFooter,
    CharOverlap,
    Form,
    TableOfContents,
    Placeholder,
    /// 제출파일(.fin · .hlz)의 번호 문단을 읽지 못했다.
    UnreadParagraph,
    SequenceList,
    OtherObject,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportNote {
    pub kind: ImportNoteKind,
    pub count: u32,
    /// 처음 나온 자리(`「…」 문단` · 앞에 글이 없으면 빈 글).
    pub place: String,
    /// 보여 줄 말(자리 없이).
    pub message: String,
}

impl ImportNote {
    /// 한 줄 알림: 보여 줄 말 + 처음 나온 자리.
    pub fn line(&self) -> String {
        if self.place.is_empty() {
            self.message.clone()
        } else {
            format!("{}(처음 나온 곳: {})", self.message, self.place)
        }
    }
}

fn message(kind: ImportNoteKind, n: u32) -> String {
    match kind {
        ImportNoteKind::Footnote => format!("각주 · 미주 {n}곳은 옮기지 않았습니다"),
        ImportNoteKind::Comment => format!("메모 {n}개는 옮기지 않았습니다"),
        ImportNoteKind::TextBox => format!("글상자 {n}개의 글은 옮기지 않았습니다"),
        ImportNoteKind::Shape => format!("도형 · 선 {n}곳은 옮기지 않았습니다"),
        ImportNoteKind::Chart => format!("차트 · SmartArt {n}개는 옮기지 않았습니다"),
        ImportNoteKind::Picture => format!("그림 {n}개는 옮기지 못했습니다"),
        ImportNoteKind::Equation => format!("수식 {n}개는 옮기지 않았습니다"),
        ImportNoteKind::Caption => format!("표 · 그림의 캡션 {n}개는 옮기지 않았습니다"),
        ImportNoteKind::Numbering => format!("자동 번호 {n}곳은 글로 옮기지 않았습니다"),
        ImportNoteKind::NestedTable => format!("표 안의 표 {n}개는 글만 옮겼습니다"),
        ImportNoteKind::HeaderFooter => format!("머리말 · 꼬리말 {n}곳은 옮기지 않았습니다"),
        ImportNoteKind::CharOverlap => format!("글자 겹침 · 덧말 {n}곳은 옮기지 않았습니다"),
        ImportNoteKind::Form => format!("양식 개체 {n}개는 옮기지 않았습니다"),
        ImportNoteKind::TableOfContents => format!("차례(목차) {n}곳은 옮기지 않았습니다"),
        ImportNoteKind::Placeholder => {
            format!("채우지 않은 입력란 {n}곳의 안내 글이 본문에 들어왔습니다")
        }
        ImportNoteKind::UnreadParagraph => format!("번호 문단 {n}곳을 읽지 못했습니다"),
        ImportNoteKind::SequenceList => "서열목록은 옮기지 않았습니다".to_string(),
        ImportNoteKind::OtherObject => format!("그 밖의 개체 {n}개는 옮기지 않았습니다"),
    }
}

/// 읽는 동안 모으는 알림 — 지금 읽는 자리를 함께 안다.
#[derive(Debug, Default, Clone)]
pub(crate) struct NoteTaker {
    notes: Vec<(ImportNoteKind, u32, String)>,
    /// 지금 읽는 문단을 사람이 찾을 수 있는 말.
    place: String,
    /// 마지막으로 본 글 — 글 없는 문단(글상자만 든 문단 등)의 자리를 앞 문단으로 가리킨다.
    last_text: String,
}

impl NoteTaker {
    /// 이제 읽을 문단(앞머리 24자로 부른다).
    pub(crate) fn enter(&mut self, text: &str) {
        const LIMIT: usize = 24;
        let text = text.trim();
        if !text.is_empty() {
            self.last_text = if text.chars().count() > LIMIT {
                text.chars().take(LIMIT).chain(['…']).collect()
            } else {
                text.to_string()
            };
            self.place = format!("「{}」 문단", self.last_text);
        } else if !self.last_text.is_empty() {
            self.place = format!("「{}」 다음 문단", self.last_text);
        }
    }

    /// 앞서 본 자리를 잊는다(본문을 처음부터 읽을 때).
    pub(crate) fn leave(&mut self) {
        self.place.clear();
        self.last_text.clear();
    }

    pub(crate) fn place(&self) -> &str {
        &self.place
    }

    pub(crate) fn add(&mut self, kind: ImportNoteKind, count: u32) {
        if count == 0 {
            return;
        }
        match self.notes.iter_mut().find(|note| note.0 == kind) {
            Some(note) => note.1 += count,
            None => self.notes.push((kind, count, self.place.clone())),
        }
    }

    /// 나온 차례대로.
    pub(crate) fn finish(self) -> Vec<ImportNote> {
        self.notes
            .into_iter()
            .map(|(kind, count, place)| ImportNote {
                kind,
                count,
                place,
                message: message(kind, count),
            })
            .collect()
    }
}
