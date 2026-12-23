//! `check-submission`: 앱의 「제출 전 점검」을 명령줄로 — 읽기만 한다(파일을 만들거나 고치지 않는다).

use std::{io::Write, path::Path};

use hlt_core::{CoreError, Severity, SubmitIssue};
use serde::Serialize;

use crate::{
    EXIT_OK, EXIT_VERIFY_FAILED, error_envelope, file_name, success_envelope, usage_error,
    write_envelope,
};

/// 점검 한 건 — 앱 점검 창과 같은 내용에 등급을 붙인다.
#[derive(Serialize)]
pub(crate) struct Issue {
    severity: Severity,
    #[serde(flatten)]
    issue: SubmitIssue,
}

#[derive(Serialize)]
pub(crate) struct Checks {
    /// 오류 = 접수 전에 고칠 것(매뉴얼 오류코드 · 청구항 인용).
    pub errors: usize,
    /// 경고 = 눈으로 확인할 것.
    pub warnings: usize,
    pub issues: Vec<Issue>,
}

/// 지금 판의 제출 전 점검 전부.
pub(crate) fn checks(session: &hlt_core::EditorSession) -> Checks {
    let issues: Vec<Issue> = session
        .submission_checks()
        .into_iter()
        .map(|issue| Issue {
            severity: hlt_core::severity(&issue),
            issue,
        })
        .collect();
    let errors = issues
        .iter()
        .filter(|issue| issue.severity == Severity::Error)
        .count();
    Checks {
        errors,
        warnings: issues.len() - errors,
        issues,
    }
}

fn is_opinion(session: &hlt_core::EditorSession) -> bool {
    session.document.summary.document_type_raw & 0x7fff == 7
}

#[derive(Serialize)]
struct CheckResult {
    input_source: String,
    #[serde(flatten)]
    checks: Checks,
}

/// 점검을 마치면 걸린 것이 있어도 성공(`ok: true` · 종료 0)이다 — 판정은 `errors` 로 한다.
pub(crate) fn run_check_submission(args: &[String], stdout: &mut impl Write) -> u8 {
    const COMMAND: &str = "check-submission";
    let [_, input] = args else {
        return usage_error(COMMAND, stdout);
    };
    let opened: Result<_, CoreError> = hlt_core::EditorSession::open(Path::new(input));
    let failed = opened.is_err();
    let envelope = match opened {
        Ok(mut session) => {
            // 표 칸 글 · 글자 서식을 보는 점검은 편집 모델이 있어야 한다 — 다 될 때까지 기다린다.
            let ready = session.wait_ready();
            let mut envelope = success_envelope(
                COMMAND,
                CheckResult {
                    input_source: file_name(input),
                    checks: checks(&session),
                },
            );
            if is_opinion(&session) {
                envelope
                    .warnings
                    .push("의견서라 제출파일에 못 싣는 표 · 그림이 있는지만 보았습니다.".into());
            }
            if ready.is_err() {
                envelope.warnings.push(
                    "표 칸 글과 글자 서식은 점검하지 못했습니다 — 이 파일은 편집할 수 없는 꼴입니다."
                        .into(),
                );
            }
            envelope
        }
        Err(error) => error_envelope(COMMAND, error),
    };
    if write_envelope(stdout, &envelope).is_err() || failed {
        return EXIT_VERIFY_FAILED;
    }
    EXIT_OK
}
