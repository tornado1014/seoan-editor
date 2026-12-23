//! 이전 판 보관: 저장이 있는 파일을 덮기 직전에 그 파일을 앱 자료 폴더 `history/<이름>-<경로 표>/<시각>.<원래 확장자>` 로 복사한다.
//! 확장자를 지키는 까닭: 여는 쪽(`EditorSession::open`)이 확장자로 형식을 가른다 — 최종본(.fin)을 `.HLT` 로 두면 못 연다.
//! 파일마다 최근 N개(설정 `history_keep`)만, 그리고 `history_days`(기본 30일)가 지난 판은 지운다. 「파일 › 이전 판…」이 목록을 보이고, 고른 판은 새 탭에 이름 없는 문서로 연다.

use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::{AppHandle, Manager};

#[derive(Serialize, Debug, PartialEq)]
pub struct Kept {
    pub path: PathBuf,
    /// `YYYY-MM-DD HH:MM:SS`.
    pub saved: String,
    pub size: u64,
}

pub fn root(app: &AppHandle) -> Option<PathBuf> {
    app.path()
        .app_data_dir()
        .ok()
        .map(|dir| dir.join("history"))
}

/// 경로 표(FNV-1a 64 → 16진 8자): 이름이 같은 다른 폴더의 파일과 섞이지 않게. 실행 · 판이 바뀌어도 같은 값이어야 한다
/// (`DefaultHasher` 는 판마다 달라질 수 있다).
fn path_tag(path: &Path) -> String {
    let hash = path
        .to_string_lossy()
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
    format!("{:08x}", hash >> 32)
}

/// 이 파일의 보관 폴더.
pub fn folder(root: &Path, path: &Path) -> PathBuf {
    let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let stem = absolute
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    root.join(format!("{stem}-{}", path_tag(&absolute)))
}

/// 보관하는 형식(여는 쪽이 아는 것) — 폴더의 `source.txt` 는 뺀다.
const KINDS: [&str; 4] = ["hlt", "fin", "hlz", "dta"];

/// 이 파일의 보관본 확장자 = 그 파일의 것(대소문자 그대로). 모르는 형식이면 옛 그대로 `HLT`.
fn kind(path: &Path) -> &str {
    path.extension()
        .and_then(|ext| ext.to_str())
        .filter(|ext| KINDS.iter().any(|known| ext.eq_ignore_ascii_case(known)))
        .unwrap_or("HLT")
}

/// 덮기 직전: `path` 가 있으면 보관하고 `keep` 개를 넘는 오래된 판을 지운다. 없는 파일이면 아무것도 안 한다.
/// 가장 새 보관본과 내용이 같으면 복사하지 않고 그 이름(시각)만 새로 고친다 — 고치지 않고 거듭 저장해도 옛 판이 밀려나지 않게.
pub fn keep(root: &Path, path: &Path, keep: usize, stamp: &str) -> std::io::Result<()> {
    if !path.is_file() {
        return Ok(());
    }
    let folder = folder(root, path);
    std::fs::create_dir_all(&folder)?;
    std::fs::write(folder.join("source.txt"), path.to_string_lossy().as_bytes())?;
    // 같은 초에 두 번 저장해도 덮지 않는다 — 번호를 늘 붙여 글자 차례 = 시간 차례를 지킨다(번호는 확장자가 달라도 겹치지 않게).
    let kept = versions(&folder);
    let taken: Vec<PathBuf> = kept.iter().map(|kept| kept.with_extension("")).collect();
    let target = (0..)
        .map(|n| folder.join(format!("{stamp}-{n:03}")))
        .find(|name| !taken.contains(name))
        .expect("unbounded")
        .with_extension(kind(path));
    match kept.first() {
        Some(newest) if same_bytes(newest, path).unwrap_or(false) => {
            std::fs::rename(newest, target)?
        }
        _ => {
            std::fs::copy(path, target)?;
        }
    }
    for old in versions(&folder).into_iter().skip(keep.max(1)) {
        let _ = std::fs::remove_file(old);
    }
    Ok(())
}

/// 두 파일의 내용이 같은가(크기부터 본다 · 큰 문서도 조금씩 읽는다).
fn same_bytes(a: &Path, b: &Path) -> std::io::Result<bool> {
    use std::io::Read;
    let (mut a, mut b) = (std::fs::File::open(a)?, std::fs::File::open(b)?);
    if a.metadata()?.len() != b.metadata()?.len() {
        return Ok(false);
    }
    let (mut left, mut right) = (vec![0; 1 << 16], vec![0; 1 << 16]);
    loop {
        let read = a.read(&mut left)?;
        if read == 0 {
            return Ok(true);
        }
        b.read_exact(&mut right[..read])?;
        if left[..read] != right[..read] {
            return Ok(false);
        }
    }
}

/// `days` 일이 지난 판을 모든 파일 폴더에서 지운다(이름의 시각으로 잰다 · 빈 폴더도 치운다). 앱을 켤 때와 저장할 때 부른다.
pub fn prune_older_than(root: &Path, days: u32, now: chrono::NaiveDateTime) {
    let cutoff = now - chrono::Duration::days(i64::from(days));
    for folder in std::fs::read_dir(root).into_iter().flatten().flatten() {
        let folder = folder.path();
        if !folder.is_dir() {
            continue;
        }
        for kept in versions(&folder) {
            let saved = kept
                .file_stem()
                .and_then(|stem| stem.to_str())
                .and_then(|stem| stem.get(0..15))
                .and_then(|stamp| {
                    chrono::NaiveDateTime::parse_from_str(stamp, "%Y%m%d-%H%M%S").ok()
                });
            if saved.is_some_and(|saved| saved < cutoff) {
                let _ = std::fs::remove_file(kept);
            }
        }
        if versions(&folder).is_empty() {
            let _ = std::fs::remove_file(folder.join("source.txt"));
            let _ = std::fs::remove_dir(&folder);
        }
    }
}

/// 보관한 판(새것부터). 이름 = 시각이라 글자 차례가 시간 차례다.
fn versions(folder: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| KINDS.iter().any(|known| ext.eq_ignore_ascii_case(known)))
        })
        .collect();
    found.sort();
    found.reverse();
    found
}

/// 이 파일의 보관 판 목록(새것부터).
pub fn list(root: &Path, path: &Path) -> Vec<Kept> {
    versions(&folder(root, path))
        .into_iter()
        .map(|kept| {
            // 옛 앱은 최종본도 `.HLT` 로 두어 열 수 없었다 — 폴더 하나는 파일 하나의 것이라 그 파일의 확장자로 바로잡는다.
            let named = kept.with_extension(kind(path));
            if !kept
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case(kind(path)))
                && std::fs::rename(&kept, &named).is_ok()
            {
                named
            } else {
                kept
            }
        })
        .map(|kept| {
            let stem = kept
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
                .unwrap_or_default();
            Kept {
                saved: readable(&stem),
                size: std::fs::metadata(&kept).map(|meta| meta.len()).unwrap_or(0),
                path: kept,
            }
        })
        .collect()
}

/// `20261024-153012-000` → `2026-10-24 15:30:12`.
fn readable(stem: &str) -> String {
    let digits: String = stem.chars().take(15).collect();
    match (
        digits.get(0..4),
        digits.get(4..6),
        digits.get(6..8),
        digits.get(9..11),
        digits.get(11..13),
        digits.get(13..15),
    ) {
        (Some(y), Some(mo), Some(d), Some(h), Some(mi), Some(s)) => {
            format!("{y}-{mo}-{d} {h}:{mi}:{s}")
        }
        _ => stem.to_string(),
    }
}

pub fn stamp_now() -> String {
    chrono::Local::now().format("%Y%m%d-%H%M%S").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("seoan-history-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn keeps_newest_n_and_lists_newest_first() {
        let dir = scratch("keep");
        let file = dir.join("명세서.HLT");
        let root = dir.join("history");
        for (n, stamp) in [
            "20261024-100000",
            "20261024-110000",
            "20261024-120000",
            "20261024-130000",
        ]
        .iter()
        .enumerate()
        {
            std::fs::write(&file, vec![b'x'; n + 1]).unwrap();
            keep(&root, &file, 3, stamp).unwrap();
        }
        let kept = list(&root, &file);
        assert_eq!(kept.len(), 3);
        assert_eq!(kept[0].saved, "2026-10-24 13:00:00");
        assert_eq!(kept[0].size, 4);
        assert_eq!(kept[2].saved, "2026-10-24 11:00:00");
        assert_eq!(
            std::fs::read_to_string(folder(&root, &file).join("source.txt")).unwrap(),
            file.to_string_lossy()
        );
    }

    #[test]
    fn same_second_does_not_overwrite_and_missing_file_is_skipped() {
        let dir = scratch("same");
        let file = dir.join("a.HLT");
        let root = dir.join("history");
        keep(&root, &file, 5, "20261024-100000").unwrap();
        assert!(list(&root, &file).is_empty());
        std::fs::write(&file, b"1").unwrap();
        keep(&root, &file, 5, "20261024-100000").unwrap();
        std::fs::write(&file, b"22").unwrap();
        keep(&root, &file, 5, "20261024-100000").unwrap();
        let kept = list(&root, &file);
        assert_eq!(
            kept.iter().map(|kept| kept.size).collect::<Vec<_>>(),
            [2, 1]
        );
    }

    #[test]
    fn versions_older_than_the_limit_are_pruned_everywhere() {
        let dir = scratch("prune");
        let root = dir.join("history");
        let (a, b) = (dir.join("a.HLT"), dir.join("b.HLT"));
        std::fs::write(&a, b"a").unwrap();
        std::fs::write(&b, b"b").unwrap();
        keep(&root, &a, 10, "20260901-120000").unwrap();
        keep(&root, &a, 10, "20261001-120000").unwrap();
        keep(&root, &b, 10, "20260920-120000").unwrap();
        let now =
            chrono::NaiveDateTime::parse_from_str("20261024-120000", "%Y%m%d-%H%M%S").unwrap();
        prune_older_than(&root, 30, now);
        assert_eq!(list(&root, &a).len(), 1);
        assert_eq!(list(&root, &a)[0].saved, "2026-10-01 12:00:00");
        // 판이 다 지워진 파일의 폴더는 치운다.
        assert!(list(&root, &b).is_empty());
        assert!(!folder(&root, &b).exists());
        // 딱 30일 된 판은 남는다(지난 것만 지운다).
        keep(&root, &b, 10, "20260924-120000").unwrap();
        prune_older_than(&root, 30, now);
        assert_eq!(list(&root, &b).len(), 1);
    }

    /// 고치지 않고 거듭 저장해도 서로 다른 옛 판이 밀려나지 않는다 — 같은 내용은 한 판으로 두고 시각만 새로 적는다.
    #[test]
    fn saving_the_same_content_again_does_not_push_out_earlier_versions() {
        let dir = scratch("repeat");
        let file = dir.join("명세서.HLT");
        let root = dir.join("history");
        for n in 0..10 {
            std::fs::write(&file, format!("고친 판 {n}")).unwrap();
            keep(&root, &file, 10, &format!("20261024-1{n}0000")).unwrap();
        }
        for n in 0..10 {
            keep(&root, &file, 10, &format!("20261025-1{n}0000")).unwrap();
        }
        // 같은 초에 한 번 더.
        keep(&root, &file, 10, "20261025-190000").unwrap();
        let kept = list(&root, &file);
        let texts: Vec<String> = kept
            .iter()
            .map(|kept| std::fs::read_to_string(&kept.path).unwrap())
            .collect();
        let expected: Vec<String> = (0..10).rev().map(|n| format!("고친 판 {n}")).collect();
        assert_eq!(texts, expected);
        assert_eq!(kept[0].saved, "2026-10-25 19:00:00");
        assert_eq!(kept[1].saved, "2026-10-24 18:00:00");
        // 크기가 같아도 내용이 다르면 새 판이다.
        std::fs::write(&file, "고친 판 X").unwrap();
        keep(&root, &file, 10, "20261026-100000").unwrap();
        assert_eq!(list(&root, &file)[1].saved, "2026-10-25 19:00:00");
    }

    /// 실제 저장 차례(남기고 덮기)로: 고친 문서를 거듭 저장해도 쓴 바이트가 같아 이전 판은 둘(고치기 전 · 고친 뒤)뿐이다.
    #[test]
    fn repeated_saves_of_an_edited_document_keep_one_copy_of_it() {
        let dir = scratch("resave");
        let root = dir.join("history");
        let file = dir.join("의견서.HLT");
        hlt_core::save_new_opinion_as_new(&file, hlt_core::WriteOptions::default()).unwrap();
        let original = std::fs::read(&file).unwrap();
        let mut session = hlt_core::EditorSession::open(&file).unwrap();
        let body = session.paragraphs()[1].id.clone();
        session.replace_text(&body, "고친 글").unwrap();
        for n in 0..4 {
            keep(&root, &file, 10, &format!("20261024-1{n}0000")).unwrap();
            session.save_over(&file).unwrap();
        }
        let kept = list(&root, &file);
        assert_eq!(kept.len(), 2);
        assert_eq!(std::fs::read(&kept[1].path).unwrap(), original);
    }

    /// 최종본의 이전 판은 `.fin` 으로 두고 그대로 연다 · 옛 앱이 `.HLT` 로 둔 것도 목록을 볼 때 바로잡는다.
    #[test]
    fn a_final_version_keeps_its_own_extension_and_opens() {
        let dir = scratch("fin");
        let root = dir.join("history");
        let hlt = dir.join("명세서.HLT");
        hlt_core::save_new_specification(&hlt, hlt_core::SpecKind::Patent, Default::default())
            .unwrap();
        let export = |app_time: &str| {
            hlt_core::export_fin_path(
                &hlt,
                &hlt_core::KipoExportOptions::default(),
                &hlt_core::FinExportOptions {
                    hlz_name: "명세서.hlz".into(),
                    app_date: "2026-10-24".into(),
                    app_time: app_time.into(),
                    image_time: "2026:10:24 10:00:00".into(),
                    amendments: Vec::new(),
                },
            )
            .unwrap()
            .fin
        };
        let finals = ["1792800000", "1792800001", "1792800002"].map(export);
        let fin = dir.join("최종본.fin");
        // 옛 앱이 남긴 보관본: 최종본인데 이름은 `.HLT`.
        let folder = folder(&root, &fin);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("20261024-100000-000.HLT"), &finals[0]).unwrap();
        // 같은 초에 새로 남겨도 번호가 겹치지 않는다.
        std::fs::write(&fin, &finals[1]).unwrap();
        keep(&root, &fin, 10, "20261024-100000").unwrap();
        std::fs::write(&fin, &finals[2]).unwrap();
        keep(&root, &fin, 10, "20261024-110000").unwrap();
        let names: Vec<String> = list(&root, &fin)
            .iter()
            .map(|kept| {
                kept.path
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        assert_eq!(
            names,
            [
                "20261024-110000-000.fin",
                "20261024-100000-001.fin",
                "20261024-100000-000.fin"
            ]
        );
        for (kept, bytes) in list(&root, &fin).iter().zip(finals.iter().rev()) {
            assert_eq!(&std::fs::read(&kept.path).unwrap(), bytes);
            assert!(hlt_core::EditorSession::open(&kept.path).is_ok());
        }
        // 날수로 치우기도 `.fin` 을 본다.
        let now =
            chrono::NaiveDateTime::parse_from_str("20261224-120000", "%Y%m%d-%H%M%S").unwrap();
        prune_older_than(&root, 30, now);
        assert!(!folder.exists());
    }

    #[test]
    fn same_name_in_other_folder_is_separate() {
        let dir = scratch("tag");
        let root = dir.join("history");
        assert_ne!(
            folder(&root, &dir.join("x/a.HLT")),
            folder(&root, &dir.join("y/a.HLT"))
        );
        assert_eq!(
            folder(&root, &dir.join("x/a.HLT")),
            folder(&root, &dir.join("x/a.HLT"))
        );
    }
}
