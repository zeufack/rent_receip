//! REST API tests, run in-process against an in-memory database.

use anyhow::Result;
use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use http_body_util::BodyExt;
use rent_receip::api::{AppState, router};
use rent_receip::receipt::Receipt;
use rent_receip::render::{Renderer, TypstRenderer};
use rent_receip::store::Store;
use serde_json::{Value, json};
use tower::ServiceExt;

/// Fast stand-in for Typst: the "PDF" just names the receipt.
struct FakeRenderer;

impl Renderer for FakeRenderer {
    fn render(&self, receipt: &Receipt) -> Result<Vec<u8>> {
        Ok(format!("%PDF-fake {} {}", receipt.number, receipt.period_start).into_bytes())
    }
}

struct Response {
    status: StatusCode,
    headers: axum::http::HeaderMap,
    body: Vec<u8>,
}

impl Response {
    fn json(&self) -> Value {
        serde_json::from_slice(&self.body)
            .unwrap_or_else(|err| panic!("{err}: {}", String::from_utf8_lossy(&self.body)))
    }

    fn error(&self) -> String {
        self.json()["error"].as_str().unwrap().to_string()
    }
}

async fn call(app: &Router, method: Method, uri: &str, body: Option<Value>) -> Response {
    let mut request = Request::builder().method(method).uri(uri);
    let body = match body {
        Some(value) => {
            request = request.header(header::CONTENT_TYPE, "application/json");
            Body::from(value.to_string())
        }
        None => Body::empty(),
    };
    let response = app
        .clone()
        .oneshot(request.body(body).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let body = response
        .into_body()
        .collect()
        .await
        .unwrap()
        .to_bytes()
        .to_vec();
    Response {
        status,
        headers,
        body,
    }
}

fn settings_body() -> Value {
    json!({
        "lessor_name": "Jean Dupont",
        "lessor_address": "12 rue des Lilas, 69003 Lyon",
        "property_address": "12 rue des Lilas, 69003 Lyon",
        "city": "Lyon",
        "default_rent_cents": 65000,
        "default_charges_cents": 4530,
        "currency": "EUR",
        "receipt_prefix": "Q"
    })
}

fn marie() -> Value {
    json!({
        "alias": "marie",
        "name": "Marie Dubois",
        "civility": "Madame",
        "rent_cents": 62000,
        "period_start_day": 5
    })
}

fn app_with(renderer: impl Renderer + Send + Sync + 'static) -> Router {
    router(AppState::new(Store::open_in_memory().unwrap(), renderer))
}

async fn configured_app() -> Router {
    let app = app_with(FakeRenderer);
    let response = call(&app, Method::PUT, "/api/settings", Some(settings_body())).await;
    assert_eq!(response.status, StatusCode::OK);
    app
}

#[tokio::test]
async fn health() {
    let app = app_with(FakeRenderer);
    let response = call(&app, Method::GET, "/api/health", None).await;
    assert_eq!(response.status, StatusCode::OK);
    assert_eq!(response.json()["status"], "ok");
}

#[tokio::test]
async fn settings_are_404_until_created_and_keep_the_counter() {
    let app = app_with(FakeRenderer);
    let response = call(&app, Method::GET, "/api/settings", None).await;
    assert_eq!(response.status, StatusCode::NOT_FOUND);

    let mut body = settings_body();
    body["next_receipt_number"] = json!(42);
    call(&app, Method::PUT, "/api/settings", Some(body)).await;

    // Omitting next_receipt_number keeps the current value.
    let mut body = settings_body();
    body["city"] = json!("Villeurbanne");
    let response = call(&app, Method::PUT, "/api/settings", Some(body)).await;
    assert_eq!(response.json()["next_receipt_number"], 42);

    let settings = call(&app, Method::GET, "/api/settings", None).await.json();
    assert_eq!(settings["city"], "Villeurbanne");
    assert_eq!(settings["next_receipt_number"], 42);

    let mut invalid = settings_body();
    invalid["lessor_name"] = json!(" ");
    let response = call(&app, Method::PUT, "/api/settings", Some(invalid)).await;
    assert_eq!(response.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(response.error().contains("lessor name"));
}

#[tokio::test]
async fn tenant_crud() {
    let app = configured_app().await;

    let response = call(&app, Method::POST, "/api/tenants", Some(marie())).await;
    assert_eq!(response.status, StatusCode::CREATED);
    let tenant = response.json();
    let id = tenant["id"].as_i64().unwrap();
    assert_eq!(
        response.headers[header::LOCATION],
        format!("/api/tenants/{id}").as_str()
    );
    assert_eq!(tenant["name"], "Marie Dubois");
    assert_eq!(tenant["charges_cents"], Value::Null);

    let response = call(&app, Method::POST, "/api/tenants", Some(marie())).await;
    assert_eq!(response.status, StatusCode::CONFLICT);

    let list = call(&app, Method::GET, "/api/tenants", None).await.json();
    assert_eq!(list.as_array().unwrap().len(), 1);

    // PUT replaces the profile; null clears an override.
    let mut changed = marie();
    changed["rent_cents"] = Value::Null;
    changed["address"] = json!("Nouvelle adresse");
    let uri = format!("/api/tenants/{id}");
    let response = call(&app, Method::PUT, &uri, Some(changed)).await;
    assert_eq!(response.status, StatusCode::OK);
    let fetched = call(&app, Method::GET, &uri, None).await.json();
    assert_eq!(fetched["rent_cents"], Value::Null);
    assert_eq!(fetched["address"], "Nouvelle adresse");

    let response = call(&app, Method::DELETE, &uri, None).await;
    assert_eq!(response.status, StatusCode::NO_CONTENT);
    assert!(response.body.is_empty());
    let response = call(&app, Method::GET, &uri, None).await;
    assert_eq!(response.status, StatusCode::NOT_FOUND);
    let response = call(&app, Method::DELETE, &uri, None).await;
    assert_eq!(response.status, StatusCode::NOT_FOUND);
    let response = call(&app, Method::PUT, &uri, Some(marie())).await;
    assert_eq!(response.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn bad_requests_get_json_errors() {
    let app = configured_app().await;

    let mut invalid = marie();
    invalid["period_start_day"] = json!(30);
    let response = call(&app, Method::POST, "/api/tenants", Some(invalid)).await;
    assert_eq!(response.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(response.error().contains("start day"));

    let response = call(
        &app,
        Method::POST,
        "/api/tenants",
        Some(json!({"alias": 1})),
    )
    .await;
    assert!(response.status.is_client_error());
    assert!(!response.error().is_empty());

    let response = call(&app, Method::GET, "/api/tenants/abc", None).await;
    assert_eq!(response.status, StatusCode::BAD_REQUEST);
    assert!(!response.error().is_empty());

    let response = call(&app, Method::GET, "/api/receipts?tenant_id=x", None).await;
    assert_eq!(response.status, StatusCode::BAD_REQUEST);

    let response = call(&app, Method::GET, "/api/nope", None).await;
    assert_eq!(response.status, StatusCode::NOT_FOUND);
    assert_eq!(response.error(), "no such route");
}

#[tokio::test]
async fn issues_lists_and_serves_receipts() {
    let app = configured_app().await;
    let tenant = call(&app, Method::POST, "/api/tenants", Some(marie()))
        .await
        .json();
    let tenant_id = tenant["id"].as_i64().unwrap();

    let request = json!({ "tenant_id": tenant_id, "period": "2026-11", "date": "08/11/2026" });
    let response = call(&app, Method::POST, "/api/receipts", Some(request.clone())).await;
    assert_eq!(response.status, StatusCode::CREATED);
    let receipt = response.json();
    assert_eq!(receipt["number"], "Q-0001");
    assert_eq!(receipt["tenant_id"], tenant_id);
    assert_eq!(receipt["rent_cents"], 62000);
    assert_eq!(receipt["total_cents"], 66530);
    assert_eq!(receipt["period"], "Novembre 2026");
    assert_eq!(receipt["period_start"], "05/11/2026");
    assert_eq!(receipt["date"], "08/11/2026");
    let id = receipt["id"].as_i64().unwrap();

    // Same tenant and period: refused, then allowed with force.
    let response = call(&app, Method::POST, "/api/receipts", Some(request.clone())).await;
    assert_eq!(response.status, StatusCode::CONFLICT);
    assert!(response.error().contains("Q-0001 already issued"));
    let mut forced = request;
    forced["force"] = json!(true);
    let response = call(&app, Method::POST, "/api/receipts", Some(forced)).await;
    assert_eq!(response.json()["number"], "Q-0002");

    // Ad-hoc receipt with overrides.
    let adhoc = json!({ "period": "2026-11", "lessee": "Paul Martin", "rent_cents": 10050 });
    let response = call(&app, Method::POST, "/api/receipts", Some(adhoc)).await;
    assert_eq!(response.status, StatusCode::CREATED);
    assert_eq!(response.json()["tenant_id"], Value::Null);

    let all = call(&app, Method::GET, "/api/receipts", None).await.json();
    let numbers: Vec<_> = all
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["number"].clone())
        .collect();
    assert_eq!(numbers, ["Q-0003", "Q-0002", "Q-0001"]);
    assert!(all[0].get("pdf").is_none(), "lists must not embed PDFs");

    let mine = call(
        &app,
        Method::GET,
        &format!("/api/receipts?tenant_id={tenant_id}"),
        None,
    )
    .await
    .json();
    assert_eq!(mine.as_array().unwrap().len(), 2);

    let one = call(&app, Method::GET, &format!("/api/receipts/{id}"), None).await;
    assert_eq!(one.json()["number"], "Q-0001");

    let pdf = call(&app, Method::GET, &format!("/api/receipts/{id}/pdf"), None).await;
    assert_eq!(pdf.status, StatusCode::OK);
    assert_eq!(pdf.headers[header::CONTENT_TYPE], "application/pdf");
    let disposition = pdf.headers[header::CONTENT_DISPOSITION].to_str().unwrap();
    assert!(
        disposition.contains("quittance-novembre-2026-marie-dubois.pdf"),
        "{disposition}"
    );
    assert_eq!(pdf.body, b"%PDF-fake Q-0001 05/11/2026");

    let missing = call(&app, Method::GET, "/api/receipts/999/pdf", None).await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn receipt_errors() {
    let app = app_with(FakeRenderer);
    let request = json!({ "period": "2026-11", "lessee": "Paul" });
    let response = call(&app, Method::POST, "/api/receipts", Some(request)).await;
    assert_eq!(response.status, StatusCode::CONFLICT);
    assert!(response.error().contains("init"));

    let app = configured_app().await;
    let response = call(
        &app,
        Method::POST,
        "/api/receipts",
        Some(json!({ "period": "2026-11" })),
    )
    .await;
    assert_eq!(response.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(response.error().contains("lessee"));

    let request = json!({ "period": "2026-11", "tenant_id": 999 });
    let response = call(&app, Method::POST, "/api/receipts", Some(request)).await;
    assert_eq!(response.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(response.error().contains("no tenant"));
}

#[tokio::test]
async fn preview_does_not_record_or_consume_a_number() {
    let app = configured_app().await;
    let request = json!({ "period": "2026-11", "lessee": "Paul Martin" });

    let response = call(
        &app,
        Method::POST,
        "/api/receipts/preview",
        Some(request.clone()),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK);
    assert_eq!(response.headers[header::CONTENT_TYPE], "application/pdf");
    assert!(response.body.starts_with(b"%PDF-fake Q-0001"));

    let list = call(&app, Method::GET, "/api/receipts", None).await.json();
    assert!(list.as_array().unwrap().is_empty());
    let issued = call(&app, Method::POST, "/api/receipts", Some(request))
        .await
        .json();
    assert_eq!(issued["number"], "Q-0001");
}

#[tokio::test]
async fn rejects_foreign_host_headers() {
    let app = app_with(FakeRenderer);
    for (host, expected) in [
        ("localhost:8080", StatusCode::OK),
        ("127.0.0.1:8080", StatusCode::OK),
        ("evil.example:8080", StatusCode::FORBIDDEN),
    ] {
        let request = Request::get("/api/health")
            .header(header::HOST, host)
            .body(Body::empty())
            .unwrap();
        let response = app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), expected, "{host}");
    }
}

#[tokio::test]
async fn renders_a_real_pdf_through_the_api() {
    let app = app_with(TypstRenderer::new());
    call(&app, Method::PUT, "/api/settings", Some(settings_body())).await;
    let request = json!({ "period": "2026-11", "lessee": "Paul Martin" });
    let receipt = call(&app, Method::POST, "/api/receipts", Some(request))
        .await
        .json();
    let pdf = call(
        &app,
        Method::GET,
        &format!("/api/receipts/{}/pdf", receipt["id"]),
        None,
    )
    .await;
    assert!(pdf.body.starts_with(b"%PDF-") && pdf.body.len() > 1_000);
}

#[tokio::test]
async fn serves_the_interface_outside_api() {
    let app = app_with(FakeRenderer);

    // A client-side route gets the app shell (or the "not built" page).
    for path in ["/", "/locataires", "/quittances/nouvelle"] {
        let response = call(&app, Method::GET, path, None).await;
        assert_eq!(response.status, StatusCode::OK, "{path}");
        assert!(
            response.headers[header::CONTENT_TYPE]
                .to_str()
                .unwrap()
                .starts_with("text/html")
        );
        let csp = response.headers[header::CONTENT_SECURITY_POLICY]
            .to_str()
            .unwrap();
        assert!(csp.contains("default-src 'self'"), "{csp}");
        assert_eq!(response.headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
    }

    // Missing files are not answered with the app shell.
    let response = call(&app, Method::GET, "/assets/missing.js", None).await;
    assert_eq!(response.status, StatusCode::NOT_FOUND);

    // Unknown API routes stay JSON.
    let response = call(&app, Method::GET, "/api/missing", None).await;
    assert_eq!(response.status, StatusCode::NOT_FOUND);
    assert_eq!(response.error(), "no such route");

    let response = call(&app, Method::POST, "/locataires", Some(json!({}))).await;
    assert_eq!(response.status, StatusCode::METHOD_NOT_ALLOWED);
}

#[tokio::test]
async fn embedded_assets_are_served_with_long_cache() {
    let app = app_with(FakeRenderer);
    let index = call(&app, Method::GET, "/", None).await;
    let html = String::from_utf8(index.body).unwrap();
    // Only meaningful when web/dist was built before compiling.
    let Some(start) = html.find("/assets/") else {
        return;
    };
    let asset = &html[start..];
    let asset = &asset[..asset.find('"').unwrap()];

    let response = call(&app, Method::GET, asset, None).await;
    assert_eq!(response.status, StatusCode::OK, "{asset}");
    assert!(!response.body.is_empty());
    assert!(
        response.headers[header::CACHE_CONTROL]
            .to_str()
            .unwrap()
            .contains("immutable")
    );
}
