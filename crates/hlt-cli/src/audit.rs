//! 감사 로그: 실행한 명령마다 한 줄(JSON)을 덧붙인다 — 에이전트가 미공개 문서에 무엇을 했는지 되짚는 기록.
//! 싣는 것은 인자 · 결과 · 걸린 시간뿐이다(문서 본문 없음). 기록 실패는 명령을 실패시키지 않는다.
//! 자리: 앱의 `editor.log` 와 같은 폴더의 `cli-audit.jsonl`. `SEOAN_AUDIT_LOG=<경로>` 로 옮기고 `off` 로 끈다.

use std::{
    io::Write,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

const APP_ID: &str = "io.github.tornado1014.seoan";
const FILE_NAME: &str = "cli-audit.jsonl";
/// 이보다 크면 `.1` 로 한 번 돌린다(옛 `.1` 은 덮인다).
const ROTATE_BYTES: u64 = 2 * 1024 * 1024;

/// stdout 에 쓴 봉투에서 기록에 필요한 것만 읽는다.
#[derive(Deserialize, Default)]
pub(crate) struct Outcome {
    command: Option<String>,
    ok: Option<bool>,
    error: Option<OutcomeError>,
}

#[derive(Deserialize)]
struct OutcomeError {
    code: String,
}

impl Outcome {
    /// 마지막 줄이 봉투다(없거나 JSON 이 아니면 빈 결과).
    pub(crate) fn from_stdout(seen: &[u8]) -> Self {
        seen.split(|byte| *byte == b'\n')
            .rev()
            .find(|line| !line.is_empty())
            .and_then(|line| serde_json::from_slice(line).ok())
            .unwrap_or_default()
    }
}

#[derive(Serialize)]
struct Line<'a> {
    /// 유닉스 시각(초).
    // ponytail: 사람이 읽는 날짜 꼴은 아니다(`date -r <ts>`) — 필요해지면 ISO 8601 로.
    ts: u64,
    pid: u32,
    command: Option<&'a str>,
    argv: &'a [String],
    ok: Option<bool>,
    code: Option<&'a str>,
    exit: u8,
    ms: u64,
    cwd: Option<String>,
}

fn default_dir() -> Option<PathBuf> {
    let var = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty());
    if cfg!(target_os = "macos") {
        Some(
            PathBuf::from(var("HOME")?)
                .join("Library/Logs")
                .join(APP_ID),
        )
    } else if cfg!(windows) {
        Some(
            PathBuf::from(var("LOCALAPPDATA")?)
                .join(APP_ID)
                .join("logs"),
        )
    } else {
        let data = var("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| Some(PathBuf::from(var("HOME")?).join(".local/share")))?;
        Some(data.join(APP_ID).join("logs"))
    }
}

fn log_path() -> Option<PathBuf> {
    match std::env::var_os("SEOAN_AUDIT_LOG") {
        Some(value) if value == "off" => None,
        Some(value) if !value.is_empty() => Some(PathBuf::from(value)),
        _ => Some(default_dir()?.join(FILE_NAME)),
    }
}

fn append(path: &Path, line: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    if std::fs::metadata(path).is_ok_and(|metadata| metadata.len() > ROTATE_BYTES) {
        let mut rotated = path.as_os_str().to_owned();
        rotated.push(".1");
        std::fs::rename(path, rotated)?;
    }
    let mut options = std::fs::OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    // 한 번의 쓰기로 줄 하나(여러 실행이 같이 덧붙여도 줄이 섞이지 않게).
    options.open(path)?.write_all(line)
}

pub(crate) fn record(argv: &[String], exit: u8, outcome: &Outcome, elapsed: Duration) {
    let Some(path) = log_path() else {
        return;
    };
    let line = Line {
        ts: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_secs()),
        pid: std::process::id(),
        command: outcome.command.as_deref(),
        argv,
        ok: outcome.ok,
        code: outcome.error.as_ref().map(|error| error.code.as_str()),
        exit,
        ms: u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX),
        cwd: std::env::current_dir()
            .ok()
            .map(|dir| dir.to_string_lossy().into_owned()),
    };
    if let Ok(mut bytes) = serde_json::to_vec(&line) {
        bytes.push(b'\n');
        let _ = append(&path, &bytes);
    }
}
