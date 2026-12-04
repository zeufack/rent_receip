//! Turns settings, an optional tenant profile and per-receipt overrides into
//! a [`Receipt`] ready to render. Shared by the CLI and the REST API.

use anyhow::Result;
use serde::Deserialize;

use crate::error::{conflict, invalid};
use crate::money::Cents;
use crate::receipt::{Receipt, normalize_period, period_bounds_from};
use crate::render::Renderer;
use crate::settings::Settings;
use crate::store::{Store, StoredReceipt, Tenant};

/// Everything needed to issue one receipt. This is also the JSON body of
/// `POST /api/receipts`.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct IssueRequest {
    /// Saved tenant to bill. Without it, `overrides.lessee` is required.
    #[serde(default)]
    pub tenant_id: Option<i64>,
    /// `YYYY-MM` (preferred) or free text such as `Novembre 2026`.
    pub period: String,
    /// Explicit receipt number; otherwise the next one is allocated.
    #[serde(default)]
    pub number: Option<String>,
    /// Issue even if the tenant already has a receipt for this period.
    #[serde(default)]
    pub force: bool,
    #[serde(flatten)]
    pub overrides: Overrides,
}

/// Resolves the request into an unnumbered receipt and the tenant it bills.
fn prepare(
    store: &Store,
    request: &IssueRequest,
    today: &str,
) -> Result<(Receipt, Option<Tenant>)> {
    if request.period.trim().is_empty() {
        return Err(invalid("period cannot be empty"));
    }
    let settings = store
        .settings()?
        .ok_or_else(|| conflict("no settings found — run `rent-receip init` first"))?;
    let tenant = request
        .tenant_id
        .map(|id| {
            store
                .tenant(id)?
                .ok_or_else(|| invalid(format!("no tenant with id {id}")))
        })
        .transpose()?;
    let receipt = build_receipt(
        &settings,
        tenant.as_ref(),
        &request.period,
        request.overrides.clone(),
        today,
    )?;
    Ok((receipt, tenant))
}

/// Validates, numbers, renders and records a receipt.
///
/// Refuses a second receipt for the same tenant and period unless
/// `request.force` is set.
pub fn issue(
    store: &mut Store,
    renderer: &dyn Renderer,
    request: &IssueRequest,
    today: &str,
) -> Result<StoredReceipt> {
    let (draft, tenant) = prepare(store, request, today)?;

    if let Some(tenant) = &tenant
        && !request.force
        && let Some(existing) = store.receipt_for_period(tenant.id, &draft.period)?
    {
        return Err(conflict(format!(
            "{} already issued to `{}` for {} — force to issue another, \
             or reprint {} to get the PDF again",
            existing.receipt.number, tenant.data.alias, draft.period, existing.receipt.number,
        )));
    }

    store.issue_receipt(
        draft,
        tenant.as_ref().map(|t| t.id),
        request.number.as_deref(),
        |receipt| renderer.render(receipt),
    )
}

/// Renders what [`issue`] would produce, without recording anything or
/// consuming a receipt number.
pub fn preview(
    store: &Store,
    renderer: &dyn Renderer,
    request: &IssueRequest,
    today: &str,
) -> Result<Vec<u8>> {
    let (mut draft, _) = prepare(store, request, today)?;
    draft.number = match &request.number {
        Some(number) => number.clone(),
        None => store.next_receipt_number()?,
    };
    renderer.render(&draft)
}

/// Values given for one receipt. Each `Some` wins over the tenant profile,
/// which wins over the settings.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Overrides {
    pub lessee: Option<String>,
    pub civility: Option<String>,
    pub lessee_address: Option<String>,
    pub property: Option<String>,
    #[serde(rename = "rent_cents")]
    pub rent: Option<Cents>,
    #[serde(rename = "charges_cents")]
    pub charges: Option<Cents>,
    #[serde(rename = "energy_cents")]
    pub energy: Option<Cents>,
    pub period_start: Option<String>,
    pub period_end: Option<String>,
    pub date: Option<String>,
    pub payment_date: Option<String>,
    pub payment_method: Option<String>,
}

/// Builds an unnumbered receipt. `today` (`dd/mm/yyyy`) is the default for
/// the issue and payment dates.
pub fn build_receipt(
    settings: &Settings,
    tenant: Option<&Tenant>,
    period: &str,
    overrides: Overrides,
    today: &str,
) -> Result<Receipt> {
    let profile = tenant.map(|tenant| &tenant.data);

    let lessee_name = overrides
        .lessee
        .or_else(|| profile.map(|p| p.name.clone()))
        .filter(|name| !name.trim().is_empty())
        .ok_or_else(|| invalid("a lessee name or a saved tenant is required"))?;

    let rent = overrides
        .rent
        .or_else(|| profile.and_then(|p| p.rent))
        .unwrap_or(settings.default_rent);
    let charges = overrides
        .charges
        .or_else(|| profile.and_then(|p| p.charges))
        .unwrap_or(settings.default_charges);
    let energy = overrides
        .energy
        .or_else(|| profile.and_then(|p| p.energy))
        .unwrap_or(Cents::ZERO);
    let total = rent
        .checked_add(charges)
        .and_then(|value| value.checked_add(energy))
        .ok_or_else(|| invalid("amount is too large"))?;

    let start_day = profile.map_or(1, |p| p.period_start_day);
    let bounds = period_bounds_from(period, start_day);
    let period_start = overrides
        .period_start
        .or_else(|| bounds.as_ref().map(|(start, _)| start.clone()))
        .unwrap_or_default();
    let period_end = overrides
        .period_end
        .or_else(|| bounds.as_ref().map(|(_, end)| end.clone()))
        .unwrap_or_default();

    Ok(Receipt {
        number: String::new(),
        date: overrides.date.unwrap_or_else(|| today.to_string()),
        period: normalize_period(period),
        period_start,
        period_end,
        lessor_name: settings.lessor_name.clone(),
        lessor_address: settings.lessor_address.clone(),
        lessee_name,
        lessee_address: overrides
            .lessee_address
            .or_else(|| profile.map(|p| p.address.clone()))
            .unwrap_or_default(),
        lessee_civility: overrides
            .civility
            .or_else(|| profile.map(|p| p.civility.clone()))
            .unwrap_or_default(),
        property_address: overrides
            .property
            .or_else(|| profile.and_then(|p| p.property_address.clone()))
            .unwrap_or_else(|| settings.property_address.clone()),
        city: settings.city.clone(),
        rent,
        charges,
        energy,
        total,
        currency: settings.currency.clone(),
        payment_method: overrides
            .payment_method
            .or_else(|| profile.map(|p| p.payment_method.clone()))
            .unwrap_or_default(),
        payment_date: overrides.payment_date.unwrap_or_else(|| today.to_string()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::TenantData;

    fn settings() -> Settings {
        Settings {
            lessor_name: "Jean Dupont".into(),
            lessor_address: "12 rue des Palmiers".into(),
            property_address: "Immeuble Les Palmiers".into(),
            city: "Lyon".into(),
            default_rent: Cents(65_000),
            default_charges: Cents(4_530),
            currency: "EUR".into(),
            receipt_prefix: "Q".into(),
            next_receipt_number: 1,
        }
    }

    fn tenant() -> Tenant {
        Tenant {
            id: 1,
            data: TenantData {
                alias: "marie".into(),
                name: "Marie Dubois".into(),
                civility: "Madame".into(),
                address: "45 boulevard de la Liberté".into(),
                property_address: Some("Appartement 3".into()),
                rent: Some(Cents(62_000)),
                payment_method: "Espèces".into(),
                period_start_day: 5,
                ..TenantData::default()
            },
        }
    }

    #[test]
    fn tenant_profile_fills_in_and_falls_back_to_settings() {
        let receipt = build_receipt(
            &settings(),
            Some(&tenant()),
            "2026-11",
            Overrides::default(),
            "08/11/2026",
        )
        .unwrap();

        assert_eq!(receipt.lessee_name, "Marie Dubois");
        assert_eq!(receipt.lessee_civility, "Madame");
        assert_eq!(receipt.property_address, "Appartement 3");
        assert_eq!(receipt.rent, Cents(62_000)); // from the tenant
        assert_eq!(receipt.charges, Cents(4_530)); // from the settings
        assert_eq!(receipt.total, Cents(66_530));
        assert_eq!(receipt.period, "Novembre 2026");
        assert_eq!(receipt.period_start, "05/11/2026");
        assert_eq!(receipt.period_end, "04/12/2026");
        assert_eq!(receipt.date, "08/11/2026");
        assert_eq!(receipt.payment_method, "Espèces");
    }

    #[test]
    fn overrides_win_over_the_profile() {
        let overrides = Overrides {
            rent: Some(Cents(100)),
            lessee: Some("Autre Nom".into()),
            period_start: Some("01/11/2026".into()),
            ..Overrides::default()
        };
        let receipt =
            build_receipt(&settings(), Some(&tenant()), "2026-11", overrides, "x").unwrap();
        assert_eq!(receipt.rent, Cents(100));
        assert_eq!(receipt.lessee_name, "Autre Nom");
        assert_eq!(receipt.period_start, "01/11/2026");
        assert_eq!(receipt.period_end, "04/12/2026");
    }

    #[test]
    fn requires_a_lessee_without_tenant() {
        let err =
            build_receipt(&settings(), None, "2026-11", Overrides::default(), "x").unwrap_err();
        assert!(err.to_string().contains("lessee"), "{err}");
    }

    #[test]
    fn ad_hoc_receipt_uses_settings_defaults() {
        let overrides = Overrides {
            lessee: Some("Paul Martin".into()),
            ..Overrides::default()
        };
        let receipt = build_receipt(&settings(), None, "2026-11", overrides, "x").unwrap();
        assert_eq!(receipt.rent, Cents(65_000));
        assert_eq!(receipt.property_address, "Immeuble Les Palmiers");
        assert_eq!(receipt.period_start, "01/11/2026");
        assert_eq!(receipt.period_end, "30/11/2026");
    }
}
