//! 압축 항목 읽기 상한. 작은 파일이 풀리면 메모리를 다 먹는 압축 폭탄을 풀다가 멈춘다.
//! 선언 크기는 믿지 않는다 — 실제로 풀린 바이트를 세고, 상한보다 한 바이트 더 읽히면 거절한다.

use std::io::Read;

use crate::{CoreError, ErrorCode};

/// XML 항목 하나.
pub(crate) const MAX_XML_BYTES: u64 = 64 * 1024 * 1024;
/// 그림 등 그 밖의 항목 하나.
pub(crate) const MAX_ENTRY_BYTES: u64 = 128 * 1024 * 1024;
/// 한 묶음(안에 든 묶음까지)에서 푸는 합계. 안에 든 묶음(.fin 안의 .hlz · .dta) 하나의 상한이기도 하다.
pub(crate) const MAX_TOTAL_BYTES: u64 = 512 * 1024 * 1024;

/// 한 묶음을 여는 동안 풀 수 있는 남은 바이트.
pub(crate) struct Budget {
    left: u64,
}

impl Budget {
    pub(crate) fn new() -> Self {
        Self {
            left: MAX_TOTAL_BYTES,
        }
    }

    /// 항목을 끝까지 읽는다. `limit` 이나 남은 합계를 넘으면 `SizeLimitExceeded`.
    pub(crate) fn read(&mut self, entry: impl Read, limit: u64) -> Result<Vec<u8>, CoreError> {
        let cap = limit.min(self.left);
        let mut bytes = Vec::new();
        entry
            .take(cap + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| CoreError::new(ErrorCode::StructureInvalid, "package_read", false))?;
        let read = bytes.len() as u64;
        if read > cap {
            let mut error = CoreError::new(ErrorCode::SizeLimitExceeded, "package_limit", false);
            error.expected = Some(cap.to_string());
            return Err(error);
        }
        self.left -= read;
        Ok(bytes)
    }

    /// 글 항목(UTF-8). 깨진 글이면 `StructureInvalid`.
    pub(crate) fn read_text(&mut self, entry: impl Read) -> Result<String, CoreError> {
        String::from_utf8(self.read(entry, MAX_XML_BYTES)?)
            .map_err(|_| CoreError::new(ErrorCode::StructureInvalid, "package_read", false))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entry_at_the_limit_passes_and_one_byte_more_is_refused() {
        let mut budget = Budget { left: 100 };
        assert_eq!(budget.read(&[7_u8; 10][..], 10).unwrap().len(), 10);
        let error = budget.read(&[7_u8; 11][..], 10).unwrap_err();
        assert_eq!(error.code, ErrorCode::SizeLimitExceeded);
        assert_eq!(error.expected.as_deref(), Some("10"));
    }

    #[test]
    fn the_total_is_spent_across_entries() {
        let mut budget = Budget { left: 15 };
        budget.read(&[0_u8; 10][..], 10).unwrap();
        assert_eq!(budget.read(&[0_u8; 5][..], 10).unwrap().len(), 5);
        // 합계가 바닥났다 — 한 바이트도 더 못 읽는다(길이 0 은 읽힌다).
        assert!(budget.read(&[0_u8; 0][..], 10).unwrap().is_empty());
        assert_eq!(
            budget.read(&[0_u8; 1][..], 10).unwrap_err().code,
            ErrorCode::SizeLimitExceeded
        );
    }
}
