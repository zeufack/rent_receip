use axum::Json;
use axum::extract::State;
use axum::http::{StatusCode, header};
use axum::response::IntoResponse;

use super::{ApiError, Body, Id, SharedState, blocking};
use crate::store::{Tenant, TenantData};

pub async fn list(State(state): State<SharedState>) -> Result<Json<Vec<Tenant>>, ApiError> {
    blocking(&state, |store, _| store.tenants()).await.map(Json)
}

pub async fn get(State(state): State<SharedState>, Id(id): Id) -> Result<Json<Tenant>, ApiError> {
    blocking(&state, move |store, _| store.tenant(id))
        .await?
        .map(Json)
        .ok_or_else(|| ApiError::not_found("tenant"))
}

pub async fn create(
    State(state): State<SharedState>,
    Body(data): Body<TenantData>,
) -> Result<impl IntoResponse, ApiError> {
    let tenant = blocking(&state, move |store, _| store.create_tenant(&data)).await?;
    let location = format!("/api/tenants/{}", tenant.id);
    Ok((
        StatusCode::CREATED,
        [(header::LOCATION, location)],
        Json(tenant),
    ))
}

/// Replaces the whole profile; send `null` to fall back to a setting.
pub async fn update(
    State(state): State<SharedState>,
    Id(id): Id,
    Body(data): Body<TenantData>,
) -> Result<Json<Tenant>, ApiError> {
    let updated = blocking(&state, move |store, _| {
        Ok(store
            .update_tenant(id, &data)?
            .then_some(Tenant { id, data }))
    })
    .await?;
    updated
        .map(Json)
        .ok_or_else(|| ApiError::not_found("tenant"))
}

/// Issued receipts are kept, unlinked from the tenant.
pub async fn delete(State(state): State<SharedState>, Id(id): Id) -> Result<StatusCode, ApiError> {
    if blocking(&state, move |store, _| store.delete_tenant(id)).await? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(ApiError::not_found("tenant"))
    }
}
