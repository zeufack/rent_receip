//! Local REST API over the [`Store`].
//!
//! All routes live under `/api`. The server is meant to listen on the
//! loopback interface only; see [`serve`].
//!
//! | Method | Path | |
//! | --- | --- | --- |
//! | GET | `/api/health` | liveness and version |
//! | GET, PUT | `/api/settings` | lessor settings |
//! | GET, POST | `/api/tenants` | list / create tenants |
//! | GET, PUT, DELETE | `/api/tenants/{id}` | one tenant |
//! | GET, POST | `/api/receipts` | list (`?tenant_id=`) / issue receipts |
//! | POST | `/api/receipts/preview` | render without recording |
//! | GET | `/api/receipts/{id}` | one receipt |
//! | GET | `/api/receipts/{id}/pdf` | the stored PDF |
//!
//! Errors are returned as `{"error": "message"}` with a 4xx/5xx status.

mod error;
mod receipts;
mod settings;
mod tenants;
mod ui;

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result, anyhow};
use axum::extract::{FromRequest, FromRequestParts, Path, Request};
use axum::http::request::Parts;
use axum::http::{HeaderValue, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::json;

pub use error::ApiError;

use crate::render::Renderer;
use crate::store::Store;

/// Shared by every request. The SQLite connection is behind a mutex: one
/// local user does not need more concurrency than that.
pub struct AppState {
    store: Mutex<Store>,
    renderer: Box<dyn Renderer + Send + Sync>,
}

pub type SharedState = Arc<AppState>;

impl AppState {
    pub fn new(store: Store, renderer: impl Renderer + Send + Sync + 'static) -> SharedState {
        Arc::new(Self {
            store: Mutex::new(store),
            renderer: Box::new(renderer),
        })
    }
}

/// Runs `work` on the blocking thread pool with the store and renderer.
/// SQLite calls and PDF rendering are synchronous and must not stall the
/// async runtime.
async fn blocking<T, F>(state: &SharedState, work: F) -> Result<T, ApiError>
where
    T: Send + 'static,
    F: FnOnce(&mut Store, &dyn Renderer) -> Result<T> + Send + 'static,
{
    let state = Arc::clone(state);
    tokio::task::spawn_blocking(move || {
        // A panic mid-request rolls its transaction back when the
        // transaction is dropped, so a poisoned store is still consistent.
        let mut store = state
            .store
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        work(&mut store, state.renderer.as_ref())
    })
    .await
    .map_err(|err| ApiError::from(anyhow!("request task failed: {err}")))?
    .map_err(ApiError::from)
}

/// JSON body extractor whose rejections use the API error format.
#[derive(FromRequest)]
#[from_request(via(Json), rejection(ApiError))]
pub struct Body<T>(pub T);

/// `{id}` path segment extractor whose rejections use the API error format.
pub struct Id(pub i64);

impl<S: Send + Sync> FromRequestParts<S> for Id {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, ApiError> {
        let Path(id) = Path::<i64>::from_request_parts(parts, state).await?;
        Ok(Self(id))
    }
}

pub fn router(state: SharedState) -> Router {
    Router::new()
        .route("/api/health", get(health))
        .route("/api/settings", get(settings::get).put(settings::put))
        .route("/api/tenants", get(tenants::list).post(tenants::create))
        .route(
            "/api/tenants/{id}",
            get(tenants::get)
                .put(tenants::update)
                .delete(tenants::delete),
        )
        .route("/api/receipts", get(receipts::list).post(receipts::create))
        .route("/api/receipts/preview", post(receipts::preview))
        .route("/api/receipts/{id}", get(receipts::get))
        .route("/api/receipts/{id}/pdf", get(receipts::pdf))
        .fallback(ui::serve)
        .layer(middleware::from_fn(require_local_host))
        .with_state(state)
}

async fn health() -> Json<serde_json::Value> {
    Json(json!({ "status": "ok", "version": env!("CARGO_PKG_VERSION") }))
}

/// Rejects requests whose `Host` is not a loopback name.
///
/// Binding to 127.0.0.1 keeps other machines out, but a web page in the
/// local browser could still reach the API through DNS rebinding (a domain
/// that resolves to 127.0.0.1). Such requests carry the attacker's host
/// name, so checking `Host` blocks them.
async fn require_local_host(request: Request, next: Next) -> Response {
    let allowed = match request.headers().get(header::HOST) {
        // HTTP/1.1 clients always send Host; in-process tests may not.
        None => true,
        Some(value) => value.to_str().is_ok_and(is_loopback_host),
    };
    if allowed {
        let mut response = next.run(request).await;
        let headers = response.headers_mut();
        headers.insert(
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        );
        headers.insert(
            header::REFERRER_POLICY,
            HeaderValue::from_static("no-referrer"),
        );
        response
    } else {
        ApiError::new(StatusCode::FORBIDDEN, "host not allowed").into_response()
    }
}

fn is_loopback_host(host: &str) -> bool {
    let name = if let Some(rest) = host.strip_prefix('[') {
        rest.split(']').next().unwrap_or_default()
    } else {
        host.split(':').next().unwrap_or_default()
    };
    matches!(name, "localhost" | "127.0.0.1" | "::1")
}

/// Serves the API on `addr` until Ctrl-C.
pub async fn serve(state: SharedState, addr: SocketAddr, open_browser: bool) -> Result<()> {
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .with_context(|| format!("cannot listen on {addr}"))?;
    let url = format!("http://{}", listener.local_addr()?);
    if ui::is_embedded() {
        println!("rent-receip running at {url} (Ctrl-C to stop)");
    } else {
        println!("rent-receip API listening on {url} (Ctrl-C to stop)");
        println!("note: this build has no web interface; see {url}/ for how to add it");
    }
    if open_browser {
        open_url(&url);
    }
    axum::serve(listener, router(state))
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await
        .context("server error")
}

/// Best effort: a missing opener only prints a hint.
fn open_url(url: &str) {
    let opener = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    if std::process::Command::new(opener).arg(url).spawn().is_err() {
        eprintln!("could not open a browser; visit {url}");
    }
}

#[cfg(test)]
mod tests {
    use super::is_loopback_host;

    #[test]
    fn accepts_only_loopback_hosts() {
        for host in [
            "localhost",
            "localhost:8080",
            "127.0.0.1:1",
            "[::1]:8080",
            "[::1]",
        ] {
            assert!(is_loopback_host(host), "{host}");
        }
        for host in [
            "evil.example",
            "evil.example:8080",
            "127.0.0.1.evil.example",
            "10.0.0.2",
        ] {
            assert!(!is_loopback_host(host), "{host}");
        }
    }
}
