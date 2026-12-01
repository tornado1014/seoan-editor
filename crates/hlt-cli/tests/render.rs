//! 쪽 그림(`render`): 인쇄 PDF 와 같은 쪽 수 · 배율대로의 크기 · 빈 그림이 아님.

mod support;

use std::{path::PathBuf, process::Command};

use serde_json::Value;

/// 글꼴은 동봉하지 않는다 — 이 기계의 것을 찾고, 없으면 건너뛴다(`SEOAN_REQUIRE_LOCAL_FIXTURES=1` 이면 붉다).
fn font() -> Option<(PathBuf, &'static str)> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    let found = [
        (home.join("Library/Fonts/batang.ttc"), "1"),
        (
            PathBuf::from("/System/Library/Fonts/Supplemental/AppleGothic.ttf"),
            "0",
        ),
        (PathBuf::from("C:/Windows/Fonts/batang.ttc"), "1"),
        (
            PathBuf::from("/usr/share/fonts/truetype/nanum/NanumMyeongjo.ttf"),
            "0",
        ),
    ]
    .into_iter()
    .find(|(path, _)| path.exists());
    if found.is_none() {
        if std::env::var_os("SEOAN_REQUIRE_LOCAL_FIXTURES").is_some_and(|value| value == "1") {
            panic!("한글 글꼴이 없다");
        }
        eprintln!("건너뜀 — 한글 글꼴이 없다");
    }
    found
}

fn run(args: &[&str]) -> (i32, Value) {
    let output = Command::new(env!("CARGO_BIN_EXE_hlt-cli"))
        .args(args)
        .output()
        .unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    (
        output.status.code().unwrap(),
        serde_json::from_str(stdout.trim_end()).unwrap(),
    )
}

#[test]
fn pages_come_out_as_png_at_the_asked_scale() {
    let Some((font, index)) = font() else { return };
    let font = font.to_str().unwrap();
    let fixture = support::pct_table_fixture();
    let input = fixture.path().to_str().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let at = |name: &str| dir.path().join(name).to_str().unwrap().to_string();

    let (_, printed) = run(&[
        "print-pdf",
        input,
        &at("p.pdf"),
        "--font",
        font,
        "--font-index",
        index,
    ]);
    let page_count = printed["result"]["pages"].as_u64().unwrap();
    assert!(page_count >= 1);

    let (code, one) = run(&[
        "render",
        input,
        &at("x1"),
        "--font",
        font,
        "--font-index",
        index,
        "--scale",
        "1",
    ]);
    assert_eq!(code, 0, "{one}");
    assert_eq!(one["command"], "render");
    assert_eq!(one["result"]["pages"], page_count);
    let files = one["result"]["files"].as_array().unwrap();
    assert_eq!(files.len() as u64, page_count);

    let (_, two) = run(&[
        "render",
        input,
        &at("x2"),
        "--font",
        font,
        "--font-index",
        index,
        "--grid",
    ]);
    let doubled = &two["result"]["files"][0];
    // 기본 배율 2 = 배율 1 의 두 배(반올림 한 칸).
    for side in ["width", "height"] {
        let (small, large) = (
            files[0][side].as_i64().unwrap(),
            doubled[side].as_i64().unwrap(),
        );
        assert!((large - small * 2).abs() <= 1, "{side}: {small} → {large}");
    }
    // A4 세로(595 × 842pt) 한 쪽.
    assert_eq!(files[0]["width"], 595);
    assert!((files[0]["height"].as_i64().unwrap() - 842).abs() <= 1);

    let first = image::open(
        dir.path()
            .join("x2")
            .join(doubled["file"].as_str().unwrap()),
    )
    .unwrap()
    .to_rgba8();
    assert_eq!(u64::from(first.width()), doubled["width"].as_u64().unwrap());
    let inked = first
        .pixels()
        .filter(|pixel| pixel.0[..3] != [255, 255, 255])
        .count();
    assert!(inked > 500, "빈 쪽이다(잉크 {inked} 화소)");
    assert!(
        first.pixels().all(|pixel| pixel.0[3] == 255),
        "투명한 화소가 있다"
    );

    let grid = &two["result"]["grid"];
    let sheet = image::open(dir.path().join("x2").join(grid["file"].as_str().unwrap())).unwrap();
    let cols = grid["cols"].as_u64().unwrap() as u32;
    assert_eq!(cols as u64, page_count.min(4));
    assert_eq!(sheet.width(), 8 + cols * 328);
}

#[test]
fn one_page_can_be_picked_and_a_page_past_the_end_is_refused() {
    let Some((font, index)) = font() else { return };
    let font = font.to_str().unwrap();
    let fixture = support::pct_table_fixture();
    let input = fixture.path().to_str().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("one");
    let out = out.to_str().unwrap();

    let (code, picked) = run(&[
        "render",
        input,
        out,
        "--font",
        font,
        "--font-index",
        index,
        "--page",
        "1",
    ]);
    assert_eq!(code, 0, "{picked}");
    assert_eq!(picked["result"]["files"].as_array().unwrap().len(), 1);
    assert_eq!(picked["result"]["files"][0]["page"], 1);
    assert_eq!(std::fs::read_dir(out).unwrap().count(), 1);

    let (code, exists) = run(&["render", input, out, "--font", font, "--font-index", index]);
    assert_eq!(code, 2);
    assert_eq!(exists["error"]["code"], "output_exists");

    let far = dir.path().join("far");
    let (code, past) = run(&[
        "render",
        input,
        far.to_str().unwrap(),
        "--font",
        font,
        "--font-index",
        index,
        "--page",
        "999",
    ]);
    assert_eq!(code, 2);
    assert_eq!(past["error"]["phase"], "page");
    assert!(
        past["error"]["expected"]
            .as_str()
            .unwrap()
            .starts_with("1..")
    );
    assert!(!far.exists(), "거절했는데 폴더를 만들었다");
}

#[test]
fn bad_arguments_are_usage_errors() {
    for args in [
        vec!["render"],
        vec!["render", "a.HLT", "out"],
        vec!["render", "a.HLT", "out", "--font", "f.ttf", "--scale", "0"],
        vec!["render", "a.HLT", "out", "--font", "f.ttf", "--page", "0"],
        vec!["render", "a.HLT", "out", "--font", "f.ttf", "--wat", "1"],
    ] {
        let (code, envelope) = run(&args);
        assert_eq!(code, 64, "{args:?}");
        assert!(
            envelope["error"]["details"]["usage"]
                .as_str()
                .unwrap()
                .starts_with("hlt-cli render "),
            "{args:?}"
        );
    }
}
