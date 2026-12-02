use office2pdf::config::{ConvertOptions, PaperSize, PdfStandard, SlideRange, XlsxUiScript};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub(crate) struct ConvertQuery {
    /// Khổ giấy: `a4` | `letter` | `legal`. Bỏ trống = giữ khổ giấy của file gốc.
    paper: Option<String>,
    /// `landscape=true` để xoay ngang.
    landscape: Option<bool>,
    /// `pdf_a=true` để xuất PDF/A-2b.
    pdf_a: Option<bool>,
    /// PPTX: `include_hidden_slides=true` để gồm cả slide ẩn.
    include_hidden_slides: Option<bool>,
    /// XLSX: danh sách sheet, cách nhau bằng dấu phẩy, vd `Sheet1,Summary`.
    sheets: Option<String>,
    /// PPTX: khoảng slide, vd `1-5` hoặc `3`.
    slides: Option<String>,
    /// XLSX: `hangul` (mặc định) | `latin`.
    xlsx_ui_script: Option<String>,
}

/// Dựng ConvertOptions từ query, trả về lỗi 400 nếu giá trị không hợp lệ.
pub(crate) fn build_options(query: &ConvertQuery) -> Result<ConvertOptions, String> {
    let mut options = ConvertOptions::default();
    if let Some(paper) = &query.paper {
        options.paper_size = Some(PaperSize::parse(paper).map_err(|e| e.to_string())?);
    }
    if let Some(landscape) = query.landscape {
        options.landscape = Some(landscape);
    }
    if query.pdf_a.unwrap_or(false) {
        options.pdf_standard = Some(PdfStandard::PdfA2b);
    }
    if let Some(v) = query.include_hidden_slides {
        options.include_hidden_slides = v;
    }
    if let Some(sheets) = &query.sheets {
        let names: Vec<String> = sheets
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect();
        if !names.is_empty() {
            options.sheet_names = Some(names);
        }
    }
    if let Some(slides) = &query.slides {
        options.slide_range = Some(SlideRange::parse(slides).map_err(|e| e.to_string())?);
    }
    if let Some(script) = &query.xlsx_ui_script {
        options.xlsx_ui_script = XlsxUiScript::parse(script).map_err(|e| e.to_string())?;
    }
    Ok(options)
}
