//! 제출파일 열기: `.hlz`(명세서 XML + 그림) · `.fin`(최종본 = 명세서 hlz + 보정서를 차례로 적용) → 새 `.HLT`.
//! 풀어 둔 XML · 그림을 KIPO XML 입력 경로(`inspect_kipo_xml_path`)로 의미 모델로 읽고 생성기로 굽는다.

use std::{collections::BTreeMap, path::Path};

use crate::{
    CoreError, ErrorCode, GenerationDialect, KipoXmlDialect, WriteOptions, inspect_kipo_xml_path,
    load_hml_image_payloads_from_directory,
    zip_limits::{Budget, MAX_ENTRY_BYTES, MAX_TOTAL_BYTES},
};

/// `.fin` · `.hlz` 를 `work`(빈 폴더)에 풀고 `output`(없는 파일)에 HLT 로 굽는다.
/// 돌려주는 값 = 가져온 문단 차례의 식별번호(`<p num>` · HLT 에는 실리지 않아 편집 세션이 따로 든다).
pub fn hlt_from_package(
    package: &Path,
    work: &Path,
    output: &Path,
) -> Result<Vec<Option<String>>, CoreError> {
    hlt_from_package_with_notes(package, work, output).map(|(numbers, _)| numbers)
}

/// [`hlt_from_package`] + HLT 로 옮기지 못한 것(읽지 못한 번호 문단 · 서열목록).
pub fn hlt_from_package_with_notes(
    package: &Path,
    work: &Path,
    output: &Path,
) -> Result<(Vec<Option<String>>, Vec<crate::ImportNote>), CoreError> {
    let extension = package
        .extension()
        .and_then(|value| value.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let (xml, files) = match extension.as_str() {
        "fin" => crate::export_fin::final_version_from_fin(package)?,
        "hlz" => {
            // 눌린 파일 자체도 상한 안에서만 읽는다.
            let file = std::fs::File::open(package).map_err(|_| package_error("open"))?;
            read_hlz(&Budget::new().read(file, MAX_TOTAL_BYTES)?)?
        }
        _ => return Err(package_error("extension")),
    };
    hlt_from_parts(&xml, &files, extension == "fin", work, output)
}

/// 최종본 `.fin` 의 원출원(보정서 적용 전)을 HLT 로 굽는다 — 열 때와 같은 틀(보정 명세서) · 식별번호.
pub fn hlt_from_original_fin(
    fin: &Path,
    work: &Path,
    output: &Path,
) -> Result<Vec<Option<String>>, CoreError> {
    let (xml, files) = crate::export_fin::original_version_from_fin(fin)?;
    hlt_from_parts(&xml, &files, true, work, output).map(|(numbers, _)| numbers)
}

/// 최종본 XML 을 그림만 1×1 로 바꿔 굽는다 — 서안이 이 최종본을 어떻게 읽는지만 볼 때(보정서 안전망 · 크기는 XML 의 mm).
pub(crate) fn hlt_without_pictures(
    xml: &str,
    files: &BTreeMap<String, Vec<u8>>,
    work: &Path,
    output: &Path,
) -> Result<Vec<Option<String>>, CoreError> {
    let mut dot = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(1, 1, image::Rgb([255, 255, 255]))
        .write_to(&mut dot, image::ImageFormat::Png)
        .map_err(|_| package_error("write"))?;
    let light = files
        .keys()
        .map(|name| (name.clone(), dot.get_ref().clone()))
        .collect();
    hlt_from_parts(xml, &light, true, work, output).map(|(numbers, _)| numbers)
}

fn hlt_from_parts(
    xml: &str,
    files: &BTreeMap<String, Vec<u8>>,
    final_version: bool,
    work: &Path,
    output: &Path,
) -> Result<(Vec<Option<String>>, Vec<crate::ImportNote>), CoreError> {
    for (name, bytes) in files {
        // 항목 이름은 파일 이름만 쓴다(zip 안 경로로 폴더 밖에 쓰지 않게).
        let Some(name) = Path::new(name).file_name() else {
            continue;
        };
        std::fs::write(work.join(name), bytes).map_err(|_| package_error("write"))?;
    }
    // 의견서(OpinionDOC)는 명세서 판독기가 모른다(`kipo_xml_dialect`) — 의견서 틀로 따로 굽는다(식별번호 없음).
    if crate::import_opinion::is_opinion_xml(xml) {
        crate::import_opinion::hlt_from_opinion_xml(xml, work, output)?;
        return Ok((Vec::new(), Vec::new()));
    }
    let xml_path = work.join("document.xml");
    std::fs::write(&xml_path, xml).map_err(|_| package_error("write"))?;
    let parsed = inspect_kipo_xml_path(&xml_path)?;
    let payloads = load_hml_image_payloads_from_directory(&parsed.document, work)?;
    let dialect = match parsed.dialect {
        KipoXmlDialect::PctPatentCafdoc => GenerationDialect::PctPatent,
        KipoXmlDialect::PatentCafdoc => GenerationDialect::PatentSpecificationKo,
    };
    // 최종본(.fin · 국내)은 통특기 「최종본 불러오기」처럼 보정 명세서(종류 111)로 굽는다 — 식별번호가 HLT 에 실려
    // 저장했다 다시 열어도 보정서 번호가 남는다. PCT 최종본의 종류는 아직 실측이 없어 일반 틀 그대로.
    let profile = if final_version && dialect == GenerationDialect::PatentSpecificationKo {
        crate::amendment_profile()
    } else {
        crate::generation_profile(dialect)
    };
    crate::save_generated_hlt_with_profile_as_new(
        &xml_path,
        &parsed.document,
        dialect,
        &profile,
        &payloads,
        output,
        WriteOptions::default(),
    )?;
    let numbers = parsed
        .document
        .paragraphs
        .iter()
        .map(|paragraph| paragraph.number.clone())
        .collect();
    Ok((numbers, parsed.notes))
}

/// `.hlz` = zip(명세서 XML 하나 + 그림들).
fn read_hlz(bytes: &[u8]) -> Result<(String, BTreeMap<String, Vec<u8>>), CoreError> {
    let mut archive =
        zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|_| package_error("hlz_zip"))?;
    let mut xml = String::new();
    let mut files = BTreeMap::new();
    let mut budget = Budget::new();
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|_| package_error("hlz_zip"))?;
        let name = entry.name().to_string();
        if name.to_ascii_lowercase().ends_with(".xml") && name != crate::sequence_listing::HLZ_NAME
        {
            xml.push_str(&budget.read_text(&mut entry)?);
        } else {
            files.insert(name, budget.read(&mut entry, MAX_ENTRY_BYTES)?);
        }
    }
    if xml.is_empty() {
        return Err(package_error("hlz_no_xml"));
    }
    Ok((xml, files))
}

fn package_error(reason: &str) -> CoreError {
    let mut error = CoreError::new(ErrorCode::StructureInvalid, "open_package", false);
    error.details.insert("reason".into(), reason.into());
    error
}
