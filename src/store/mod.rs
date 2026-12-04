//! SQLite persistence for settings, tenants and issued receipts.
//!
//! All SQL lives in this module so the CLI and the (upcoming) REST API share
//! one implementation. Schema changes are applied as ordered migrations when
//! the database is opened.

mod receipts;
mod tenants;

use std::fs;
use std::path::Path;

use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, params};
use rusqlite_migration::{M, Migrations};

use crate::error::conflict;
use crate::settings::Settings;

pub use receipts::StoredReceipt;
pub use tenants::{Tenant, TenantData};

const MIGRATIONS: &[M<'static>] = &[
    M::up(include_str!("migrations/001_initial.sql")),
    M::up(include_str!("migrations/002_amounts_in_cents.sql")),
];

/// Handle to the application database.
pub struct Store {
    conn: Connection,
}

impl Store {
    /// Opens (creating if needed) the database file and applies migrations.
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)
                .with_context(|| format!("cannot create {}", parent.display()))?;
        }
        let conn = Connection::open(path)
            .with_context(|| format!("cannot open database at {}", path.display()))?;
        // WAL lets the CLI read while the server writes, and vice versa.
        conn.pragma_update_and_check(None, "journal_mode", "WAL", |_| Ok(()))?;
        Self::init(conn)
    }

    /// Opens a throwaway database, used by tests.
    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(mut conn: Connection) -> Result<Self> {
        conn.pragma_update(None, "foreign_keys", "ON")?;
        // Wait instead of failing immediately if another process (e.g. the
        // CLI while the server runs) holds the write lock.
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        Migrations::from_slice(MIGRATIONS)
            .to_latest(&mut conn)
            .context("cannot migrate the database schema")?;
        Ok(Self { conn })
    }

    pub fn settings(&self) -> Result<Option<Settings>> {
        self.conn
            .query_row(
                "SELECT lessor_name, lessor_address, property_address, city,
                        default_rent_cents, default_charges_cents, currency,
                        receipt_prefix, next_receipt_number
                 FROM settings WHERE id = 1",
                [],
                |row| {
                    Ok(Settings {
                        lessor_name: row.get(0)?,
                        lessor_address: row.get(1)?,
                        property_address: row.get(2)?,
                        city: row.get(3)?,
                        default_rent: row.get(4)?,
                        default_charges: row.get(5)?,
                        currency: row.get(6)?,
                        receipt_prefix: row.get(7)?,
                        next_receipt_number: row.get(8)?,
                    })
                },
            )
            .optional()
            .context("cannot read settings")
    }

    /// The number the next auto-numbered receipt will get, without using it.
    pub fn next_receipt_number(&self) -> Result<String> {
        let settings = self
            .settings()?
            .ok_or_else(|| conflict("no settings found — run `rent-receip init` first"))?;
        Ok(settings.format_number(settings.next_receipt_number))
    }

    pub fn save_settings(&self, settings: &Settings) -> Result<()> {
        settings.validate()?;
        self.conn
            .execute(
                "INSERT INTO settings (id, lessor_name, lessor_address, property_address, city,
                                       default_rent_cents, default_charges_cents, currency,
                                       receipt_prefix, next_receipt_number)
                 VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
                 ON CONFLICT (id) DO UPDATE SET
                    lessor_name = excluded.lessor_name,
                    lessor_address = excluded.lessor_address,
                    property_address = excluded.property_address,
                    city = excluded.city,
                    default_rent_cents = excluded.default_rent_cents,
                    default_charges_cents = excluded.default_charges_cents,
                    currency = excluded.currency,
                    receipt_prefix = excluded.receipt_prefix,
                    next_receipt_number = excluded.next_receipt_number",
                params![
                    settings.lessor_name,
                    settings.lessor_address,
                    settings.property_address,
                    settings.city,
                    settings.default_rent,
                    settings.default_charges,
                    settings.currency,
                    settings.receipt_prefix,
                    settings.next_receipt_number,
                ],
            )
            .context("cannot save settings")?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::money::Cents;

    pub(crate) fn sample_settings() -> Settings {
        Settings {
            lessor_name: "Jean Dupont".into(),
            lessor_address: "12 rue des Palmiers".into(),
            property_address: "Appartement 3".into(),
            city: "Lyon".into(),
            default_rent: Cents(65_000),
            default_charges: Cents(4_530),
            currency: "EUR".into(),
            receipt_prefix: "Q".into(),
            next_receipt_number: 1,
        }
    }

    #[test]
    fn migrations_are_valid() {
        Migrations::from_slice(MIGRATIONS).validate().unwrap();
    }

    #[test]
    fn settings_round_trip_and_update() {
        let store = Store::open_in_memory().unwrap();
        assert!(store.settings().unwrap().is_none());

        let mut settings = sample_settings();
        store.save_settings(&settings).unwrap();
        assert_eq!(store.settings().unwrap(), Some(settings.clone()));

        settings.city = "Yaoundé".into();
        store.save_settings(&settings).unwrap();
        assert_eq!(store.settings().unwrap().unwrap().city, "Yaoundé");
    }

    #[test]
    fn migration_2_converts_whole_units_to_cents() {
        let mut conn = Connection::open_in_memory().unwrap();
        Migrations::from_slice(&MIGRATIONS[..1])
            .to_latest(&mut conn)
            .unwrap();
        conn.execute_batch(
            "INSERT INTO settings (id, lessor_name, default_rent, default_charges)
                 VALUES (1, 'Jean Dupont', 650, 45);
             INSERT INTO tenants (alias, name, rent) VALUES ('marie', 'Marie Dubois', 620);
             INSERT INTO receipts (number, tenant_id, issue_date, period, period_start,
                                   period_end, lessor_name, lessor_address, lessee_name,
                                   lessee_address, lessee_civility, property_address, city,
                                   rent, charges, energy, total, currency, payment_method,
                                   payment_date, pdf)
                 VALUES ('Q-0001', 1, '', 'Novembre 2026', '', '', '', '', 'Marie Dubois',
                         '', '', '', '', 620, 45, 0, 665, 'EUR', '', '', x'00');",
        )
        .unwrap();

        let store = Store::init(conn).unwrap();
        let settings = store.settings().unwrap().unwrap();
        assert_eq!(settings.default_rent, Cents(65_000));
        assert_eq!(settings.default_charges, Cents(4_500));
        let tenant = store.tenant_by_alias("marie").unwrap().unwrap();
        assert_eq!(tenant.data.rent, Some(Cents(62_000)));
        assert_eq!(tenant.data.charges, None, "NULL stays NULL");
        let receipt = store.receipt_by_number("Q-0001").unwrap().unwrap();
        assert_eq!(receipt.receipt.total, Cents(66_500));
    }

    #[test]
    fn reopening_a_file_keeps_data() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested/data.db");
        Store::open(&path)
            .unwrap()
            .save_settings(&sample_settings())
            .unwrap();
        assert!(Store::open(&path).unwrap().settings().unwrap().is_some());
    }
}
