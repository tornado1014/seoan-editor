//! 감사 로그: 실행한 명령마다 한 줄(JSON). 문서 본문은 싣지 않는다.

use std::{path::Path, process::Command};

use serde_json::Value;

fn cli(log: Option<&Path>, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_hlt-cli"));
    command.args(args);
    match log {
        Some(path) => command.env("SEOAN_AUDIT_LOG", path),
        None => command.env_remove("SEOAN_AUDIT_LOG"),
    };
    command
}

fn lines(path: &Path) -> Vec<Value> {
    std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

#[test]
fn each_run_appends_one_line_with_the_outcome() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("deep/cli-audit.jsonl");
    assert!(cli(Some(&log), &["version"]).status().unwrap().success());
    cli(Some(&log), &["inspct", "문서.HLT"]).output().unwrap();

    let lines = lines(&log);
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0]["command"], "version");
    assert_eq!(lines[0]["ok"], true);
    assert_eq!(lines[0]["exit"], 0);
    assert_eq!(lines[0]["code"], Value::Null);
    assert_eq!(lines[1]["command"], "help");
    assert_eq!(lines[1]["ok"], false);
    assert_eq!(lines[1]["exit"], 64);
    assert_eq!(lines[1]["code"], "verification_failed");
    assert_eq!(lines[1]["argv"], serde_json::json!(["inspct", "문서.HLT"]));
    for line in &lines {
        assert!(line["ts"].as_u64().unwrap() > 1_700_000_000);
        assert!(line["pid"].as_u64().unwrap() > 0);
        assert!(line["ms"].is_u64());
        assert!(line["cwd"].is_string());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&log).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}

#[test]
fn off_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mut command = cli(Some(Path::new("off")), &["version"]);
    assert!(command.current_dir(dir.path()).status().unwrap().success());
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn a_log_past_two_megabytes_is_rotated_once() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("cli-audit.jsonl");
    std::fs::write(&log, vec![b'\n'; 2 * 1024 * 1024 + 1]).unwrap();
    cli(Some(&log), &["version"]).status().unwrap();
    assert_eq!(lines(&log).len(), 1);
    let rotated = dir.path().join("cli-audit.jsonl.1");
    assert_eq!(
        std::fs::metadata(rotated).unwrap().len(),
        2 * 1024 * 1024 + 1
    );
}

#[test]
fn an_unwritable_log_does_not_fail_the_command() {
    let dir = tempfile::tempdir().unwrap();
    // 폴더 자리에 파일이 있어 로그를 만들 수 없다.
    std::fs::write(dir.path().join("blocked"), b"x").unwrap();
    let log = dir.path().join("blocked/cli-audit.jsonl");
    assert!(cli(Some(&log), &["version"]).status().unwrap().success());
}

#[cfg(target_os = "macos")]
#[test]
fn the_default_place_is_beside_the_editor_log() {
    let home = tempfile::tempdir().unwrap();
    let mut command = cli(None, &["version"]);
    assert!(command.env("HOME", home.path()).status().unwrap().success());
    let log = home
        .path()
        .join("Library/Logs/io.github.tornado1014.seoan/cli-audit.jsonl");
    assert_eq!(lines(&log).len(), 1);
}
