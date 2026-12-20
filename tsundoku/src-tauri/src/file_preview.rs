//! Tauri commands and `preview://` protocol handler exposing `tsundoku_core::file_preview`.

use std::fs;
use std::sync::Arc;

use tauri::http::{Method, Request, Response, StatusCode, header};
use tauri::{Manager, Runtime, State, UriSchemeContext, UriSchemeResponder};
use tsundoku_core::file_preview::epub_reader::EpubChapterContent;
use tsundoku_core::file_preview::range::{ParsedRange, parse_range, read_span};
use tsundoku_core::file_preview::{
    FilePreviewError, FilePreviewService, PreparedPreview, PreviewDescriptor, PreviewSource,
    ResolvedStream,
};
use tsundoku_core::metadata::{PostPreviewImage, PreviewError};

const MAX_FULL_SERVE_BYTES: u64 = 64 * 1024 * 1024;

#[tauri::command]
pub async fn inspect_file_preview(
    service: State<'_, Arc<FilePreviewService>>,
    source: PreviewSource,
    password: Option<String>,
) -> Result<PreviewDescriptor, FilePreviewError> {
    let service = Arc::clone(&service);
    blocking(move || service.inspect(source, password)).await
}

#[tauri::command]
pub async fn inspect_archive_entry_preview(
    service: State<'_, Arc<FilePreviewService>>,
    source: PreviewSource,
    entry_index: u32,
    session_token: Option<String>,
) -> Result<PreviewDescriptor, FilePreviewError> {
    let service = Arc::clone(&service);
    blocking(move || service.inspect_archive_entry(source, entry_index, session_token)).await
}

#[tauri::command]
pub async fn prepare_media_preview(
    service: State<'_, Arc<FilePreviewService>>,
    source: PreviewSource,
    cache_key: Option<String>,
) -> Result<PreparedPreview, FilePreviewError> {
    let service = Arc::clone(&service);
    blocking(move || service.prepare_media(source, cache_key)).await
}

#[tauri::command]
pub fn cancel_file_preview(
    service: State<'_, Arc<FilePreviewService>>,
    source: PreviewSource,
    cache_key: Option<String>,
) {
    service.cancel_prepare(source, cache_key);
}

#[tauri::command]
pub async fn read_epub_chapter(
    service: State<'_, Arc<FilePreviewService>>,
    source: PreviewSource,
    cache_key: Option<String>,
    chapter_index: u32,
) -> Result<EpubChapterContent, FilePreviewError> {
    let service = Arc::clone(&service);
    blocking(move || service.read_epub_chapter(source, cache_key, chapter_index)).await
}

#[tauri::command]
pub async fn download_preview_images(
    service: State<'_, Arc<FilePreviewService>>,
    download_id: i64,
) -> Result<Vec<PostPreviewImage>, FilePreviewError> {
    let service = Arc::clone(&service);
    blocking(move || service.download_preview_images(download_id)).await
}

#[tauri::command]
pub async fn fetch_fanbox_post_images(url: String) -> Result<Vec<PostPreviewImage>, PreviewError> {
    tauri::async_runtime::spawn_blocking(move || tsundoku_core::hosts::fanbox::preview_images(&url))
        .await
        .unwrap_or_else(|error| {
            Err(PreviewError::Failed {
                detail: error.to_string(),
            })
        })
}

/// Serves local files, cached previews, and ZIP/CBZ archive entries over `preview://localhost/<token>`
/// (`http://preview.localhost/<token>` on WebView2) with HTTP `Range` / `206 Partial Content` streaming.
pub fn serve_preview<R: Runtime>(
    context: UriSchemeContext<'_, R>,
    request: Request<Vec<u8>>,
    responder: UriSchemeResponder,
) {
    let service = context
        .app_handle()
        .try_state::<Arc<FilePreviewService>>()
        .map(|s| Arc::clone(&s));
    let method = request.method().clone();
    let segment = request.uri().path().trim_start_matches('/').to_owned();
    let range_header = request
        .headers()
        .get(header::RANGE)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);

    tauri::async_runtime::spawn_blocking(move || {
        let response = build_stream_response(
            service.as_deref(),
            &method,
            &segment,
            range_header.as_deref(),
        );
        if let Ok(built) = response {
            responder.respond(built);
        }
    });
}

fn build_stream_response(
    service: Option<&FilePreviewService>,
    method: &Method,
    segment: &str,
    range_header: Option<&str>,
) -> tauri::http::Result<Response<Vec<u8>>> {
    if *method != Method::GET && *method != Method::HEAD {
        return Response::builder()
            .status(StatusCode::METHOD_NOT_ALLOWED)
            .body(Vec::new());
    }
    let Some(service) = service else {
        return not_found();
    };
    let Ok(resolved) = service.resolve_stream(segment) else {
        return not_found();
    };
    let is_head = *method == Method::HEAD;

    match resolved {
        ResolvedStream::Memory { bytes, mime } => {
            let total = bytes.len() as u64;
            serve_from_source(
                total,
                &mime,
                range_header,
                is_head,
                |start, end| Ok(bytes[start as usize..=end as usize].to_vec()),
                || {
                    if total <= MAX_FULL_SERVE_BYTES {
                        Ok(bytes.clone())
                    } else {
                        Err(std::io::Error::new(
                            std::io::ErrorKind::InvalidInput,
                            "resource requires range requests",
                        ))
                    }
                },
            )
        }
        ResolvedStream::File { path, mime } => {
            let Ok(meta) = fs::metadata(&path) else {
                return not_found();
            };
            let total = meta.len();
            serve_from_source(
                total,
                &mime,
                range_header,
                is_head,
                |start, end| read_span(&path, start, end),
                || {
                    if total <= MAX_FULL_SERVE_BYTES {
                        fs::read(&path)
                    } else {
                        Err(std::io::Error::new(
                            std::io::ErrorKind::InvalidInput,
                            "resource requires range requests",
                        ))
                    }
                },
            )
        }
    }
}

fn serve_from_source(
    total: u64,
    mime: &str,
    range_header: Option<&str>,
    is_head: bool,
    read_range: impl FnOnce(u64, u64) -> std::io::Result<Vec<u8>>,
    read_full: impl FnOnce() -> std::io::Result<Vec<u8>>,
) -> tauri::http::Result<Response<Vec<u8>>> {
    if let Some(header_val) = range_header
        && let Some(parsed) = parse_range(header_val, total)
    {
        return match parsed {
            ParsedRange::Unsatisfiable => Response::builder()
                .status(StatusCode::RANGE_NOT_SATISFIABLE)
                .header(header::CONTENT_RANGE, format!("bytes */{total}"))
                .body(Vec::new()),
            ParsedRange::Span { start, end } => {
                let len = end.saturating_sub(start).saturating_add(1);
                let body = if is_head {
                    Vec::new()
                } else {
                    match read_range(start, end) {
                        Ok(bytes) => bytes,
                        Err(_) => return not_found(),
                    }
                };
                Response::builder()
                    .status(StatusCode::PARTIAL_CONTENT)
                    .header(header::CONTENT_TYPE, mime)
                    .header(header::ACCEPT_RANGES, "bytes")
                    .header(
                        header::CONTENT_RANGE,
                        format!("bytes {start}-{end}/{total}"),
                    )
                    .header(header::CONTENT_LENGTH, len.to_string())
                    .header(header::CONTENT_DISPOSITION, "inline")
                    .header(header::CACHE_CONTROL, "no-store")
                    .body(body)
            }
        };
    }

    let body = if is_head {
        Vec::new()
    } else {
        match read_full() {
            Ok(bytes) => bytes,
            Err(_) => {
                return Response::builder()
                    .status(StatusCode::RANGE_NOT_SATISFIABLE)
                    .header(header::ACCEPT_RANGES, "bytes")
                    .header(header::CONTENT_RANGE, format!("bytes */{total}"))
                    .body(Vec::new());
            }
        }
    };
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, mime)
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CONTENT_LENGTH, total.to_string())
        .header(header::CONTENT_DISPOSITION, "inline")
        .header(header::CACHE_CONTROL, "no-store")
        .body(body)
}

fn not_found() -> tauri::http::Result<Response<Vec<u8>>> {
    Response::builder()
        .status(StatusCode::NOT_FOUND)
        .header(header::CACHE_CONTROL, "no-store")
        .body(Vec::new())
}

/// Proxies registered clip-trimmer preview streams (`s-*`) and storyboard sprite sheets (`sb-*`) over
/// `clippreview://localhost/<token>` (`http://clippreview.localhost/<token>` on WebView2) with bounded HTTP `Range`
/// forwarding and stored yt-dlp headers/cookies.
pub fn serve_clip_preview<R: Runtime>(
    _context: UriSchemeContext<'_, R>,
    request: Request<Vec<u8>>,
    responder: UriSchemeResponder,
) {
    let method = request.method().clone();
    let token = request.uri().path().trim_start_matches('/').to_owned();
    let range_header = request
        .headers()
        .get(header::RANGE)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);

    tauri::async_runtime::spawn_blocking(move || {
        let built = if method != Method::GET && method != Method::HEAD {
            Response::builder()
                .status(StatusCode::METHOD_NOT_ALLOWED)
                .header(header::CACHE_CONTROL, "no-store")
                .body(Vec::new())
        } else {
            let proxy = tsundoku_core::clip_preview::fetch_asset(
                &token,
                method == Method::HEAD,
                range_header.as_deref(),
            );
            let mut builder = Response::builder()
                .status(StatusCode::from_u16(proxy.status).unwrap_or(StatusCode::BAD_GATEWAY))
                .header(header::CONTENT_TYPE, proxy.content_type)
                .header(header::CACHE_CONTROL, proxy.cache_control);
            if let Some(content_range) = proxy.content_range {
                builder = builder.header(header::CONTENT_RANGE, content_range);
            }
            if proxy.accept_ranges {
                builder = builder.header(header::ACCEPT_RANGES, "bytes");
            }
            builder.body(proxy.body)
        };
        if let Ok(response) = built {
            responder.respond(response);
        }
    });
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, FilePreviewError> + Send + 'static,
) -> Result<T, FilePreviewError> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .unwrap_or_else(|error| {
            Err(FilePreviewError::Io {
                detail: error.to_string(),
            })
        })
}
