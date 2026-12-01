//! 압축 항목 상한: 작은 파일이 풀리면 메모리를 다 먹는 제출파일 · 보고서를 풀다가 멈춘다.

use std::io::Write;

use hlt_core::{CoreError, ErrorCode, hlt_from_package, read_review_report};

const MIB: usize = 1024 * 1024;

/// 0 으로 채운 항목들을 가진 zip(잘 눌려 파일은 작다).
fn zip_of(entries: &[(&str, usize)]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    let chunk = vec![b' '; MIB];
    for (name, size) in entries {
        zip.start_file(*name, options).unwrap();
        let mut left = *size;
        while left > 0 {
            let step = left.min(MIB);
            zip.write_all(&chunk[..step]).unwrap();
            left -= step;
        }
    }
    zip.finish().unwrap().into_inner()
}

/// 풀다가 상한에서 멈춘 오류인가(뒤 단계의 다른 크기 검사가 아니라).
fn assert_stopped_at_the_limit(error: &CoreError) {
    assert_eq!(error.code, ErrorCode::SizeLimitExceeded);
    assert_eq!(error.phase, "package_limit");
}

fn open(name: &str, bytes: &[u8]) -> CoreError {
    let dir = tempfile::tempdir().unwrap();
    let package = dir.path().join(name);
    std::fs::write(&package, bytes).unwrap();
    let work = dir.path().join("work");
    std::fs::create_dir(&work).unwrap();
    hlt_from_package(&package, &work, &dir.path().join("out.HLT")).unwrap_err()
}

#[test]
fn hlz_with_an_oversized_picture_is_refused() {
    let bytes = zip_of(&[("spec.xml", 16), ("big.tif", 129 * MIB)]);
    assert!(bytes.len() < MIB, "픽스처가 작아야 폭탄이다");
    assert_stopped_at_the_limit(&open("bomb.hlz", &bytes));
}

#[test]
fn hlz_with_an_oversized_xml_is_refused() {
    let bytes = zip_of(&[("spec.xml", 65 * MIB)]);
    assert_stopped_at_the_limit(&open("bomb.hlz", &bytes));
}

#[test]
fn hlz_whose_pictures_add_up_past_the_total_is_refused() {
    // 항목 하나하나는 상한(128MiB) 아래지만 합계(512MiB)를 넘는다.
    let entries: Vec<(String, usize)> = (0..5)
        .map(|index| (format!("p{index}.tif"), 120 * MIB))
        .collect();
    let mut named: Vec<(&str, usize)> = vec![("spec.xml", 16)];
    named.extend(entries.iter().map(|(name, size)| (name.as_str(), *size)));
    assert_stopped_at_the_limit(&open("bomb.hlz", &zip_of(&named)));
}

#[test]
fn fin_with_an_oversized_hlz_is_refused() {
    let bytes = zip_of(&[("xresult.inf", 16), ("spec.hlz", 513 * MIB)]);
    assert_stopped_at_the_limit(&open("bomb.fin", &bytes));
}

#[test]
fn review_report_with_an_oversized_document_part_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("report.docx");
    std::fs::write(&path, zip_of(&[("word/document.xml", 65 * MIB)])).unwrap();
    assert_stopped_at_the_limit(&read_review_report(&path).unwrap_err());
}
