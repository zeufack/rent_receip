use axum::Json;
use axum::extract::{FromRequestParts, Query, State};
use axum::http::request::Parts;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use chrono::Local;
use serde::Deserialize;

use super::{ApiError, Body, Id, SharedState, blocking};
use crate::issue::{self, IssueRequest};
use crate::store::StoredReceipt;

#[derive(Debug, Deserialize)]
pub struct ListQuery {
    tenant_id: Option<i64>,
}

pub struct ListParams(ListQuery);

impl<S: Send + Sync> FromRequestParts<S> for ListParams {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, ApiError> {
        let Query(query) = Query::<ListQuery>::from_request_parts(parts, state).await?;
        Ok(Self(query))
    }
}

fn today() -> String {
    Local::now().format("%d/%m/%Y").to_string()
}

pub async fn list(
    State(state): State<SharedState>,
    ListParams(query): ListParams,
) -> Result<Json<Vec<StoredReceipt>>, ApiError> {
    blocking(&state, move |store, _| store.receipts(query.tenant_id))
        .await
        .map(Json)
}

pub async fn get(
    State(state): State<SharedState>,
    Id(id): Id,
) -> Result<Json<StoredReceipt>, ApiError> {
    blocking(&state, move |store, _| store.receipt(id))
        .await?
        .map(Json)
        .ok_or_else(|| ApiError::not_found("receipt"))
}

pub async fn create(
    State(state): State<SharedState>,
    Body(request): Body<IssueRequest>,
) -> Result<impl IntoResponse, ApiError> {
    let today = today();
    let stored = blocking(&state, move |store, renderer| {
        issue::issue(store, renderer, &request, &today)
    })
    .await?;
    let location = format!("/api/receipts/{}", stored.id);
    Ok((
        StatusCode::CREATED,
        [(header::LOCATION, location)],
        Json(stored),
    ))
}

pub async fn preview(
    State(state): State<SharedState>,
    Body(request): Body<IssueRequest>,
) -> Result<impl IntoResponse, ApiError> {
    let today = today();
    let pdf = blocking(&state, move |store, renderer| {
        issue::preview(store, renderer, &request, &today)
    })
    .await?;
    Ok(pdf_response(pdf, "apercu.pdf"))
}

pub async fn pdf(
    State(state): State<SharedState>,
    Id(id): Id,
) -> Result<impl IntoResponse, ApiError> {
    let found = blocking(&state, move |store, _| {
        let Some(stored) = store.receipt(id)? else {
            return Ok(None);
        };
        let pdf = store.receipt_pdf(id)?.unwrap_or_default();
        Ok(Some((pdf, stored.receipt.default_file_name())))
    })
    .await?;
    let (pdf, file_name) = found.ok_or_else(|| ApiError::not_found("receipt"))?;
    Ok(pdf_response(pdf, &file_name))
}

fn pdf_response(pdf: Vec<u8>, file_name: &str) -> Response {
    (
        [
            (header::CONTENT_TYPE, "application/pdf".to_string()),
            (header::CONTENT_DISPOSITION, content_disposition(file_name)),
        ],
        pdf,
    )
        .into_response()
}

/// `inline` disposition with an ASCII fallback name and the exact UTF-8
/// name (RFC 6266 / RFC 5987), since names like `février` are not ASCII.
fn content_disposition(file_name: &str) -> String {
    let ascii: String = file_name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let encoded: String = file_name
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.') {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect();
    format!("inline; filename=\"{ascii}\"; filename*=UTF-8''{encoded}")
}

#[cfg(test)]
mod tests {
    use super::content_disposition;

    #[test]
    fn encodes_non_ascii_file_names() {
        assert_eq!(
            content_disposition("quittance-février.pdf"),
            "inline; filename=\"quittance-f_vrier.pdf\"; \
             filename*=UTF-8''quittance-f%C3%A9vrier.pdf"
        );
    }
}
