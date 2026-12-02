use std::{path::Path, sync::Arc, time::Duration};

use axum::{
    Json,
    extract::{Multipart, Query, State, multipart::MultipartRejection, rejection::QueryRejection},
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use office2pdf::config::Format;
use serde::Serialize;
use tokio::sync::Semaphore;

use crate::options::{ConvertQuery, build_options};

#[derive(Debug, Serialize)]
pub(crate) struct HealthResponse {
    status: &'static str,
    formats: [&'static str; 3],
}

#[derive(Debug, Serialize)]
struct ErrorResponse {
    error: String,
}

fn json_error(status: StatusCode, message: impl Into<String>) -> Response {
    (
        status,
        Json(ErrorResponse {
            error: message.into(),
        }),
    )
        .into_response()
}

fn supported_extension(file_name: &str) -> Option<Format> {
    Format::from_extension(Path::new(file_name).extension()?.to_str()?)
}

/// Tên file PDF trả về: giữ tên gốc, đổi đuôi thành .pdf.
fn pdf_file_name(file_name: &str) -> String {
    let stem = Path::new(file_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("converted");
    format!("{stem}.pdf")
}

pub(crate) async fn health() -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok",
        formats: ["docx", "xlsx", "pptx"],
    })
}

pub(crate) async fn index() -> Response {
    const HTML: &str = r#"<!doctype html>
<html lang="vi"><head><meta charset="utf-8"><title>office2pdf-api</title></head>
<body>
<h1>Convert Office sang PDF</h1>
<form action="/convert" method="post" enctype="multipart/form-data">
  <input type="file" name="file" accept=".docx,.xlsx,.pptx" required>
  <button type="submit">Convert</button>
</form>
<p>Hoặc dùng curl: <code>curl -F "file=@examples/sample.docx" http://localhost:3000/convert -o out.pdf</code></p>
</body></html>"#;
    ([(header::CONTENT_TYPE, "text/html; charset=utf-8")], HTML).into_response()
}

pub(crate) async fn convert(
    State(slots): State<Arc<Semaphore>>,
    query: Result<Query<ConvertQuery>, QueryRejection>,
    multipart: Result<Multipart, MultipartRejection>,
) -> Response {
    let query = match query {
        Ok(Query(query)) => query,
        Err(err) => return json_error(err.status(), err.body_text()),
    };
    let options = match build_options(&query) {
        Ok(options) => options,
        Err(err) => return json_error(StatusCode::BAD_REQUEST, err),
    };
    let mut multipart = match multipart {
        Ok(form) => form,
        Err(err) => return json_error(err.status(), err.body_text()),
    };
    let Ok(permit) = slots.try_acquire_owned() else {
        return json_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "Máy chủ đang bận, vui lòng thử lại",
        );
    };

    let upload = tokio::time::timeout(Duration::from_secs(30), async {
        let mut uploaded_file = None;
        loop {
            let field = match multipart.next_field().await {
                Ok(Some(field)) => field,
                Ok(None) => {
                    return uploaded_file.ok_or_else(|| {
                        json_error(
                            StatusCode::BAD_REQUEST,
                            "Thiếu field `file` trong multipart form",
                        )
                    });
                }
                Err(err) => return Err(json_error(err.status(), err.body_text())),
            };
            if field.name() != Some("file") || uploaded_file.is_some() {
                continue;
            }
            let name = field.file_name().unwrap_or("upload").to_owned();
            let Some(format) = supported_extension(&name) else {
                return Err(json_error(
                    StatusCode::UNSUPPORTED_MEDIA_TYPE,
                    "Chỉ hỗ trợ .docx, .xlsx, .pptx",
                ));
            };
            match field.bytes().await {
                Ok(bytes) if bytes.is_empty() => {
                    return Err(json_error(StatusCode::BAD_REQUEST, "File upload rỗng"));
                }
                Ok(bytes) => uploaded_file = Some((name, format, bytes)),
                Err(err) => return Err(json_error(err.status(), err.body_text())),
            }
        }
    })
    .await;
    let (name, format, bytes) = match upload {
        Ok(Ok(upload)) => upload,
        Ok(Err(response)) => return response,
        Err(_) => return json_error(StatusCode::REQUEST_TIMEOUT, "Hết thời gian tải file"),
    };

    let output_name = pdf_file_name(&name);
    let result = tokio::task::spawn_blocking(move || {
        // Keep the slot until rendering ends, including after client disconnect.
        let _permit = permit;
        office2pdf::convert_bytes(&bytes, format, &options).map(|result| {
            for warning in result.warnings {
                tracing::warn!(?warning, "Cảnh báo khi chuyển đổi tài liệu");
            }
            result.pdf
        })
    })
    .await;

    let pdf_bytes = match result {
        Ok(Ok(pdf)) => pdf,
        Ok(Err(err)) => {
            return json_error(
                StatusCode::UNPROCESSABLE_ENTITY,
                format!("Convert thất bại: {err:?}"),
            );
        }
        Err(err) => {
            return json_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Tác vụ convert bị hủy: {err:?}"),
            );
        }
    };

    let content_disposition = format!("attachment; filename=\"{output_name}\"");
    let mut response = Response::new(axum::body::Body::from(pdf_bytes));
    *response.status_mut() = StatusCode::OK;
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/pdf"),
    );
    response.headers_mut().insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&content_disposition)
            .unwrap_or_else(|_| HeaderValue::from_static("attachment; filename=\"converted.pdf\"")),
    );
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_office_formats() {
        assert_eq!(supported_extension("bao-cao.docx"), Some(Format::Docx));
        assert_eq!(supported_extension("bang.XLSX"), Some(Format::Xlsx));
        assert_eq!(supported_extension("thuyet-trinh.pptx"), Some(Format::Pptx));
        assert_eq!(supported_extension("tai-lieu.pdf"), None);
        assert_eq!(supported_extension("van-ban.doc"), None);
        assert_eq!(supported_extension("khong-co-duoi"), None);
    }

    #[test]
    fn pdf_name_keeps_stem() {
        assert_eq!(pdf_file_name("bao-cao.docx"), "bao-cao.pdf");
        assert_eq!(pdf_file_name("bang tinh.xlsx"), "bang tinh.pdf");
    }
}
