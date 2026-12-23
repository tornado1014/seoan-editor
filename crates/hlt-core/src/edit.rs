use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::{CoreError, ErrorCode, error::safe_source};

const MAX_OPERATIONS: usize = 500;
const MAX_REPLACEMENT_UTF8_BYTES: usize = 4 * 1024 * 1024;

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ParagraphTextEdit {
    pub paragraph_id: String,
    pub expected_text_sha256: String,
    pub replacement: String,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExactTextEditRequest {
    #[serde(with = "crate::serde_u64::as_string")]
    #[cfg_attr(feature = "schema", schemars(with = "String"))]
    pub expected_revision: u64,
    pub operations: Vec<ParagraphTextEdit>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EditDecisionStatus {
    Ready,
    Skipped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EditSkipReason {
    ParagraphNotFound,
    DuplicateParagraphId,
    PreviewTruncated,
    HiddenControlsUnsupported,
    SourceMismatch,
    Cp949Unrepresentable,
    ImageMarkerChanged,
    NoChange,
    PlainCodeUnavailable,
    CharSpanInvalid,
    SectionAnchorUnsupported,
    AutomaticBreakMismatch,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EditDecision {
    pub paragraph_id: String,
    pub status: EditDecisionStatus,
    pub reason: Option<EditSkipReason>,
    pub source_text_sha256: Option<String>,
    pub replacement_sha256: String,
    #[serde(with = "crate::serde_u64::option")]
    pub source_bytes: Option<u64>,
    #[serde(with = "crate::serde_u64::option")]
    pub replacement_bytes: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EditPlan {
    pub source: String,
    #[serde(with = "crate::serde_u64::as_string")]
    pub base_revision: u64,
    pub operation_count: u16,
    pub ready: u16,
    pub skipped: u16,
    pub decisions: Vec<EditDecision>,
}

pub fn document_revision(sha256: &str) -> Result<u64, CoreError> {
    if sha256.len() != 64 || !sha256.bytes().all(|value| value.is_ascii_hexdigit()) {
        return Err(CoreError::new(
            ErrorCode::ConversionFailed,
            "edit_revision",
            false,
        ));
    }
    u64::from_str_radix(&sha256[..16], 16)
        .map_err(|_| CoreError::new(ErrorCode::ConversionFailed, "edit_revision", false))
}

pub(crate) fn validate_request_bounds(
    source: &Path,
    request: &ExactTextEditRequest,
) -> Result<(), CoreError> {
    let replacement_bytes = request
        .operations
        .iter()
        .try_fold(0_usize, |total, operation| {
            total.checked_add(operation.replacement.len())
        });
    if request.operations.len() > MAX_OPERATIONS
        || replacement_bytes.is_none_or(|value| value > MAX_REPLACEMENT_UTF8_BYTES)
    {
        let source_name = source
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("input.HLT");
        let mut error = CoreError::new(ErrorCode::ResourceTooLarge, "edit_operations", false);
        error.source = safe_source(source_name);
        error.expected = Some(format!(
            "operations<={MAX_OPERATIONS},replacement_utf8_bytes<={MAX_REPLACEMENT_UTF8_BYTES}"
        ));
        return Err(error);
    }
    Ok(())
}
