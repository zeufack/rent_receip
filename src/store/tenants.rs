use anyhow::{Context, Result};
use rusqlite::{OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use super::Store;
use crate::error::{conflict, invalid};
use crate::money::Cents;

/// Editable fields of a tenant profile.
///
/// `None` amounts and property mean "use the value from the settings".
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TenantData {
    /// Short unique handle used on the command line, e.g. `marie`.
    pub alias: String,
    pub name: String,
    #[serde(default)]
    pub civility: String,
    #[serde(default)]
    pub address: String,
    #[serde(default)]
    pub property_address: Option<String>,
    #[serde(rename = "rent_cents", default)]
    pub rent: Option<Cents>,
    #[serde(rename = "charges_cents", default)]
    pub charges: Option<Cents>,
    #[serde(rename = "energy_cents", default)]
    pub energy: Option<Cents>,
    #[serde(default)]
    pub payment_method: String,
    /// Day of the month the rental period starts (1–28).
    #[serde(default = "default_start_day")]
    pub period_start_day: u32,
}

fn default_start_day() -> u32 {
    1
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tenant {
    pub id: i64,
    #[serde(flatten)]
    pub data: TenantData,
}

impl TenantData {
    pub fn validate(&self) -> Result<()> {
        if self.alias.is_empty() {
            return Err(invalid("tenant alias cannot be empty"));
        }
        if !self
            .alias
            .chars()
            .all(|c| c.is_alphanumeric() || c == '-' || c == '_')
        {
            return Err(invalid(format!(
                "tenant alias `{}` may only contain letters, digits, `-` and `_`",
                self.alias
            )));
        }
        if self.name.trim().is_empty() {
            return Err(invalid("tenant name cannot be empty"));
        }
        if !(1..=28).contains(&self.period_start_day) {
            return Err(invalid("period start day must be between 1 and 28"));
        }
        Ok(())
    }
}

const COLUMNS: &str = "id, alias, name, civility, address, property_address, rent_cents, \
                       charges_cents, energy_cents, payment_method, period_start_day";

fn from_row(row: &Row<'_>) -> rusqlite::Result<Tenant> {
    Ok(Tenant {
        id: row.get(0)?,
        data: TenantData {
            alias: row.get(1)?,
            name: row.get(2)?,
            civility: row.get(3)?,
            address: row.get(4)?,
            property_address: row.get(5)?,
            rent: row.get(6)?,
            charges: row.get(7)?,
            energy: row.get(8)?,
            payment_method: row.get(9)?,
            period_start_day: row.get(10)?,
        },
    })
}

pub(super) fn is_unique_violation(err: &rusqlite::Error) -> bool {
    matches!(
        err,
        rusqlite::Error::SqliteFailure(e, _)
            if e.extended_code == rusqlite::ffi::SQLITE_CONSTRAINT_UNIQUE
    )
}

impl Store {
    pub fn tenants(&self) -> Result<Vec<Tenant>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {COLUMNS} FROM tenants ORDER BY name COLLATE NOCASE, id"
        ))?;
        let tenants = stmt
            .query_map([], from_row)?
            .collect::<rusqlite::Result<_>>()
            .context("cannot list tenants")?;
        Ok(tenants)
    }

    pub fn tenant(&self, id: i64) -> Result<Option<Tenant>> {
        self.conn
            .query_row(
                &format!("SELECT {COLUMNS} FROM tenants WHERE id = ?1"),
                [id],
                from_row,
            )
            .optional()
            .context("cannot read tenant")
    }

    /// Looks a tenant up by alias, case-insensitively.
    pub fn tenant_by_alias(&self, alias: &str) -> Result<Option<Tenant>> {
        self.conn
            .query_row(
                &format!("SELECT {COLUMNS} FROM tenants WHERE alias = ?1"),
                [alias],
                from_row,
            )
            .optional()
            .context("cannot read tenant")
    }

    pub fn create_tenant(&self, data: &TenantData) -> Result<Tenant> {
        data.validate()?;
        let result = self.conn.execute(
            "INSERT INTO tenants (alias, name, civility, address, property_address, rent_cents,
                                  charges_cents, energy_cents, payment_method, period_start_day)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                data.alias,
                data.name,
                data.civility,
                data.address,
                data.property_address,
                data.rent,
                data.charges,
                data.energy,
                data.payment_method,
                data.period_start_day,
            ],
        );
        match result {
            Ok(_) => Ok(Tenant {
                id: self.conn.last_insert_rowid(),
                data: data.clone(),
            }),
            Err(err) if is_unique_violation(&err) => Err(conflict(format!(
                "a tenant with alias `{}` already exists",
                data.alias
            ))),
            Err(err) => Err(err).context("cannot create tenant"),
        }
    }

    /// Replaces every field of an existing tenant. Returns `false` if the id
    /// does not exist.
    pub fn update_tenant(&self, id: i64, data: &TenantData) -> Result<bool> {
        data.validate()?;
        let result = self.conn.execute(
            "UPDATE tenants SET alias = ?2, name = ?3, civility = ?4, address = ?5,
                    property_address = ?6, rent_cents = ?7, charges_cents = ?8, energy_cents = ?9,
                    payment_method = ?10, period_start_day = ?11,
                    updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
             WHERE id = ?1",
            params![
                id,
                data.alias,
                data.name,
                data.civility,
                data.address,
                data.property_address,
                data.rent,
                data.charges,
                data.energy,
                data.payment_method,
                data.period_start_day,
            ],
        );
        match result {
            Ok(changed) => Ok(changed > 0),
            Err(err) if is_unique_violation(&err) => Err(conflict(format!(
                "a tenant with alias `{}` already exists",
                data.alias
            ))),
            Err(err) => Err(err).context("cannot update tenant"),
        }
    }

    /// Deletes a tenant. Their issued receipts are kept (unlinked), since
    /// each receipt carries a full copy of what was printed.
    pub fn delete_tenant(&self, id: i64) -> Result<bool> {
        let changed = self
            .conn
            .execute("DELETE FROM tenants WHERE id = ?1", [id])
            .context("cannot delete tenant")?;
        Ok(changed > 0)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn marie() -> TenantData {
        TenantData {
            alias: "marie".into(),
            name: "Marie Dubois".into(),
            civility: "Madame".into(),
            address: "45 boulevard de la Liberté".into(),
            rent: Some(Cents(62_000)),
            period_start_day: 5,
            ..TenantData::default()
        }
    }

    #[test]
    fn creates_lists_and_finds_tenants() {
        let store = Store::open_in_memory().unwrap();
        let created = store.create_tenant(&marie()).unwrap();

        assert_eq!(store.tenants().unwrap(), vec![created.clone()]);
        assert_eq!(store.tenant(created.id).unwrap(), Some(created.clone()));
        assert_eq!(store.tenant_by_alias("MARIE").unwrap(), Some(created));
        assert!(store.tenant_by_alias("paul").unwrap().is_none());
    }

    #[test]
    fn rejects_duplicate_aliases_case_insensitively() {
        let store = Store::open_in_memory().unwrap();
        store.create_tenant(&marie()).unwrap();
        let mut other = marie();
        other.alias = "Marie".into();
        let err = store.create_tenant(&other).unwrap_err();
        assert!(err.to_string().contains("already exists"), "{err}");
    }

    #[test]
    fn rejects_invalid_data() {
        let store = Store::open_in_memory().unwrap();
        for broken in [
            TenantData {
                alias: "has space".into(),
                ..marie()
            },
            TenantData {
                name: " ".into(),
                ..marie()
            },
            TenantData {
                period_start_day: 31,
                ..marie()
            },
        ] {
            assert!(store.create_tenant(&broken).is_err(), "{broken:?}");
        }
    }

    #[test]
    fn updates_and_deletes_tenants() {
        let store = Store::open_in_memory().unwrap();
        let tenant = store.create_tenant(&marie()).unwrap();

        let mut data = tenant.data.clone();
        data.rent = None;
        data.address = "Nouvelle adresse".into();
        assert!(store.update_tenant(tenant.id, &data).unwrap());
        assert_eq!(store.tenant(tenant.id).unwrap().unwrap().data, data);
        assert!(!store.update_tenant(999, &data).unwrap());

        assert!(store.delete_tenant(tenant.id).unwrap());
        assert!(store.tenant(tenant.id).unwrap().is_none());
        assert!(!store.delete_tenant(tenant.id).unwrap());
    }
}
