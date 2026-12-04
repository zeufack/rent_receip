//! Serves the web interface embedded at build time (see `build.rs`).

use axum::body::Body;
use axum::http::{HeaderValue, Method, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};

use super::ApiError;

mod assets {
    include!(concat!(env!("OUT_DIR"), "/ui_assets.rs"));
}

/// Locks the pages to this origin. `blob:` frames carry the live PDF
/// preview; inline styles are used by React `style` attributes.
const CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; \
                   img-src 'self' data: blob:; font-src 'self'; connect-src 'self'; \
                   frame-src 'self' blob:; object-src 'none'; base-uri 'none'; \
                   form-action 'self'; frame-ancestors 'none'";

const NOT_BUILT: &str = "<!doctype html><html lang=\"en\"><meta charset=\"utf-8\">\
<title>rent-receip</title><body style=\"font:16px/1.5 system-ui;max-width:36rem;margin:15vh auto;padding:0 1rem\">\
<h1>The web interface is not built</h1>\
<p>This binary was compiled without <code>web/dist</code>. Build the interface, then the binary:</p>\
<pre style=\"background:#f2f2ef;padding:1rem;border-radius:8px\">cd web &amp;&amp; npm ci &amp;&amp; npm run build\ncd .. &amp;&amp; cargo build --release</pre>\
<p>The REST API under <code>/api</code> works either way.</p></body></html>";

/// Whether the interface was embedded in this build.
pub fn is_embedded() -> bool {
    !assets::ASSETS.is_empty()
}

fn find(path: &str) -> Option<(&'static str, &'static [u8])> {
    assets::ASSETS
        .iter()
        .find(|(route, _, _)| *route == path)
        .map(|(_, content_type, bytes)| (*content_type, *bytes))
}

/// Fallback for every route that is not an API endpoint.
///
/// Known files are served as is; any other extension-less path gets
/// `index.html` so client-side routes such as `/locataires` survive a reload.
pub async fn serve(method: Method, uri: Uri) -> Response {
    let path = uri.path();
    if path == "/api" || path.starts_with("/api/") {
        return ApiError::new(StatusCode::NOT_FOUND, "no such route").into_response();
    }
    if method != Method::GET && method != Method::HEAD {
        return StatusCode::METHOD_NOT_ALLOWED.into_response();
    }

    if let Some((content_type, bytes)) = find(path).filter(|_| path != "/index.html") {
        // Vite fingerprints everything under /assets, so it never changes.
        let cache = if path.starts_with("/assets/") {
            "public, max-age=31536000, immutable"
        } else {
            "no-cache"
        };
        return Response::builder()
            .header(header::CONTENT_TYPE, content_type)
            .header(header::CACHE_CONTROL, cache)
            .body(Body::from(bytes))
            .unwrap();
    }

    // A missing file is a 404, never the app shell.
    let last = path.rsplit('/').next().unwrap_or_default();
    if last.contains('.') && path != "/index.html" {
        return StatusCode::NOT_FOUND.into_response();
    }
    match find("/index.html") {
        Some((_, bytes)) => html(StatusCode::OK, bytes),
        None => html(StatusCode::OK, NOT_BUILT.as_bytes()),
    }
}

fn html(status: StatusCode, bytes: &'static [u8]) -> Response {
    let mut response = (status, Body::from(bytes)).into_response();
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/html; charset=utf-8"),
    );
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(CSP),
    );
    response
}
