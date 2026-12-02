//! HTTP API chuyển đổi tài liệu Office sang PDF.

mod handlers;
mod options;

use std::sync::Arc;

use axum::{
    Router,
    extract::DefaultBodyLimit,
    routing::{get, post},
};
use tokio::sync::Semaphore;

use handlers::{convert, health, index};

/// Giới hạn mặc định cho toàn bộ multipart request.
const DEFAULT_MAX_UPLOAD_MIB: usize = 10;
const DEFAULT_PORT: u16 = 3000;

#[tokio::main]
async fn main() {
    if let Err(error) = dotenvy::dotenv() {
        if !error.not_found() {
            panic!("Không đọc được .env: {error}");
        }
    }
    let upload_mib = std::env::var("MAX_UPLOAD_MIB")
        .map(|value| {
            value
                .parse::<usize>()
                .expect("MAX_UPLOAD_MIB phải là số nguyên dương")
        })
        .unwrap_or(DEFAULT_MAX_UPLOAD_MIB);
    let upload_bytes = upload_mib
        .checked_mul(1024 * 1024)
        .filter(|limit| *limit > 0)
        .expect("MAX_UPLOAD_MIB phải là số nguyên dương hợp lệ");

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("office2pdf_api=info")),
        )
        .init();

    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(DEFAULT_PORT);

    let jobs = std::thread::available_parallelism().map_or(1, |n| n.get().min(4));
    let app = Router::new()
        .route("/", get(index))
        .route("/health", get(health))
        .route("/convert", post(convert))
        .layer(DefaultBodyLimit::max(upload_bytes))
        .with_state(Arc::new(Semaphore::new(jobs)));

    let listener = tokio::net::TcpListener::bind(("0.0.0.0", port))
        .await
        .expect("Không bind được cổng");
    tracing::info!("office2pdf-api đang chạy tại http://localhost:{port}");
    tracing::info!(
        "Test: curl -F \"file=@examples/sample.docx\" http://localhost:{port}/convert -o out.pdf"
    );
    axum::serve(listener, app)
        .await
        .expect("Server dừng vì lỗi");
}
