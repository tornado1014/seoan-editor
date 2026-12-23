//! `edit-as-new` 한 요청에 여럿을 담을 때: 적은 차례와 상관없이 입력 파일의 id 대로 걸리고, 글 · 그림이 말없이 빠지지 않는다.

mod support;

use std::{path::Path, process::Command};

use serde_json::{Value, json};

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

struct Bench(tempfile::TempDir);

impl Bench {
    /// 【기술분야】 아래에 문단 넷(가 · 나 · 다 · 라)과 색이 다른 그림 파일 셋.
    fn new() -> Self {
        let bench = Self(tempfile::tempdir().unwrap());
        for (name, color) in [
            ("red", [200, 0, 0]),
            ("green", [0, 200, 0]),
            ("blue", [0, 0, 200]),
        ] {
            image::RgbImage::from_pixel(120, 40, image::Rgb(color))
                .save(bench.path(&format!("{name}.png")))
                .unwrap();
        }
        let (code, value) = run(&["new-spec", &bench.path("blank.HLT")]);
        assert_eq!(code, 0, "{value}");
        let blank = texts(&bench.path("blank.HLT"));
        let at = blank
            .iter()
            .position(|text| text == "【기술분야】")
            .unwrap()
            + 1;
        let value = bench.edit(
            "blank.HLT",
            "doc.HLT",
            json!([{"paragraph_id": format!("paragraph:{at}"), "text": "가\n나\n다\n라"}]),
        );
        assert_eq!(value["ok"], true, "{value}");
        bench
    }

    fn path(&self, name: &str) -> String {
        self.0.path().join(name).to_str().unwrap().to_string()
    }

    fn edit(&self, from: &str, to: &str, operations: Value) -> Value {
        std::fs::write(
            self.path("ops.json"),
            json!({ "operations": operations }).to_string(),
        )
        .unwrap();
        std::fs::remove_file(self.path(to)).ok();
        run(&[
            "edit-as-new",
            &self.path(from),
            &self.path(to),
            "--operations",
            &self.path("ops.json"),
        ])
        .1
    }

    fn id(&self, name: &str, text: &str) -> String {
        let at = texts(&self.path(name))
            .iter()
            .position(|each| each == text)
            .unwrap_or_else(|| panic!("{text}"));
        format!("paragraph:{at}")
    }

    /// 고친 뒤 【기술분야】 아래 문단들(다음 표제 앞까지).
    fn body(&self, name: &str) -> Vec<String> {
        texts(&self.path(name))
            .into_iter()
            .skip_while(|text| text != "【기술분야】")
            .skip(1)
            .take_while(|text| !text.starts_with('【'))
            .collect()
    }

    /// 문서 차례대로 그림의 색(R · G · B 가운데 가장 센 것).
    fn colors(&self, name: &str) -> String {
        let session = open(&self.path(name));
        let mut images: Vec<_> = session.document.images.iter().collect();
        images.sort_by_key(|image| {
            let index: usize = image.paragraph_id["paragraph:".len()..].parse().unwrap();
            (index, image.occurrence)
        });
        images
            .into_iter()
            .map(|image| {
                let bytes = session.image_png(image.object_code).unwrap();
                let pixel = image::load_from_memory(&bytes).unwrap().to_rgb8();
                let [r, g, b] = pixel.get_pixel(60, 20).0;
                match r.max(g).max(b) {
                    top if top == r => 'R',
                    top if top == g => 'G',
                    _ => 'B',
                }
            })
            .collect()
    }
}

fn open(path: &str) -> hlt_core::EditorSession {
    hlt_core::EditorSession::open(Path::new(path)).unwrap()
}

fn texts(path: &str) -> Vec<String> {
    open(path)
        .paragraphs()
        .into_iter()
        .map(|paragraph| paragraph.text)
        .collect()
}

#[test]
fn splits_and_merges_land_where_the_input_ids_say_in_any_order() {
    let bench = Bench::new();
    let [a, b, c, d] = ["가", "나", "다", "라"].map(|text| bench.id("doc.HLT", text));
    let split = json!({"paragraph_id": a, "text": "가1\n가2"});
    let changed = json!({"paragraph_id": b, "text": "새나"});
    let merge_b = json!({"merge": b});
    let merge_c = json!({"merge": c});
    let split_d = json!({"paragraph_id": d, "text": "라1\n라2"});
    for (operations, expected) in [
        // 앞 문단의 새 글이 붙인 글을 덮지 않는다.
        (vec![&split, &merge_b], vec!["가1", "가2나", "다", "라"]),
        (vec![&merge_b, &split], vec!["가1", "가2나", "다", "라"]),
        (
            vec![&merge_c, &changed, &split],
            vec!["가1", "가2", "새나다", "라"],
        ),
        (
            vec![&merge_b, &merge_c, &split_d, &changed, &split],
            vec!["가1", "가2새나다", "라1", "라2"],
        ),
    ] {
        let value = bench.edit("doc.HLT", "out.HLT", json!(operations));
        assert_eq!(value["ok"], true, "{value}");
        assert_eq!(bench.body("out.HLT"), expected, "{operations:?}");
    }
}

#[test]
fn edits_that_overwrite_each_other_or_hold_unknown_keys_are_refused() {
    let bench = Bench::new();
    let [a, b] = ["가", "나"].map(|text| bench.id("doc.HLT", text));
    let red = bench.path("red.png");
    for (operations, reason, at) in [
        (
            json!([{"paragraph_id": a, "text": "하나"}, {"merge": b}, {"paragraph_id": a, "text": "둘"}]),
            "operations_conflict",
            "1, 3",
        ),
        (
            json!([{"merge": b}, {"merge": b}]),
            "operations_conflict",
            "1, 2",
        ),
        (
            json!([{"merge": b}, {"insert_picture_after": a, "image": red}]),
            "operations_conflict",
            "2, 1",
        ),
        // `text` 를 잘못 적었다 · 한 고침에 둘을 섞었다.
        (
            json!([{"merge": b}, {"paragraph_id": a, "replacement": "하나"}]),
            "operation_unknown",
            "2",
        ),
        (
            json!([{"merge": b, "paragraph_id": a, "text": "하나"}]),
            "operation_unknown",
            "1",
        ),
    ] {
        let value = bench.edit("doc.HLT", "out.HLT", operations);
        assert_eq!(value["error"]["details"]["reason"], reason, "{value}");
        assert_eq!(value["error"]["details"]["operation"], at, "{value}");
        assert!(support::command_schema_accepts(&value), "{value}");
        assert!(!Path::new(&bench.path("out.HLT")).exists());
    }
}

#[test]
fn pictures_keep_the_order_asked_and_survive_edits_around_them() {
    let bench = Bench::new();
    let a = bench.id("doc.HLT", "가");
    let picture = |name: &str| json!({"insert_picture_after": a, "image": bench.path(&format!("{name}.png"))});
    let value = bench.edit(
        "doc.HLT",
        "two.HLT",
        json!([picture("red"), picture("green"), {"paragraph_id": a, "text": "가1\n가2"}]),
    );
    assert_eq!(value["ok"], true, "{value}");
    assert_eq!(bench.colors("two.HLT"), "RG");
    assert_eq!(bench.body("two.HLT")[..5], ["가1", "가2", "_", "_", "나"]);

    // 그림 둘과 뒤 글을 한 문단에 모은다.
    let first = bench.id("two.HLT", "_");
    let at: usize = first["paragraph:".len()..].parse().unwrap();
    let merges: Vec<Value> = (at..at + 3)
        .map(|index| json!({"merge": format!("paragraph:{index}")}))
        .collect();
    let value = bench.edit("two.HLT", "one.HLT", json!(merges));
    assert_eq!(value["ok"], true, "{value}");
    assert_eq!(bench.body("one.HLT")[..2], ["가1", "가2__나"]);
    assert_eq!(bench.colors("one.HLT"), "RG");

    // 그림 앞뒤를 함께 고쳐도 그림이 남는다.
    let both = bench.id("one.HLT", "가2__나");
    let value = bench.edit(
        "one.HLT",
        "kept.HLT",
        json!([{"paragraph_id": both, "text": "앞_사이_뒤"}]),
    );
    assert_eq!(value["ok"], true, "{value}");
    assert_eq!(value["warnings"], json!([]));
    assert_eq!(bench.colors("kept.HLT"), "RG");

    // 하나를 빼면 앞뒤 글이 맞는 그림이 남고, 빠진 수를 알린다.
    let middle = bench.id("kept.HLT", "앞_사이_뒤");
    let value = bench.edit(
        "kept.HLT",
        "less.HLT",
        json!([{"paragraph_id": middle, "text": "새 앞 사이_뒤"}]),
    );
    assert_eq!(value["warnings"].as_array().unwrap().len(), 1, "{value}");
    assert_eq!(bench.colors("less.HLT"), "G");

    // 한 문단의 그림 둘을 한 요청에서 바꾼다(id 는 입력 파일의 것).
    let ids: Vec<String> = open(&bench.path("kept.HLT"))
        .document
        .images
        .iter()
        .map(|image| image.id.clone())
        .collect();
    let value = bench.edit(
        "kept.HLT",
        "swapped.HLT",
        json!([
            {"image_id": ids[0], "image": bench.path("blue.png")},
            {"image_id": ids[1], "image": bench.path("red.png")},
        ]),
    );
    assert_eq!(value["ok"], true, "{value}");
    assert_eq!(bench.colors("swapped.HLT"), "BR");
}

#[test]
fn replaced_characters_are_reported_and_a_renamed_heading_reaches_the_outline() {
    let bench = Bench::new();
    let a = bench.id("doc.HLT", "가");
    let claim = bench.id("doc.HLT", "【청구항 1】");
    let value = bench.edit(
        "doc.HLT",
        "out.HLT",
        json!([{"paragraph_id": a, "text": "−5 ℃"}, {"paragraph_id": claim, "text": "【청구항 3】"}]),
    );
    assert_eq!(value["ok"], true, "{value}");
    assert!(support::command_schema_accepts(&value), "{value}");
    let replaced = value["result"]["cp949_substitutions"].as_array().unwrap();
    assert_eq!(replaced.len(), 1, "{value}");
    assert_eq!(replaced[0]["from"], "−", "{value}");
    let titles: Vec<String> = open(&bench.path("out.HLT"))
        .document
        .sections
        .iter()
        .map(|section| section.title.clone())
        .collect();
    assert!(titles.contains(&"【청구항 3】".to_string()), "{titles:?}");
    assert!(!titles.contains(&"【청구항 1】".to_string()), "{titles:?}");
}

/// 【도면】 이 없는 새 명세서에도 문단번호를 넣는다 — 줄 없는 끝 문단에 걸려 모두 거절됐다.
#[test]
fn numbers_a_specification_without_drawings() {
    let bench = Bench::new();
    let (code, value) = run(&[
        "number-paragraphs",
        &bench.path("doc.HLT"),
        &bench.path("numbered.HLT"),
    ]);
    assert_eq!(code, 0, "{value}");
    let session = open(&bench.path("numbered.HLT"));
    let numbers: Vec<Option<u32>> = ["가", "나", "다", "라"]
        .iter()
        .map(|text| {
            session
                .paragraphs()
                .iter()
                .find(|p| p.text == *text)
                .and_then(|p| p.wipo_id)
        })
        .collect();
    assert_eq!(numbers, [Some(1), Some(2), Some(3), Some(4)]);
}
