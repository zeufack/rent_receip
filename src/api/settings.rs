use axum::Json;
use axum::extract::State;
use serde::Deserialize;

use super::{ApiError, Body, SharedState, blocking};
use crate::money::Cents;
use crate::settings::Settings;

/// `PUT /api/settings` body. `next_receipt_number` is optional so a form
/// saved from a stale page cannot move the counter back by accident.
#[derive(Debug, Deserialize)]
pub struct SettingsUpdate {
    pub lessor_name: String,
    #[serde(default)]
    pub lessor_address: String,
    #[serde(default)]
    pub property_address: String,
    #[serde(default)]
    pub city: String,
    pub default_rent_cents: Cents,
    #[serde(default)]
    pub default_charges_cents: Cents,
    pub currency: String,
    pub receipt_prefix: String,
    #[serde(default)]
    pub next_receipt_number: Option<u64>,
}

/// 404 until the settings have been created, so a client can show a setup
/// screen.
pub async fn get(State(state): State<SharedState>) -> Result<Json<Settings>, ApiError> {
    blocking(&state, |store, _| store.settings())
        .await?
        .map(Json)
        .ok_or_else(|| ApiError::not_found("settings"))
}

pub async fn put(
    State(state): State<SharedState>,
    Body(update): Body<SettingsUpdate>,
) -> Result<Json<Settings>, ApiError> {
    blocking(&state, move |store, _| {
        let current_next = store.settings()?.map_or(1, |s| s.next_receipt_number);
        let settings = Settings {
            lessor_name: update.lessor_name,
            lessor_address: update.lessor_address,
            property_address: update.property_address,
            city: update.city,
            default_rent: update.default_rent_cents,
            default_charges: update.default_charges_cents,
            currency: update.currency,
            receipt_prefix: update.receipt_prefix,
            next_receipt_number: update.next_receipt_number.unwrap_or(current_next),
        };
        store.save_settings(&settings)?;
        Ok(Json(settings))
    })
    .await
}
