//! 쪽 그림: 인쇄 PDF 를 그대로 PNG 로 — 에이전트가 고친 결과를 눈으로 본다.
//! 조판을 따로 그리지 않는다(`print-pdf` 가 만든 바이트를 래스터한다 — 인쇄물과 같은 그림).

use std::{io::Write, path::Path, sync::Arc};

use hayro::{
    PixmapSettings, RenderCache, RenderSettings, hayro_interpret::InterpreterSettings,
    hayro_syntax::Pdf, vello_cpu::color::palette::css::WHITE,
};
use hlt_core::{CoreError, ErrorCode};
use image::{RgbaImage, imageops};

use crate::{finish_value, pdf_of, usage_error};

const COMMAND: &str = "render";
/// 모아 보기 한 칸의 너비 · 칸 사이(px).
const TILE_WIDTH: u32 = 320;
const GAP: u32 = 8;

struct Options<'a> {
    input: &'a str,
    output: &'a str,
    font: &'a str,
    font_index: u32,
    /// 1부터. 없으면 모든 쪽.
    page: Option<usize>,
    scale: f32,
    grid: bool,
    cols: u32,
}

fn parse(args: &[String]) -> Option<Options<'_>> {
    let mut options = Options {
        input: args.get(1)?,
        output: args.get(2)?,
        font: "",
        font_index: 0,
        page: None,
        scale: 2.0,
        grid: false,
        cols: 4,
    };
    let mut rest = args[3..].iter();
    while let Some(flag) = rest.next() {
        if flag == "--grid" {
            options.grid = true;
            continue;
        }
        let value = rest.next()?;
        match flag.as_str() {
            "--font" => options.font = value,
            "--font-index" => options.font_index = value.parse().ok()?,
            "--page" => options.page = Some(value.parse().ok().filter(|page| *page >= 1)?),
            "--scale" => {
                options.scale = value
                    .parse()
                    .ok()
                    .filter(|scale| (0.25..=8.0).contains(scale))?;
            }
            "--cols" => options.cols = value.parse().ok().filter(|cols| (1..=20).contains(cols))?,
            _ => return None,
        }
    }
    (!options.font.is_empty()).then_some(options)
}

fn render_error(reason: &str) -> CoreError {
    let mut error = CoreError::new(ErrorCode::ConversionFailed, COMMAND, false);
    error.details.insert("reason".into(), reason.into());
    error
}

/// PDF 바이트 → 쪽마다 RGBA 그림(흰 바탕). `only` = 0부터의 쪽 하나.
pub(crate) fn rasterize(
    pdf: Vec<u8>,
    scale: f32,
    only: Option<usize>,
) -> Result<Vec<(usize, RgbaImage)>, CoreError> {
    let pdf = Pdf::new(Arc::new(pdf)).map_err(|_| render_error("pdf"))?;
    let cache = RenderCache::new();
    let settings = PixmapSettings {
        x_scale: scale,
        y_scale: scale,
        bg_color: WHITE,
    };
    pdf.pages()
        .iter()
        .enumerate()
        .filter(|(index, _)| only.is_none_or(|only| only == *index))
        .map(|(index, page)| {
            let pixmap = hayro::render(
                page,
                &cache,
                &InterpreterSettings::default(),
                &RenderSettings::default(),
                &settings,
            );
            let (width, height) = (u32::from(pixmap.width()), u32::from(pixmap.height()));
            // 흰 바탕이라 불투명하다 — 미리 곱한 값이 곧 RGBA 다.
            RgbaImage::from_raw(width, height, pixmap.data_as_u8_slice().to_vec())
                .map(|image| (index, image))
                .ok_or_else(|| render_error("pixmap"))
        })
        .collect()
}

/// 모든 쪽을 한 장에(줄 차례 · 왼쪽 위부터).
fn contact_sheet(pages: &[(usize, RgbaImage)], cols: u32) -> RgbaImage {
    let tiles: Vec<RgbaImage> = pages
        .iter()
        .map(|(_, page)| {
            let height = (page.height() * TILE_WIDTH).div_ceil(page.width().max(1));
            imageops::resize(
                page,
                TILE_WIDTH,
                height.max(1),
                imageops::FilterType::Triangle,
            )
        })
        .collect();
    let tile_height = tiles.iter().map(RgbaImage::height).max().unwrap_or(1);
    let cols = cols.min(tiles.len().max(1) as u32);
    let rows = (tiles.len() as u32).div_ceil(cols).max(1);
    let mut sheet = RgbaImage::from_pixel(
        GAP + cols * (TILE_WIDTH + GAP),
        GAP + rows * (tile_height + GAP),
        image::Rgba([160, 160, 160, 255]),
    );
    for (index, tile) in tiles.iter().enumerate() {
        let (column, row) = (index as u32 % cols, index as u32 / cols);
        imageops::replace(
            &mut sheet,
            tile,
            i64::from(GAP + column * (TILE_WIDTH + GAP)),
            i64::from(GAP + row * (tile_height + GAP)),
        );
    }
    sheet
}

fn save(image: &RgbaImage, path: &Path) -> Result<(), CoreError> {
    image
        .save_with_format(path, image::ImageFormat::Png)
        .map_err(|_| CoreError::new(ErrorCode::IoError, "write", false))
}

/// `render <in.HLT> <absent-out-dir> --font <ttf|ttc> [--font-index N] [--page N] [--scale S] [--grid] [--cols N]`.
pub(crate) fn run_render(args: &[String], stdout: &mut impl Write) -> u8 {
    let Some(options) = parse(args) else {
        return usage_error(COMMAND, stdout);
    };
    let result = (|| -> Result<serde_json::Value, CoreError> {
        let output = Path::new(options.output);
        if output.exists() {
            return Err(CoreError::new(ErrorCode::OutputExists, "output", false));
        }
        let (page_count, pdf) = pdf_of(
            options.input,
            options.font,
            options.font_index,
            hlt_core::PrintOptions::default(),
        )?;
        if let Some(page) = options.page.filter(|page| *page > page_count) {
            let mut error = CoreError::new(ErrorCode::VerificationFailed, "page", false);
            error.actual = Some(page.to_string());
            error.expected = Some(format!("1..{page_count}"));
            return Err(error);
        }
        // 모아 보기는 모든 쪽이 있어야 한다.
        let only = options.page.filter(|_| !options.grid).map(|page| page - 1);
        let pages = rasterize(pdf, options.scale, only)?;
        std::fs::create_dir(output)
            .map_err(|_| CoreError::new(ErrorCode::IoError, "output", false))?;
        let stem = Path::new(options.input)
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_else(|| "page".into());
        let width = page_count.to_string().len().max(2);
        let mut files = Vec::new();
        for (index, image) in &pages {
            if options.page.is_some_and(|page| page - 1 != *index) {
                continue;
            }
            let name = format!("{stem}-{:0width$}.png", index + 1);
            save(image, &output.join(&name))?;
            files.push(serde_json::json!({
                "page": index + 1,
                "file": name,
                "width": image.width(),
                "height": image.height(),
            }));
        }
        let mut result = serde_json::json!({ "pages": page_count, "files": files });
        if options.grid {
            let name = format!("{stem}-grid.png");
            let sheet = contact_sheet(&pages, options.cols);
            save(&sheet, &output.join(&name))?;
            result["grid"] = serde_json::json!({
                "file": name,
                "cols": options.cols.min(pages.len().max(1) as u32),
                "width": sheet.width(),
                "height": sheet.height(),
            });
        }
        Ok(result)
    })();
    finish_value(COMMAND, result, stdout)
}
