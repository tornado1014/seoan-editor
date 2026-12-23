//! 자동 저장 · 복구: 고친 뒤 손을 멈추면 지금 판을 앱 자료 폴더 `recovery/` 에 둔다(`<프로세스>-<탭>.HLT` + `.json`).
//! 저장하거나 탭을 닫으면(저장 안 함 포함) 지운다 — 남은 것은 앱이 비정상으로 끝난 문서뿐이라 다음 실행 때 복구를 묻는다.
//! 앱이 둘 떠 있을 수 있다(윈도에서 파일을 더블클릭하면 새 프로세스다) — 실행마다 `<프로세스>.lock` 을 쥐고 있어, 살아 있는
//! 실행의 복구본은 묻지도 지우지도 않는다.

use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
pub struct Entry {
    /// 복구본(.HLT).
    #[serde(skip)]
    pub hlt: PathBuf,
    /// 원래 파일(새 문서면 없다).
    pub source: Option<PathBuf>,
    /// 탭 제목(파일 이름).
    pub title: String,
}

pub fn dir(app: &AppHandle) -> Option<PathBuf> {
    app.path()
        .app_data_dir()
        .ok()
        .map(|dir| dir.join("recovery"))
}

/// 이 실행 · 이 탭의 이름(다음 실행의 같은 탭 이름과 겹치지 않게 프로세스 번호를 붙인다).
pub fn key(label: &str) -> String {
    format!("{}-{label}", std::process::id())
}

/// 복구본을 둔다(옆 임시 파일에 다 쓴 뒤 바꿔 끼운다 — 쓰다 끊겨도 앞 복구본이 남는다).
pub fn store(dir: &Path, key: &str, current: &Path, entry: &Entry) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let hlt = dir.join(format!("{key}.HLT"));
    let temporary = dir.join(format!("{key}.HLT.tmp"));
    std::fs::copy(current, &temporary)?;
    // 복구본은 이 앱만 읽는다 — 저장한 파일과 달리 나만 읽게 둔다.
    #[cfg(unix)]
    let _ = std::fs::set_permissions(
        &temporary,
        std::os::unix::fs::PermissionsExt::from_mode(0o600),
    );
    std::fs::rename(&temporary, &hlt)?;
    std::fs::write(dir.join(format!("{key}.json")), serde_json::to_vec(entry)?)
}

pub fn remove(dir: &Path, key: &str) {
    for extension in ["HLT", "json", "HLT.tmp"] {
        let _ = std::fs::remove_file(dir.join(format!("{key}.{extension}")));
    }
}

/// 연 복구본을 이 탭의 이름으로 옮긴다 — 저장하거나 탭을 닫을 때까지 남겨 둔다(그 전에 앱이 또 끝나면 다음 실행이 다시 묻는다).
/// 설명을 먼저 베끼고 복구본을 옮긴다: 어디서 끊겨도 한쪽 이름에는 둘이 다 있다. 못 옮기면 옛 이름 그대로 남는다.
pub fn adopt(dir: &Path, from: &str, to: &str) -> std::io::Result<()> {
    if from == to {
        return Ok(());
    }
    let at = |key: &str, extension: &str| dir.join(format!("{key}.{extension}"));
    std::fs::copy(at(from, "json"), at(to, "json"))?;
    std::fs::rename(at(from, "HLT"), at(to, "HLT")).inspect_err(|_| {
        let _ = std::fs::remove_file(at(to, "json"));
    })?;
    let _ = std::fs::remove_file(at(from, "json"));
    Ok(())
}

/// 이 실행의 표(`<프로세스>.lock`)를 앱이 끝날 때까지 쥔다. 복구를 묻기 전에 부른다.
pub fn hold(app: &AppHandle) {
    static HELD: std::sync::OnceLock<Option<File>> = std::sync::OnceLock::new();
    if let Some(dir) = dir(app) {
        HELD.get_or_init(|| {
            set_aside(&dir, std::process::id());
            claim(&dir, std::process::id())
        });
    }
}

/// 이 실행이 아직 아무것도 두지 않았는데 이 프로세스 번호로 남은 복구본은, 번호가 같던 지난 실행의 것이다(번호는 다시 쓰인다 —
/// 윈도에서 특히 잦다). 그대로 두면 묻지도 않고 이 실행의 저장 · 탭 닫기가 지운다 — 다른 이름으로 옮겨 남긴다.
fn set_aside(dir: &Path, pid: u32) {
    let mine = format!("{pid}-");
    for path in std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|item| item.path())
    {
        let from = path.file_stem().unwrap_or_default().to_string_lossy();
        if let Some(label) = from.strip_prefix(&mine)
            && path.extension().is_some_and(|ext| ext == "json")
            && path.with_extension("HLT").is_file()
        {
            let to = (1..)
                .map(|n| format!("{pid}_{n}-{label}"))
                .find(|to| !dir.join(format!("{to}.HLT")).exists())
                .expect("unbounded");
            let _ = adopt(dir, &from, &to);
        }
    }
}

/// 표를 만들어 잠근다(죽은 실행의 표는 치운다). 잠금은 프로세스가 어떻게 끝나도 운영체제가 놓고, 프로세스 번호가 다시 쓰여도
/// 헷갈리지 않는다. 잠글 수 없는 곳이면 `None` — 표가 없는 복구본은 지난 실행의 것으로 친다(이 표가 없던 옛 앱과 같다).
fn claim(dir: &Path, pid: u32) -> Option<File> {
    std::fs::create_dir_all(dir).ok()?;
    let mine = dir.join(format!("{pid}.lock"));
    for other in std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|item| item.path())
    {
        if other.extension().is_some_and(|ext| ext == "lock")
            && other != mine
            && let Ok(file) = File::open(&other)
            && file.try_lock().is_ok()
        {
            let _ = std::fs::remove_file(&other);
        }
    }
    for _ in 0..50 {
        let file = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&mine)
            .ok()?;
        match file.try_lock() {
            // 만들고 잠그는 사이에 다른 실행이 죽은 표로 보고 치웠으면 다시 만든다.
            Ok(()) if mine.exists() => return Some(file),
            Ok(()) | Err(TryLockError::WouldBlock) => {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            Err(TryLockError::Error(_)) => return None,
        }
    }
    None
}

/// 이 복구본을 둔 실행이 아직 떠 있는가(그 표를 누가 쥐고 있다).
fn owner_alive(entry: &Path) -> bool {
    let name = entry.file_name().unwrap_or_default().to_string_lossy();
    let owner = name.split('-').next().unwrap_or_default();
    File::open(entry.with_file_name(format!("{owner}.lock")))
        .is_ok_and(|file| matches!(file.try_lock(), Err(TryLockError::WouldBlock)))
}

/// 다른 실행이 남긴 복구본(설명 · 복구본이 다 있는 것만 · 아직 떠 있는 실행의 것은 뺀다).
pub fn leftovers(dir: &Path, pid: u32) -> Vec<Entry> {
    let mine = format!("{pid}-");
    let mut out: Vec<Entry> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|item| item.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .filter(|path| {
            !path
                .file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with(&mine))
        })
        .filter(|path| !owner_alive(path))
        .filter_map(|path| {
            let mut entry: Entry = serde_json::from_slice(&std::fs::read(&path).ok()?).ok()?;
            entry.hlt = path.with_extension("HLT");
            entry.hlt.is_file().then_some(entry)
        })
        .collect();
    out.sort_by(|a, b| a.hlt.cmp(&b.hlt));
    out
}

/// 이 경로가 복구본인가(열 때 원래 파일 대신 「다른 이름으로」 저장하게 한다).
pub fn entry_of(app: &AppHandle, path: &Path) -> Option<Entry> {
    let dir = dir(app)?;
    if path.parent()? != dir {
        return None;
    }
    let mut entry: Entry =
        serde_json::from_slice(&std::fs::read(path.with_extension("json")).ok()?).ok()?;
    entry.hlt = path.to_path_buf();
    Some(entry)
}

/// 저장했거나 탭을 닫았다 — 그 탭 복구본은 필요 없다.
pub fn discard(app: &AppHandle, label: &str) {
    if let Some(dir) = dir(app) {
        remove(&dir, &key(label));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("seoan-recovery-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    fn entry(title: &str) -> Entry {
        Entry {
            hlt: PathBuf::new(),
            source: Some(PathBuf::from("/d/명세서.HLT")),
            title: title.into(),
        }
    }

    /// 연 복구본은 지우지 않고 이 탭의 이름으로 옮긴다 — 저장하기 전에 또 끝나면 다음 실행이 다시 묻는다.
    #[test]
    fn an_opened_copy_moves_to_this_tab_and_is_offered_again_after_a_crash() {
        let root = scratch("adopt");
        let dir = root.join("recovery");
        let current = root.join("v3.HLT");
        std::fs::write(&current, b"HLT").unwrap();
        store(&dir, "1-main", &current, &entry("지난 실행")).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(dir.join("1-main.HLT")).unwrap();
            assert_eq!(mode.permissions().mode() & 0o777, 0o600);
        }
        adopt(&dir, "1-main", "2-doc-4").unwrap();
        // 이 실행(2)에서는 묻지 않고, 이 실행이 또 비정상으로 끝나면 다음 실행(3)이 묻는다.
        assert!(leftovers(&dir, 2).is_empty());
        let again = leftovers(&dir, 3);
        assert_eq!(again.len(), 1);
        assert_eq!(again[0].title, "지난 실행");
        assert_eq!(std::fs::read(&again[0].hlt).unwrap(), b"HLT");
        // 저장 · 닫기(그 탭 이름을 지운다) 뒤에는 아무것도 안 남는다.
        remove(&dir, "2-doc-4");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        // 못 옮기면 옛 이름 그대로 남는다(그 이름이 폴더라 복구본을 못 옮긴다).
        store(&dir, "1-main", &current, &entry("지난 실행")).unwrap();
        std::fs::create_dir_all(dir.join("2-main.HLT/막힘")).unwrap();
        assert!(adopt(&dir, "1-main", "2-main").is_err());
        assert_eq!(leftovers(&dir, 2).len(), 1);
        assert!(!dir.join("2-main.json").exists());
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// 떠 있는 다른 실행의 복구본은 묻지 않는다(묻고 「버리기」를 누르면 그쪽 안전 사본이 사라진다). 끝난 실행의 것은 묻는다.
    #[test]
    fn copies_of_a_running_app_are_not_offered() {
        let root = scratch("lock");
        let dir = root.join("recovery");
        let current = root.join("v3.HLT");
        std::fs::write(&current, b"HLT").unwrap();
        store(&dir, "1-main", &current, &entry("떠 있는 실행")).unwrap();
        // 표가 없으면(옛 앱) 지난 실행의 것으로 친다.
        assert_eq!(leftovers(&dir, 2).len(), 1);
        let running = claim(&dir, 1).unwrap();
        assert!(leftovers(&dir, 2).is_empty());
        // 새 실행이 표를 만들어도 떠 있는 실행의 표는 치우지 않는다.
        let new = claim(&dir, 2).unwrap();
        assert!(dir.join("1.lock").exists());
        assert!(leftovers(&dir, 2).is_empty());
        // 그 실행이 끝나면(운영체제가 잠금을 놓는다) 표 파일이 남아 있어도 묻는다.
        drop(running);
        assert!(dir.join("1.lock").exists());
        assert_eq!(leftovers(&dir, 2).len(), 1);
        // 다음 실행이 죽은 표만 치운다.
        let _next = claim(&dir, 3).unwrap();
        assert!(!dir.join("1.lock").exists());
        assert!(dir.join("2.lock").exists() && dir.join("3.lock").exists());
        assert_eq!(leftovers(&dir, 3).len(), 1);
        drop(new);
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// 프로세스 번호가 같던 지난 실행의 복구본도 묻는다 — 이 실행이 제 것으로 알고 저장 · 닫기 때 지우지 않는다.
    #[test]
    fn copies_of_a_dead_run_with_the_same_process_number_survive() {
        let root = scratch("reused");
        let dir = root.join("recovery");
        let current = root.join("v3.HLT");
        for title in ["첫 실행", "둘째 실행"] {
            std::fs::write(&current, title).unwrap();
            store(&dir, "7-main", &current, &entry(title)).unwrap();
            set_aside(&dir, 7);
            let _running = claim(&dir, 7).unwrap();
            // 이 실행의 첫 탭을 저장하거나 닫는다.
            remove(&dir, "7-main");
        }
        let found: Vec<(String, String)> = leftovers(&dir, 7)
            .into_iter()
            .map(|entry| (entry.title, std::fs::read_to_string(entry.hlt).unwrap()))
            .collect();
        let both = ["첫 실행", "둘째 실행"].map(|title| (title.to_string(), title.to_string()));
        assert_eq!(found, both);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn stores_lists_other_runs_only_and_removes() {
        let root = std::env::temp_dir().join(format!("seoan-recovery-{}", std::process::id()));
        let dir = root.join("recovery");
        let current = root.join("v3.HLT");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(&current, b"HLT").unwrap();
        store(&dir, "1-main", &current, &entry("지난 실행")).unwrap();
        store(&dir, "2-doc-1", &current, &entry("이 실행")).unwrap();
        // 설명만 남고 복구본이 없는 것은 뺀다.
        std::fs::write(
            dir.join("3-main.json"),
            serde_json::to_vec(&entry("깨짐")).unwrap(),
        )
        .unwrap();
        let found = leftovers(&dir, 2);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].title, "지난 실행");
        assert_eq!(found[0].hlt, dir.join("1-main.HLT"));
        assert_eq!(std::fs::read(&found[0].hlt).unwrap(), b"HLT");
        remove(&dir, "1-main");
        assert!(leftovers(&dir, 2).is_empty());
        assert!(!dir.join("1-main.HLT").exists());
        std::fs::remove_dir_all(&root).unwrap();
    }
}
